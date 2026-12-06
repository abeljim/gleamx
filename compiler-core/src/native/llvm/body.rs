//! Function bodies: NIR statements to basic blocks.
//!
//! A `Join` is a block whose phis are the join point's parameters; its body
//! is emitted after `rest`, once the jumps into it from `rest` are known, and
//! the phis are completed after the body (which can jump to its own join
//! point, for loops).
//!
//! `Int` operations have an inline fast path for fixnums and call the
//! runtime (`gleam_rt_int_*`) when an operand is a `BIGINT` or the result
//! is outside the fixnum range.

mod bits;

use std::collections::{HashMap, HashSet};

use gleam_llvm_ir::builder::{
    Alignment, AtomicOrdering, Builder, CallConv, FastMathKind, FloatCondition, FunctionAttributes,
    FunctionInstructionBrCondWeights, FunctionInstructionCallKind,
    FunctionInstructionGetElementPtrKind, FunctionInstructionTag, IntConstValue, IntegerCondition,
    Intrinsic, MemoryAccessKind, SyncScope, Type, TypeFunctionKind, Value, WipFunction,
    WipFunctionBlockIndex, WipFunctionBrCondWeights, WipFunctionCursor,
};

use super::{
    Callee, FALSE, KIND_CLOSURE, KIND_FLOAT, RuntimeFunction, RuntimeVariable, SMALL_WORDS, State,
    TRUE, debug, fields_object, fixnum, header_word, immediate, process_block, start_body,
};
use crate::native::nir::{self, Expr, ObjectLayout, PrimOp, Repr, Stmt, SwitchOn, Var};

type Block = WipFunctionBlockIndex;

/// Whether `stmt` calls a Gleam function or a closure (and so needs a stack
/// check: a function calling none returns without going deeper). Not
/// recursive, since statements nest as deep as a function is long.
fn calls_gleam(stmt: &Stmt) -> bool {
    let mut stack = vec![stmt];
    while let Some(stmt) = stack.pop() {
        match stmt {
            Stmt::Let { expr, body, .. } => {
                if matches!(expr, Expr::Call { .. } | Expr::CallClosure { .. }) {
                    return true;
                }
                stack.push(body);
            }
            Stmt::Dup { body, .. } | Stmt::Drop { body, .. } => stack.push(body),
            Stmt::Switch { cases, default, .. } => {
                stack.extend(cases.iter().map(|(_, case)| case));
                stack.push(default);
            }
            Stmt::If {
                then, otherwise, ..
            } => {
                stack.push(then);
                stack.push(otherwise);
            }
            Stmt::Join { body, rest, .. } => {
                stack.push(body);
                stack.push(rest);
            }
            Stmt::Return(_) | Stmt::Jump { .. } | Stmt::Panic { .. } => {}
        }
    }
    false
}

/// Defines `function`, which [`State::declare_functions`] has declared.
pub(super) fn define(state: &mut State<'_>, b: &mut Builder, function: &nir::Function) {
    let callee = state.gleam_function(b, &function.symbol, function.params.len());
    let scope = state
        .debug
        .as_ref()
        .map(|debug| debug.subprogram(b, function, callee.function));
    let wip = start_body(b, callee.function, scope.is_none());
    let mut body = Body {
        wip,
        state,
        function,
        process: None,
        scope,
        vars: vec![None; function.vars.len()],
        uncounted: vec![false; function.vars.len()],
        joins: HashMap::new(),
        ints: bits::known_ints(function),
        slow_drops: Vec::new(),
        unique_tokens: HashSet::new(),
    };
    body.locate(nir::Location::NONE);
    for (index, param) in function.params.iter().enumerate() {
        let value = body.wip.arg(index as u32);
        body.bind(*param, value);
        body.describe(*param, value, Some(index as u32 + 1));
    }
    // LLVM deletes it if nothing uses it.
    body.process = Some(body.running_process());
    if calls_gleam(&function.body) {
        body.stack_check();
    }
    body.stmt(&function.body);
    body.finish();
}

/// A join point being emitted.
struct Join {
    block: Block,
    /// The arguments of each jump to it, and the block it jumps from.
    incoming: Vec<(Vec<Value>, Block)>,
}

struct Body<'s, 'm, 'b> {
    wip: WipFunction<'b>,
    state: &'s mut State<'m>,
    function: &'s nir::Function,
    /// The running process's block, a pointer: the same for the whole call,
    /// since the frame stays on the process's stack wherever it runs.
    process: Option<Value>,
    /// The function's subprogram, when the module has debug info.
    scope: Option<gleam_llvm_ir::builder::Metadata>,
    vars: Vec<Option<Value>>,
    /// Variables known to hold an immediate or a static object (a literal, a
    /// constant, a function reference): `Dup` and `Drop` do nothing for them.
    uncounted: Vec<bool>,
    joins: HashMap<nir::JoinId, Join>,
    /// The `Int` literals of variables bound to one, for the bit array fast
    /// paths.
    ints: HashMap<Var, i64>,
    /// Operands of the `Int` operation being emitted to drop on its slow
    /// path only (see `Stmt::Let`); the slow path takes them.
    slow_drops: Vec<Var>,
    /// Tokens of unique resets: never `Nil`.
    unique_tokens: HashSet<Var>,
}

impl Body<'_, '_, '_> {
    fn finish(mut self) {
        // Blocks are created before the branches into them are known.
        for block in &mut self.wip.blocks {
            block.incoming = block.branches;
        }
        self.wip.finish();
        self.wip.deinit();
    }

    // --- Helpers ---------------------------------------------------------

    /// Gives the instructions emitted next `location`, or the function's
    /// line when it is not known.
    fn locate(&mut self, location: nir::Location) {
        if let Some(scope) = self.scope {
            self.wip.debug_location = debug::location(scope, location, self.function.line);
        }
    }

    /// Describes `var` in the debug info, if it is a Gleam variable (see
    /// [`debug::DebugInfo::variable`]).
    fn describe(&mut self, var: Var, value: Value, argument: Option<u32>) {
        if let (Some(scope), Some(debug)) = (self.scope, &self.state.debug) {
            debug.variable(&mut self.wip, scope, self.function, var, value, argument);
        }
    }

    fn bind(&mut self, var: Var, value: Value) {
        *self
            .vars
            .get_mut(var.0 as usize)
            .expect("variable out of range") = Some(value);
    }

    fn var(&self, var: Var) -> Value {
        self.vars
            .get(var.0 as usize)
            .copied()
            .flatten()
            .unwrap_or_else(|| {
                panic!(
                    "variable v{} is used before it is bound in {}",
                    var.0, self.function.symbol
                )
            })
    }

    fn is_uncounted(&self, var: Var) -> bool {
        self.uncounted.get(var.0 as usize).copied().unwrap_or(false)
    }

    fn vars(&self, vars: &[Var]) -> Vec<Value> {
        vars.iter().map(|var| self.var(*var)).collect()
    }

    fn int(&mut self, value: impl Into<IntConstValue>) -> Value {
        self.wip.builder.int_value(Type::I64, value)
    }

    fn int_of(&mut self, ty: Type, value: impl Into<IntConstValue>) -> Value {
        self.wip.builder.int_value(ty, value)
    }

    fn block(&mut self) -> Block {
        self.wip.block(0, b"")
    }

    fn switch_to(&mut self, block: Block) {
        self.wip.cursor = WipFunctionCursor {
            block,
            instruction: 0,
        };
    }

    fn bin(&mut self, tag: FunctionInstructionTag, lhs: Value, rhs: Value) -> Value {
        self.wip.bin(tag, lhs, rhs, b"")
    }

    fn icmp(&mut self, condition: IntegerCondition, lhs: Value, rhs: Value) -> Value {
        self.wip.icmp(condition, lhs, rhs, b"")
    }

    fn select(&mut self, condition: Value, then: Value, otherwise: Value) -> Value {
        self.wip
            .select(FastMathKind::Normal, condition, then, otherwise, b"")
    }

    /// A Bool word from an `i1`.
    fn bool_word(&mut self, condition: Value) -> Value {
        let true_ = self.int(TRUE);
        let false_ = self.int(FALSE);
        self.select(condition, true_, false_)
    }

    /// Whether `word` is an immediate (its low bit is set), as an `i1`.
    fn is_immediate(&mut self, word: Value) -> Value {
        let one = self.int(1);
        let low_bit = self.bin(FunctionInstructionTag::And, word, one);
        let zero = self.int(0);
        self.icmp(IntegerCondition::Ne, low_bit, zero)
    }

    /// A pointer `offset` bytes into the object `word` points to.
    fn at(&mut self, word: Value, offset: u64) -> Value {
        let pointer = self
            .wip
            .cast(FunctionInstructionTag::Inttoptr, word, Type::PTR, b"");
        if offset == 0 {
            return pointer;
        }
        let offset = self.int(offset);
        self.wip.gep(
            FunctionInstructionGetElementPtrKind::Inbounds,
            Type::I8,
            pointer,
            &[offset],
            b"",
        )
    }

    fn load(&mut self, ty: Type, pointer: Value, alignment: u64) -> Value {
        self.wip.load(
            MemoryAccessKind::Normal,
            ty,
            pointer,
            Alignment::from_byte_units(alignment),
            b"",
        )
    }

    fn store(&mut self, value: Value, pointer: Value, alignment: u64) {
        let _ = self.wip.store(
            MemoryAccessKind::Normal,
            value,
            pointer,
            Alignment::from_byte_units(alignment),
        );
    }

    /// Stores `value` at `offset` in the object `pointer` points to.
    fn store_at(&mut self, pointer: Value, offset: u64, value: Value) {
        let field = if offset == 0 {
            pointer
        } else {
            let offset = self.int(offset);
            self.wip.gep(
                FunctionInstructionGetElementPtrKind::Inbounds,
                Type::I8,
                pointer,
                &[offset],
                b"",
            )
        };
        self.store(value, field, 8);
    }

    fn call(
        &mut self,
        callee: Callee,
        call_conv: CallConv,
        kind: FunctionInstructionCallKind,
        args: &[Value],
    ) -> Value {
        let function = callee.function.to_value(self.wip.builder);
        self.wip.call(
            kind,
            call_conv,
            FunctionAttributes::NONE,
            callee.ty,
            function,
            args,
            b"",
        )
    }

    fn call_runtime(&mut self, which: RuntimeFunction, args: &[Value]) -> Value {
        let callee = self.state.runtime(self.wip.builder, which);
        self.call(
            callee,
            which.call_conv(),
            FunctionInstructionCallKind::Normal,
            args,
        )
    }

    /// The running process's block (see `gleam_rt_process_mask` in
    /// `runtime/gleam_rt.h`), from the stack pointer.
    fn running_process(&mut self) -> Value {
        let word = |this: &mut Self, which| {
            let variable = this
                .state
                .runtime_variable(this.wip.builder, which)
                .to_value();
            this.load(Type::I64, variable, 8)
        };
        let mask = word(self, RuntimeVariable::ProcessMask);
        let base = word(self, RuntimeVariable::ProcessBase);
        let sp = self.call_runtime(RuntimeFunction::StackSave, &[]);
        let sp = self.word_of(sp);
        let masked = self.bin(FunctionInstructionTag::And, sp, mask);
        let process = self.bin(FunctionInstructionTag::Or, masked, base);
        self.wip
            .cast(FunctionInstructionTag::Inttoptr, process, Type::PTR, b"")
    }

    /// A pointer to the field at `offset` in the running process's block.
    fn process_field(&mut self, offset: u64) -> Value {
        let process = self.process.expect("the process is computed on entry");
        self.offset(process, offset)
    }

    /// The stack check on entry to a function making calls: calls
    /// `gleam_rt_stack_check` when the stack pointer is not above the
    /// running process's stack limit (see "Stack checks" in the design
    /// document). The function's own frame is allocated by then. A loop LLVM
    /// makes of self tail calls starts at the entry block, so it checks every
    /// time round.
    fn stack_check(&mut self) {
        let limit = self.process_field(process_block::STACK_LIMIT);
        // Monotonic: the monitor thread and exit signals raise it to
        // preempt.
        let limit = self.wip.load_atomic(
            MemoryAccessKind::Normal,
            Type::I64,
            limit,
            SyncScope::System,
            AtomicOrdering::Monotonic,
            Alignment::from_byte_units(8),
            b"",
        );
        let sp = self.call_runtime(RuntimeFunction::StackSave, &[]);
        let sp = self.word_of(sp);
        let above = self.icmp(IntegerCondition::Ugt, sp, limit);
        let check = self.block();
        let body = self.block();
        let _ = self
            .wip
            .br_cond(above, body, check, WipFunctionBrCondWeights::ThenLikely);
        self.switch_to(check);
        let _ = self.call_runtime(RuntimeFunction::StackCheck, &[]);
        let _ = self.wip.br(body);
        self.switch_to(body);
    }

    /// Allocates an object of `size` bytes with `header`, returning its
    /// pointer.
    fn alloc(&mut self, size: u64, header: u64) -> Value {
        let pointer = if size.div_ceil(8) <= SMALL_WORDS {
            self.alloc_small(size)
        } else {
            let size = self.int(size);
            self.call_runtime(RuntimeFunction::Alloc, &[size])
        };
        let header = self.int(header);
        self.store_at(pointer, 0, header);
        pointer
    }

    /// The memory for a `FIELDS` object of `count` fields, a `RAW_FIELDS`
    /// one when `raw` is not 0: that of `token` (a reuse token) when it is
    /// an object of the same kind with as many fields (so of the same size),
    /// else newly allocated (freeing the token's object, whose fields are
    /// immediates or raw). The caller writes the header, the fields and the
    /// mask.
    /// The memory for an object of `count` fields: `token`'s when it is an
    /// object of that size, else newly allocated. `memory` when `token` is
    /// known not to be `Nil`.
    fn reuse_or_alloc(&mut self, token: Value, count: usize, raw: u64, memory: bool) -> Value {
        let (kind, size) = fields_object(raw, count);
        let check = self.block();
        let free = self.block();
        let alloc = self.block();
        let reuse = self.block();
        let done = self.block();
        if memory {
            let _ = self.wip.br(check);
        } else {
            let is_immediate = self.is_immediate(token);
            let _ = self
                .wip
                .br_cond(is_immediate, alloc, check, WipFunctionBrCondWeights::None);
        }

        self.switch_to(check);
        // The kind and count bytes of the header, little endian.
        let kind_pointer = self.at(token, 6);
        let actual = self.load(Type::I16, kind_pointer, 2);
        let expected = self.int_of(Type::I16, kind | (count as u64) << 8);
        let same = self.icmp(IntegerCondition::Eq, actual, expected);
        let _ = self
            .wip
            .br_cond(same, reuse, free, WipFunctionBrCondWeights::ThenLikely);

        self.switch_to(free);
        let _ = self.call_runtime(RuntimeFunction::Free, &[token]);
        let _ = self.wip.br(alloc);

        self.switch_to(alloc);
        let allocated = if size.div_ceil(8) <= SMALL_WORDS {
            self.alloc_small(size)
        } else {
            let size = self.int(size);
            self.call_runtime(RuntimeFunction::Alloc, &[size])
        };
        let alloc_end = self.wip.cursor.block;
        let _ = self.wip.br(done);

        self.switch_to(reuse);
        let reused = self.at(token, 0);
        let _ = self.wip.br(done);

        self.switch_to(done);
        let phi = self.wip.open_phi(Type::PTR, b"");
        phi.finish_open(&[allocated, reused], &[alloc_end, reuse], &mut self.wip);
        phi.to_value()
    }

    /// `gleam_rt_alloc(size)` for a small object, with its fast path inline:
    /// pop the last block freed of the object's size class in the running
    /// process's heap, when there is one (see `gleam_rt_size_class` in
    /// `runtime/gleam_rt.c`).
    fn alloc_small(&mut self, size: u64) -> Value {
        let class = self.process_field(process_block::SIZE_CLASSES + 16 * size.div_ceil(8));
        let block = self.load(Type::PTR, class, 8);
        let null = self.wip.builder.null_value(Type::PTR);
        let empty = self.icmp(IntegerCondition::Eq, block, null);
        let fast = self.block();
        let slow = self.block();
        let done = self.block();
        let _ = self
            .wip
            .br_cond(empty, slow, fast, WipFunctionBrCondWeights::ElseLikely);

        self.switch_to(fast);
        let next = self.load(Type::PTR, block, 8);
        self.store(next, class, 8);
        let count_pointer = self.offset(class, 8);
        self.add_to(count_pointer, -1);
        let live = self.process_field(process_block::LIVE_OBJECTS);
        self.add_to(live, 1);
        let _ = self.wip.br(done);

        self.switch_to(slow);
        let size = self.int(size);
        let allocated = self.call_runtime(RuntimeFunction::Alloc, &[size]);
        let _ = self.wip.br(done);

        self.switch_to(done);
        let phi = self.wip.open_phi(Type::PTR, b"");
        phi.finish_open(&[block, allocated], &[fast, slow], &mut self.wip);
        phi.to_value()
    }

    /// `pointer + offset` (bytes).
    fn offset(&mut self, pointer: Value, offset: u64) -> Value {
        let offset = self.int(offset);
        self.wip.gep(
            FunctionInstructionGetElementPtrKind::Inbounds,
            Type::I8,
            pointer,
            &[offset],
            b"",
        )
    }

    /// Adds `n` to the `i64` `pointer` points to.
    fn add_to(&mut self, pointer: Value, n: i64) {
        let value = self.load(Type::I64, pointer, 8);
        let n = self.int(n);
        let sum = self.bin(FunctionInstructionTag::Add, value, n);
        self.store(sum, pointer, 8);
    }

    fn word_of(&mut self, pointer: Value) -> Value {
        self.wip
            .cast(FunctionInstructionTag::Ptrtoint, pointer, Type::I64, b"")
    }

    // --- Statements ------------------------------------------------------

    /// Emits `stmt`, then restores the debug location, so the code after a
    /// branch's statement (another branch, a join point's body) does not
    /// get its locations.
    fn stmt(&mut self, stmt: &Stmt) {
        let location = self.wip.debug_location;
        nir::with_stack(|| self.stmt_unguarded(stmt));
        self.wip.debug_location = location;
    }

    fn stmt_unguarded(&mut self, mut stmt: &Stmt) {
        loop {
            match stmt {
                Stmt::Let { var, expr, body } => {
                    if let Some(info) = self.function.vars.get(var.0 as usize)
                        && !info.location.is_none()
                    {
                        self.locate(info.location);
                    }
                    if let Stmt::Return(returned) = &**body
                        && returned == var
                        && let Some(result) = self.tail_call(expr)
                    {
                        let _ = self.wip.ret(result);
                        return;
                    }
                    // `rc` drops the operands an `Int` operation uses last
                    // right after it: they are no-ops on its fast path
                    // (fixnums), so only its slow path does them.
                    let mut body = &**body;
                    if let Expr::Prim { op, args } = expr
                        && fuses_drops(*op)
                    {
                        while let Stmt::Drop {
                            var: dropped,
                            body: rest,
                        } = body
                            && args.contains(dropped)
                            && !self.slow_drops.contains(dropped)
                        {
                            self.slow_drops.push(*dropped);
                            body = rest;
                        }
                    }
                    let value = if self.function.repr(*var) == Repr::Float {
                        self.unboxed_expr(expr)
                    } else {
                        self.expr(expr)
                    };
                    for dropped in std::mem::take(&mut self.slow_drops) {
                        // Not fused (the operation had no slow path).
                        self.drop(dropped);
                    }
                    self.bind(*var, value);
                    self.describe(*var, value, None);
                    if let Expr::Reset { unique: true, .. } = expr {
                        let _ = self.unique_tokens.insert(*var);
                    }
                    let uncounted = match expr {
                        Expr::Var(other) => self.is_uncounted(*other),
                        Expr::Int(_)
                        | Expr::BigInt(_)
                        | Expr::Float(_)
                        | Expr::String(_)
                        | Expr::Nullary { .. }
                        | Expr::Constant(_)
                        | Expr::FunctionRef { .. } => true,
                        _ => false,
                    };
                    *self
                        .uncounted
                        .get_mut(var.0 as usize)
                        .expect("variable out of range") = uncounted;
                    stmt = body;
                }
                Stmt::Return(var) => {
                    let value = self.var(*var);
                    let _ = self.wip.ret(value);
                    return;
                }
                Stmt::Switch {
                    value,
                    on,
                    cases,
                    default,
                } => {
                    self.switch(*value, *on, cases, default);
                    return;
                }
                Stmt::If {
                    condition,
                    then,
                    otherwise,
                } => {
                    let word = self.var(*condition);
                    let true_ = self.int(TRUE);
                    let is_true = self.icmp(IntegerCondition::Eq, word, true_);
                    let then_block = self.block();
                    let otherwise_block = self.block();
                    let _ = self.wip.br_cond(
                        is_true,
                        then_block,
                        otherwise_block,
                        WipFunctionBrCondWeights::None,
                    );
                    self.switch_to(then_block);
                    self.stmt(then);
                    self.switch_to(otherwise_block);
                    stmt = otherwise;
                }
                Stmt::Join {
                    id,
                    params,
                    body,
                    rest,
                } => {
                    self.join(*id, params, body, rest);
                    return;
                }
                Stmt::Jump { id, args } => {
                    let args = self.vars(args);
                    let from = self.wip.cursor.block;
                    let join = self
                        .joins
                        .get_mut(id)
                        .unwrap_or_else(|| panic!("jump to unknown join point j{}", id.0));
                    join.incoming.push((args, from));
                    let block = join.block;
                    let _ = self.wip.br(block);
                    return;
                }
                Stmt::Dup { var, body } => {
                    self.dup(*var);
                    stmt = body;
                }
                Stmt::Drop { var, body } => {
                    self.drop(*var);
                    stmt = body;
                }
                Stmt::Panic {
                    kind,
                    message,
                    function,
                    line,
                } => {
                    self.locate(nir::Location {
                        line: *line,
                        column: 0,
                    });
                    let message = match message {
                        Some(message) => self.var(*message),
                        None => self.int(0),
                    };
                    self.panic_in(kind.code(), function, *line, message);
                    return;
                }
            }
        }
    }

    fn join(&mut self, id: nir::JoinId, params: &[Var], body: &Stmt, rest: &Stmt) {
        let block = self.block();
        let previous = self.joins.insert(
            id,
            Join {
                block,
                incoming: Vec::new(),
            },
        );
        assert!(previous.is_none(), "join point j{} is defined twice", id.0);
        self.stmt(rest);

        self.switch_to(block);
        if self
            .joins
            .get(&id)
            .is_none_or(|join| join.incoming.is_empty())
        {
            // Nothing jumps here, so the body is dead.
            let _ = self.wip.unreachable();
            let _ = self.joins.remove(&id);
            return;
        }
        let phis: Vec<_> = params
            .iter()
            .map(|param| {
                let phi = self.wip.open_phi(Type::I64, b"");
                self.bind(*param, phi.to_value());
                phi
            })
            .collect();
        self.stmt(body);

        let join = self.joins.remove(&id).expect("join point");
        let blocks: Vec<Block> = join.incoming.iter().map(|(_, block)| *block).collect();
        for (index, phi) in phis.into_iter().enumerate() {
            let values: Vec<Value> = join
                .incoming
                .iter()
                .map(|(args, _)| *args.get(index).expect("jump arguments"))
                .collect();
            phi.finish_open(&values, &blocks, &mut self.wip);
        }
    }

    fn switch(&mut self, value: Var, on: SwitchOn, cases: &[(i64, Stmt)], default: &Stmt) {
        let word = self.var(value);
        // The value switched on, and how a key is encoded for it.
        let (scrutinee, encode): (Value, fn(i64) -> i64) = match (on, self.function.repr(value)) {
            (SwitchOn::Int, _) => (word, fixnum),
            (SwitchOn::Tag, Repr::Immediate) => (word, fixnum),
            (SwitchOn::Tag, Repr::Float) => panic!("switch on the tag of an unboxed Float"),
            (SwitchOn::Tag, Repr::Boxed) => (self.header_tag(word), |key| key),
            (SwitchOn::Tag, Repr::Any) => {
                let immediate_block = self.block();
                let boxed_block = self.block();
                let merge = self.block();
                let is_immediate = self.is_immediate(word);
                let _ = self.wip.br_cond(
                    is_immediate,
                    immediate_block,
                    boxed_block,
                    WipFunctionBrCondWeights::None,
                );
                self.switch_to(immediate_block);
                let one = self.int(1);
                let immediate_tag = self.bin(FunctionInstructionTag::Lshr, word, one);
                let _ = self.wip.br(merge);
                self.switch_to(boxed_block);
                let boxed_tag = self.header_tag(word);
                let _ = self.wip.br(merge);
                self.switch_to(merge);
                let phi = self.wip.open_phi(Type::I64, b"");
                phi.finish_open(
                    &[immediate_tag, boxed_tag],
                    &[immediate_block, boxed_block],
                    &mut self.wip,
                );
                (phi.to_value(), |key| key)
            }
        };

        let default_block = self.block();
        let case_blocks: Vec<Block> = cases.iter().map(|_| self.block()).collect();
        let mut switch = self.wip.switch(
            scrutinee,
            default_block,
            cases.len() as u32,
            FunctionInstructionBrCondWeights::NONE,
        );
        for ((key, _), block) in cases.iter().zip(&case_blocks) {
            let key = self.wip.builder.int_const(Type::I64, encode(*key));
            switch.add_case(key, *block, &mut self.wip);
        }
        switch.finish(&mut self.wip);

        for ((_, case), block) in cases.iter().zip(case_blocks) {
            self.switch_to(block);
            self.stmt(case);
        }
        self.switch_to(default_block);
        self.stmt(default);
    }

    /// The header tag of the object `word` points to, as an `i64`.
    fn header_tag(&mut self, word: Value) -> Value {
        let pointer = self.at(word, 4);
        let tag = self.load(Type::I16, pointer, 2);
        self.wip
            .cast(FunctionInstructionTag::Zext, tag, Type::I64, b"")
    }

    /// Increments the reference count of `var`, unless it is an immediate or
    /// a static object.
    fn dup(&mut self, var: Var) {
        let repr = self.function.repr(var);
        if repr == Repr::Immediate || self.is_uncounted(var) {
            return;
        }
        let word = self.var(var);
        let done = self.block();
        if repr == Repr::Any {
            let boxed = self.block();
            let is_immediate = self.is_immediate(word);
            let _ = self
                .wip
                .br_cond(is_immediate, done, boxed, WipFunctionBrCondWeights::None);
            self.switch_to(boxed);
        }
        let pointer = self.at(word, 0);
        let rc = self.load(Type::I32, pointer, 4);
        let zero = self.int_of(Type::I32, 0);
        let is_static = self.icmp(IntegerCondition::Eq, rc, zero);
        let increment = self.block();
        let _ = self
            .wip
            .br_cond(is_static, done, increment, WipFunctionBrCondWeights::None);
        self.switch_to(increment);
        let one = self.int_of(Type::I32, 1);
        let incremented = self.bin(FunctionInstructionTag::Add, rc, one);
        self.store(incremented, pointer, 4);
        let _ = self.wip.br(done);
        self.switch_to(done);
    }

    /// Decrements the reference count of `var`, freeing it at zero, unless it
    /// is an immediate or a static object.
    fn drop(&mut self, var: Var) {
        let repr = self.function.repr(var);
        if repr == Repr::Immediate || self.is_uncounted(var) {
            return;
        }
        let word = self.var(var);
        let done = self.block();
        if repr == Repr::Any {
            let boxed = self.block();
            let is_immediate = self.is_immediate(word);
            let _ = self
                .wip
                .br_cond(is_immediate, done, boxed, WipFunctionBrCondWeights::None);
            self.switch_to(boxed);
        }
        let pointer = self.at(word, 0);
        let rc = self.load(Type::I32, pointer, 4);
        let decrement = self.block();
        let free = self.block();
        let mut switch = self
            .wip
            .switch(rc, decrement, 2, FunctionInstructionBrCondWeights::NONE);
        let zero = self.wip.builder.int_const(Type::I32, 0);
        let one = self.wip.builder.int_const(Type::I32, 1);
        switch.add_case(zero, done, &mut self.wip);
        switch.add_case(one, free, &mut self.wip);
        switch.finish(&mut self.wip);

        self.switch_to(decrement);
        let one = self.int_of(Type::I32, 1);
        let decremented = self.bin(FunctionInstructionTag::Sub, rc, one);
        self.store(decremented, pointer, 4);
        let _ = self.wip.br(done);

        self.switch_to(free);
        let _ = self.call_runtime(RuntimeFunction::Free, &[word]);
        let _ = self.wip.br(done);
        self.switch_to(done);
    }

    /// Calls `gleam_rt_panic` with the location of a panic in the Gleam
    /// function `function`, then `unreachable`.
    fn panic_in(&mut self, kind: u32, function: &str, line: u32, message: Value) {
        let module_name = self.state.module.name.clone();
        let module = self.state.bytes(self.wip.builder, module_name.as_bytes());
        let function_name = self.state.bytes(self.wip.builder, function.as_bytes());
        let args = [
            self.int_of(Type::I32, kind),
            module.to_value(),
            self.int(module_name.len() as u64),
            function_name.to_value(),
            self.int(function.len() as u64),
            self.int_of(Type::I32, line),
            message,
        ];
        let _ = self.call_runtime(RuntimeFunction::Panic, &args);
        let _ = self.wip.unreachable();
    }

    // --- Expressions -----------------------------------------------------

    /// A call returned straight away: a `tail call`.
    fn tail_call(&mut self, expr: &Expr) -> Option<Value> {
        match expr {
            Expr::Call { symbol, args } => {
                Some(self.gleam_call(symbol, args, FunctionInstructionCallKind::Tail))
            }
            Expr::CallClosure { closure, args } => {
                Some(self.closure_call(*closure, args, FunctionInstructionCallKind::Tail))
            }
            _ => None,
        }
    }

    fn gleam_call(
        &mut self,
        symbol: &nir::Symbol,
        args: &[Var],
        kind: FunctionInstructionCallKind,
    ) -> Value {
        let callee = self
            .state
            .gleam_function(self.wip.builder, symbol, args.len());
        let args = self.vars(args);
        self.call(callee, CallConv::TAILCC, kind, &args)
    }

    /// Calls the code of `closure` with the closure and `args`.
    fn closure_call(
        &mut self,
        closure: Var,
        args: &[Var],
        kind: FunctionInstructionCallKind,
    ) -> Value {
        let closure = self.var(closure);
        let code_pointer = self.at(closure, 8);
        let code = self.load(Type::PTR, code_pointer, 8);
        let mut values = vec![closure];
        values.extend(self.vars(args));
        let params = vec![Type::I64; values.len()];
        let ty = self
            .wip
            .builder
            .fn_type(Type::I64, &params, TypeFunctionKind::Normal);
        self.wip.call(
            kind,
            CallConv::TAILCC,
            FunctionAttributes::NONE,
            ty,
            code,
            &values,
            b"",
        )
    }

    fn expr(&mut self, expr: &Expr) -> Value {
        match expr {
            Expr::Var(var) => self.var(*var),
            Expr::Int(n) => self.int(fixnum(*n)),
            Expr::BigInt(n) => self.state.big_int(self.wip.builder, n).to_value(),
            Expr::Float(x) => self.state.float(self.wip.builder, *x).to_value(),
            Expr::String(text) => self.state.string(self.wip.builder, text).to_value(),
            Expr::Nullary { tag } => self.int(immediate(*tag)),
            Expr::Constant(symbol) => {
                if self.state.is_local_constant(symbol) {
                    self.state
                        .local_constant_word(self.wip.builder, symbol)
                        .to_value()
                } else {
                    let global = self.state.external_constant(self.wip.builder, symbol);
                    self.load(Type::I64, global.to_value(), 8)
                }
            }
            Expr::FunctionRef { symbol, arity } => self
                .state
                .closure(self.wip.builder, symbol, *arity)
                .to_value(),
            Expr::Call { symbol, args } => {
                self.gleam_call(symbol, args, FunctionInstructionCallKind::Normal)
            }
            Expr::CallClosure { closure, args } => {
                self.closure_call(*closure, args, FunctionInstructionCallKind::Normal)
            }
            Expr::CallExternal { symbol, args } => {
                let callee = self.state.external(self.wip.builder, symbol, args.len());
                let args = self.vars(args);
                self.call(
                    callee,
                    CallConv::CCC,
                    FunctionInstructionCallKind::Normal,
                    &args,
                )
            }
            Expr::Prim { op, args } => {
                let fixnums: Vec<bool> = args.iter().map(|arg| self.is_fixnum(*arg)).collect();
                let args = self.vars(args);
                self.prim(*op, &args, &fixnums)
            }
            Expr::Construct { tag, fields, raw } => {
                let (kind, size) = fields_object(*raw, fields.len());
                let header = header_word(1, *tag, kind, fields.len());
                let pointer = self.alloc(size, header);
                self.store_fields(pointer, fields, *raw);
                self.word_of(pointer)
            }
            Expr::Reset {
                object,
                kept,
                unique,
            } => {
                let object = self.var(*object);
                let mask = kept.iter().fold(0u64, |mask, (index, _)| mask | 1 << index);
                let mask = self.int(mask);
                if *unique {
                    // The token is the object.
                    return self.call_runtime(RuntimeFunction::ResetUnique, &[object, mask]);
                }
                let token = self.call_runtime(RuntimeFunction::Reset, &[object, mask]);
                if !kept.is_empty() {
                    // A shared object keeps its fields: dup the kept ones.
                    let shared = self.block();
                    let done = self.block();
                    let is_immediate = self.is_immediate(token);
                    let _ = self.wip.br_cond(
                        is_immediate,
                        shared,
                        done,
                        WipFunctionBrCondWeights::ElseLikely,
                    );
                    self.switch_to(shared);
                    for (_, var) in kept {
                        self.dup(*var);
                    }
                    let _ = self.wip.br(done);
                    self.switch_to(done);
                }
                token
            }
            Expr::Reuse {
                token,
                tag,
                fields,
                raw,
            } => {
                let memory = self.unique_tokens.contains(token);
                let token = self.var(*token);
                let pointer = self.reuse_or_alloc(token, fields.len(), *raw, memory);
                let (kind, _) = fields_object(*raw, fields.len());
                let header = self.int(header_word(1, *tag, kind, fields.len()));
                self.store_at(pointer, 0, header);
                self.store_fields(pointer, fields, *raw);
                self.word_of(pointer)
            }
            Expr::MakeClosure { code, captures } => {
                let header = header_word(1, 0, KIND_CLOSURE, captures.len());
                let pointer = self.alloc(16 + 8 * captures.len() as u64, header);
                // The code of an anonymous function is defined in this
                // module, so it is already declared with its arity.
                let code = self.state.gleam_function(self.wip.builder, code, 1);
                let code = code.function.to_value(self.wip.builder);
                self.store_at(pointer, 8, code);
                for (index, capture) in captures.iter().enumerate() {
                    let value = self.var(*capture);
                    self.store_at(pointer, 16 + 8 * index as u64, value);
                }
                self.word_of(pointer)
            }
            Expr::Field {
                object,
                index,
                layout,
            } => {
                // Raw or not, field `i` is at the same offset.
                let offset = match layout {
                    ObjectLayout::Fields { .. } => 8 + 8 * *index as u64,
                    ObjectLayout::Closure(_) => 16 + 8 * *index as u64,
                };
                let object = self.var(*object);
                let pointer = self.at(object, offset);
                self.load(Type::I64, pointer, 8)
            }
            Expr::Inspect { value, type_ } => {
                let value = self.var(*value);
                let desc = self.state.type_desc(self.wip.builder, type_).to_value();
                self.call_runtime(RuntimeFunction::Inspect, &[value, desc])
            }
            Expr::BitArray(op) => self.bit_array(op),
        }
    }

    /// Stores the fields of a new `FIELDS` object (unboxed `Float`s are the
    /// double's bits, as an `i64`), then the raw field mask of a `RAW_FIELDS`
    /// object.
    fn store_fields(&mut self, pointer: Value, fields: &[Var], raw: u64) {
        for (index, field) in fields.iter().enumerate() {
            let value = self.var(*field);
            self.store_at(pointer, 8 + 8 * index as u64, value);
        }
        if raw != 0 {
            let mask = self.int(raw);
            self.store_at(pointer, 8 + 8 * fields.len() as u64, mask);
        }
    }

    /// The value of an expression bound to an unboxed `Float` variable: the
    /// bits of the double, as an `i64`. A literal is a constant, a raw field
    /// read reads the bits, and another field read reads the double of the
    /// boxed `Float` in the field.
    fn unboxed_expr(&mut self, expr: &Expr) -> Value {
        match expr {
            Expr::Float(x) => self.int(x.to_bits()),
            Expr::Field { index, layout, .. } if !layout.is_raw(*index) => {
                let word = self.expr(expr);
                self.unbox_float(word)
            }
            _ => self.expr(expr),
        }
    }

    /// The unboxed `Float` (bits, as an `i64`) of a `FLOAT` object.
    fn unbox_float(&mut self, word: Value) -> Value {
        let pointer = self.at(word, 8);
        self.load(Type::I64, pointer, 8)
    }

    /// A new `FLOAT` object holding the unboxed `Float` `bits`.
    fn box_float(&mut self, bits: Value) -> Value {
        let pointer = self.alloc(16, header_word(1, 0, KIND_FLOAT, 0));
        self.store_at(pointer, 8, bits);
        self.word_of(pointer)
    }

    /// The `double` of an unboxed `Float`.
    fn double(&mut self, bits: Value) -> Value {
        self.wip
            .cast(FunctionInstructionTag::Bitcast, bits, Type::DOUBLE, b"")
    }

    /// The unboxed `Float` of a `double`.
    fn double_bits(&mut self, x: Value) -> Value {
        self.wip
            .cast(FunctionInstructionTag::Bitcast, x, Type::I64, b"")
    }

    /// `args` are the operands' words; `fixnums` says which are known to
    /// be fixnums.
    fn prim(&mut self, op: PrimOp, args: &[Value], fixnums: &[bool]) -> Value {
        use FunctionInstructionTag as T;
        let (a, b) = match *args {
            [a] if op.arity() == 1 => (a, a),
            [a, b] if op.arity() == 2 => (a, b),
            _ => panic!("{} takes {} arguments", op.name(), op.arity()),
        };
        let operands: Vec<(Value, bool)> = args
            .iter()
            .enumerate()
            .map(|(i, arg)| (*arg, fixnums.get(i).copied().unwrap_or(false)))
            .collect();
        let operands = operands.as_slice();
        match op {
            // a + b - 1 = ((x + y) << 1) | 1
            PrimOp::IntAdd => self.int_op(operands, RuntimeFunction::IntAdd, |this, a, b| {
                let one = this.int(1);
                let b = this.bin(T::Sub, b, one);
                this.with_overflow(Intrinsic::SaddWithOverflow, a, b)
            }),
            // a - (b - 1) = ((x - y) << 1) | 1
            PrimOp::IntSub => self.int_op(operands, RuntimeFunction::IntSub, |this, a, b| {
                let one = this.int(1);
                let b = this.bin(T::Sub, b, one);
                this.with_overflow(Intrinsic::SsubWithOverflow, a, b)
            }),
            // (a - 1) * y + 1 = ((x * y) << 1) | 1
            PrimOp::IntMul => self.int_op(operands, RuntimeFunction::IntMul, |this, a, b| {
                let one = this.int(1);
                let a = this.bin(T::Sub, a, one);
                let y = this.bin(T::Ashr, b, one);
                let (product, overflowed) = this.with_overflow(Intrinsic::SmulWithOverflow, a, y);
                (this.bin(T::Or, product, one), overflowed)
            }),
            PrimOp::IntDiv | PrimOp::IntRem => {
                let slow = if op == PrimOp::IntDiv {
                    RuntimeFunction::IntDiv
                } else {
                    RuntimeFunction::IntRem
                };
                self.int_op(operands, slow, |this, a, b| {
                    let one = this.int(1);
                    let zero = this.int(0);
                    let x = this.bin(T::Ashr, a, one);
                    let y = this.bin(T::Ashr, b, one);
                    let by_zero = this.icmp(IntegerCondition::Eq, y, zero);
                    let divisor = this.select(by_zero, one, y);
                    let tag = if op == PrimOp::IntDiv {
                        T::Sdiv
                    } else {
                        T::Srem
                    };
                    let result = this.bin(tag, x, divisor);
                    let result = this.select(by_zero, zero, result);
                    if op == PrimOp::IntDiv {
                        // Only -2^62 / -1 is out of range.
                        let (doubled, overflowed) =
                            this.with_overflow(Intrinsic::SaddWithOverflow, result, result);
                        (this.bin(T::Or, doubled, one), overflowed)
                    } else {
                        let doubled = this.bin(T::Shl, result, one);
                        (this.bin(T::Or, doubled, one), None)
                    }
                })
            }
            // 2 - a = ((-x) << 1) | 1
            PrimOp::IntNegate => self.int_op(operands, RuntimeFunction::IntNegate, |this, a, _| {
                let two = this.int(2);
                this.with_overflow(Intrinsic::SsubWithOverflow, two, a)
            }),
            // Fixnums compare like the integers they encode.
            PrimOp::IntLt => self.compare_ints(IntegerCondition::Slt, operands),
            PrimOp::IntLtEq => self.compare_ints(IntegerCondition::Sle, operands),
            PrimOp::IntGt => self.compare_ints(IntegerCondition::Sgt, operands),
            PrimOp::IntGtEq => self.compare_ints(IntegerCondition::Sge, operands),
            PrimOp::IntEq => self.int_eq(operands),
            PrimOp::FloatAdd => self.float_op(T::Fadd, a, b),
            PrimOp::FloatSub => self.float_op(T::Fsub, a, b),
            PrimOp::FloatMul => self.float_op(T::Fmul, a, b),
            PrimOp::FloatDiv => {
                let x = self.double(a);
                let y = self.double(b);
                let quotient = self.bin(T::Fdiv, x, y);
                let zero = self.wip.builder.double_value(0.0);
                let by_zero =
                    self.wip
                        .fcmp(FastMathKind::Normal, FloatCondition::Oeq, y, zero, b"");
                // Like Erlang, dividing by a zero gives that zero.
                let result = self.select(by_zero, y, quotient);
                self.double_bits(result)
            }
            PrimOp::FloatNegate => {
                let x = self.double(a);
                let negated = self.wip.un(T::Fneg, x, b"");
                self.double_bits(negated)
            }
            PrimOp::FloatBox => self.box_float(a),
            PrimOp::FloatUnbox => self.unbox_float(a),
            PrimOp::FloatLt => self.compare_floats(FloatCondition::Olt, a, b),
            PrimOp::FloatLtEq => self.compare_floats(FloatCondition::Ole, a, b),
            PrimOp::FloatGt => self.compare_floats(FloatCondition::Ogt, a, b),
            PrimOp::FloatGtEq => self.compare_floats(FloatCondition::Oge, a, b),
            // Exact equality, like Erlang's `=:=`: the same bits, so
            // `0.0 != -0.0`.
            PrimOp::EqFloat => {
                let equal = self.icmp(IntegerCondition::Eq, a, b);
                self.bool_word(equal)
            }
            // 1 (False) <-> 3 (True)
            PrimOp::BoolNot => {
                let two = self.int(2);
                self.bin(T::Xor, a, two)
            }
            PrimOp::EqImmediate => {
                let equal = self.icmp(IntegerCondition::Eq, a, b);
                self.bool_word(equal)
            }
            PrimOp::EqString => self.call_runtime(RuntimeFunction::StringEq, &[a, b]),
            PrimOp::Eq => self.generic_eq(a, b),
            PrimOp::StringConcat => self.call_runtime(RuntimeFunction::StringConcat, &[a, b]),
            PrimOp::StringStartsWith => {
                self.call_runtime(RuntimeFunction::StringStartsWith, &[a, b])
            }
            PrimOp::StringDropPrefix => {
                self.call_runtime(RuntimeFunction::StringDropPrefix, &[a, b])
            }
            PrimOp::Echo => self.call_runtime(RuntimeFunction::Echo, &[a, b]),
        }
    }

    /// Structural equality of two values of the same type. When either is
    /// an immediate, they are equal exactly when their words are (`Int`s are
    /// canonical, constructors without fields are their tags, and an
    /// immediate never equals an object of the same type); two objects are
    /// compared by `gleam_rt_eq`.
    fn generic_eq(&mut self, a: Value, b: Value) -> Value {
        let fast = self.block();
        let slow = self.block();
        let done = self.block();
        let either = self.bin(FunctionInstructionTag::Or, a, b);
        let either_immediate = self.is_immediate(either);
        let _ = self
            .wip
            .br_cond(either_immediate, fast, slow, WipFunctionBrCondWeights::None);
        self.switch_to(fast);
        let same = self.icmp(IntegerCondition::Eq, a, b);
        let fast_result = self.bool_word(same);
        let _ = self.wip.br(done);
        self.switch_to(slow);
        let slow_result = self.call_runtime(RuntimeFunction::Eq, &[a, b]);
        let slow_end = self.wip.cursor.block;
        let _ = self.wip.br(done);
        self.switch_to(done);
        let phi = self.wip.open_phi(Type::I64, b"");
        phi.finish_open(
            &[fast_result, slow_result],
            &[fast, slow_end],
            &mut self.wip,
        );
        phi.to_value()
    }

    // --- Ints -------------------------------------------------------------

    /// Whether `var` is known to hold a fixnum: an `Immediate` (an `Int`
    /// literal in the fixnum range, a bit array length) or a variable bound
    /// to an `Int` literal.
    fn is_fixnum(&self, var: Var) -> bool {
        self.function.repr(var) == Repr::Immediate || self.ints.contains_key(&var)
    }

    /// An `i1`: whether all the words not known to be fixnums are fixnums;
    /// `None` when they are all known to be.
    fn all_fixnums(&mut self, operands: &[(Value, bool)]) -> Option<Value> {
        let low_bits = self.low_bits(operands)?;
        let zero = self.int(0);
        Some(self.icmp(IntegerCondition::Ne, low_bits, zero))
    }

    /// An `i1`: whether a word not known to be a fixnum is a pointer; `None`
    /// when they are all known to be fixnums.
    fn any_pointer(&mut self, operands: &[(Value, bool)]) -> Option<Value> {
        let low_bits = self.low_bits(operands)?;
        let zero = self.int(0);
        Some(self.icmp(IntegerCondition::Eq, low_bits, zero))
    }

    /// The `and` of the low bits of the words not known to be fixnums.
    fn low_bits(&mut self, operands: &[(Value, bool)]) -> Option<Value> {
        let unknown: Vec<Value> = operands
            .iter()
            .filter(|(_, known)| !known)
            .map(|(word, _)| *word)
            .collect();
        let (first, rest) = unknown.split_first()?;
        let mut combined = *first;
        for word in rest {
            combined = self.bin(FunctionInstructionTag::And, combined, *word);
        }
        let one = self.int(1);
        Some(self.bin(FunctionInstructionTag::And, combined, one))
    }

    /// `lhs op rhs` with an `llvm.*.with.overflow` intrinsic: the result and
    /// whether it overflowed (an `i1`).
    fn with_overflow(
        &mut self,
        intrinsic: Intrinsic,
        lhs: Value,
        rhs: Value,
    ) -> (Value, Option<Value>) {
        let result = self.wip.call_intrinsic(
            FastMathKind::Normal,
            FunctionAttributes::NONE,
            intrinsic,
            &[Type::I64],
            &[lhs, rhs],
            b"",
        );
        let overflowed = self.wip.extract_value(result, &[1], b"");
        let value = self.wip.extract_value(result, &[0], b"");
        (value, Some(overflowed))
    }

    /// An `Int` operation: `fast` computes the result from fixnum words (and
    /// whether it is outside the fixnum range, if it can be); otherwise the
    /// runtime's `slow` computes it from the words.
    ///
    /// `fast` runs whatever the words are (its instructions have no side
    /// effects or undefined behaviour on pointers), so a single branch
    /// takes the slow path when an operand is not a fixnum or the result
    /// overflows.
    fn int_op(
        &mut self,
        operands: &[(Value, bool)],
        slow: RuntimeFunction,
        fast: impl FnOnce(&mut Self, Value, Value) -> (Value, Option<Value>),
    ) -> Value {
        let words: Vec<Value> = operands.iter().map(|(word, _)| *word).collect();
        let (a, b) = match *words.as_slice() {
            [a] => (a, a),
            [a, b] => (a, b),
            _ => panic!("an Int operation takes 1 or 2 operands"),
        };
        let not_fixnums = self.any_pointer(operands);
        let (fast_result, overflowed) = fast(self, a, b);
        let slow_needed = match (not_fixnums, overflowed) {
            (Some(not_fixnums), Some(overflowed)) => {
                Some(self.bin(FunctionInstructionTag::Or, not_fixnums, overflowed))
            }
            (condition, None) | (None, condition) => condition,
        };
        let Some(slow_needed) = slow_needed else {
            return fast_result;
        };
        let fast_end = self.wip.cursor.block;
        let slow_block = self.block();
        let done = self.block();
        let _ = self.wip.br_cond(
            slow_needed,
            slow_block,
            done,
            WipFunctionBrCondWeights::ElseLikely,
        );
        self.switch_to(slow_block);
        let slow_result = self.call_runtime(slow, &words);
        self.drop_slow_operands();
        let slow_end = self.wip.cursor.block;
        let _ = self.wip.br(done);
        self.switch_to(done);
        let phi = self.wip.open_phi(Type::I64, b"");
        phi.finish_open(
            &[fast_result, slow_result],
            &[fast_end, slow_end],
            &mut self.wip,
        );
        phi.to_value()
    }

    /// Emits the drops of `slow_drops`, on the slow path of an `Int`
    /// operation.
    fn drop_slow_operands(&mut self) {
        for dropped in std::mem::take(&mut self.slow_drops) {
            self.drop(dropped);
        }
    }

    /// An `i1`: `gleam_rt_int_compare(a, b)` (-1, 0 or 1) `condition` 0.
    fn slow_compare(&mut self, condition: IntegerCondition, a: Value, b: Value) -> Value {
        let order = self.call_runtime(RuntimeFunction::IntCompare, &[a, b]);
        let zero = self.int(0);
        self.icmp(condition, order, zero)
    }

    /// `a < b` and the like, as a Bool word.
    fn compare_ints(&mut self, condition: IntegerCondition, operands: &[(Value, bool)]) -> Value {
        let [(a, _), (b, _)] = *operands else {
            panic!("an Int comparison takes 2 operands")
        };
        let Some(fixnums) = self.all_fixnums(operands) else {
            let result = self.icmp(condition, a, b);
            return self.bool_word(result);
        };
        let fast_block = self.block();
        let slow_block = self.block();
        let done = self.block();
        let _ = self.wip.br_cond(
            fixnums,
            fast_block,
            slow_block,
            WipFunctionBrCondWeights::ThenLikely,
        );
        self.switch_to(fast_block);
        let fast_result = self.icmp(condition, a, b);
        let _ = self.wip.br(done);
        self.switch_to(slow_block);
        let slow_result = self.slow_compare(condition, a, b);
        self.drop_slow_operands();
        let slow_end = self.wip.cursor.block;
        let _ = self.wip.br(done);
        self.switch_to(done);
        let phi = self.wip.open_phi(Type::I1, b"");
        phi.finish_open(
            &[fast_result, slow_result],
            &[fast_block, slow_end],
            &mut self.wip,
        );
        self.bool_word(phi.to_value())
    }

    /// `a == b` on `Int`s, as a Bool word. Ints are canonical (a value in
    /// the fixnum range is always a fixnum), so different words are equal
    /// only when both are `BIGINT`s.
    fn int_eq(&mut self, operands: &[(Value, bool)]) -> Value {
        let [(a, a_known), (b, b_known)] = *operands else {
            panic!("int_eq takes 2 operands")
        };
        let same = self.icmp(IntegerCondition::Eq, a, b);
        if a_known || b_known {
            return self.bool_word(same);
        }
        let either = self.bin(FunctionInstructionTag::Or, a, b);
        let either_immediate = self.is_immediate(either);
        let decided = self.bin(FunctionInstructionTag::Or, same, either_immediate);
        let entry = self.wip.cursor.block;
        let slow_block = self.block();
        let done = self.block();
        let _ = self.wip.br_cond(
            decided,
            done,
            slow_block,
            WipFunctionBrCondWeights::ThenLikely,
        );
        self.switch_to(slow_block);
        let slow_result = self.slow_compare(IntegerCondition::Eq, a, b);
        let _ = self.wip.br(done);
        self.switch_to(done);
        let phi = self.wip.open_phi(Type::I1, b"");
        phi.finish_open(&[same, slow_result], &[entry, slow_block], &mut self.wip);
        self.bool_word(phi.to_value())
    }

    fn compare_floats(&mut self, condition: FloatCondition, a: Value, b: Value) -> Value {
        let x = self.double(a);
        let y = self.double(b);
        let result = self.wip.fcmp(FastMathKind::Normal, condition, x, y, b"");
        self.bool_word(result)
    }

    fn float_op(&mut self, tag: FunctionInstructionTag, a: Value, b: Value) -> Value {
        let x = self.double(a);
        let y = self.double(b);
        let result = self.bin(tag, x, y);
        self.double_bits(result)
    }
}

/// Whether the fast path of `op` is only taken when all its operands are
/// fixnums, so dropping them there does nothing (not `IntEq`, whose fast
/// path also compares a fixnum with a pointer).
fn fuses_drops(op: PrimOp) -> bool {
    matches!(
        op,
        PrimOp::IntAdd
            | PrimOp::IntSub
            | PrimOp::IntMul
            | PrimOp::IntDiv
            | PrimOp::IntRem
            | PrimOp::IntNegate
            | PrimOp::IntLt
            | PrimOp::IntLtEq
            | PrimOp::IntGt
            | PrimOp::IntGtEq
    )
}
