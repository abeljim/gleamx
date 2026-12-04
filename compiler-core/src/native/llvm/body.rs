//! Function bodies: NIR statements to basic blocks.
//!
//! A `Join` is a block whose phis are the join point's parameters; its body
//! is emitted after `rest`, once the jumps into it from `rest` are known, and
//! the phis are completed after the body (which can jump to its own join
//! point, for loops).

mod bits;

use std::collections::HashMap;

use gleam_llvm_ir::builder::{
    Alignment, Builder, CallConv, FastMathKind, FloatCondition, FunctionAttributes,
    FunctionInstructionBrCondWeights, FunctionInstructionCallKind,
    FunctionInstructionGetElementPtrKind, FunctionInstructionTag, IntConstValue, IntegerCondition,
    Intrinsic, MemoryAccessKind, Type, TypeFunctionKind, Value, WipFunction, WipFunctionBlockIndex,
    WipFunctionBrCondWeights, WipFunctionCursor,
};

use super::{
    Callee, FALSE, KIND_CLOSURE, KIND_FIELDS, KIND_FLOAT, RuntimeFunction, State, TRUE, fixnum,
    header_word, immediate, start_body,
};
use crate::native::nir::{self, Expr, ObjectLayout, PrimOp, Repr, Stmt, SwitchOn, Var};

type Block = WipFunctionBlockIndex;

const INT_OVERFLOW: &str =
    "Int overflow: arbitrary precision integers are not yet supported on the native target";

/// Defines `function`, which [`State::declare_functions`] has declared.
pub(super) fn define(state: &mut State<'_>, b: &mut Builder, function: &nir::Function) {
    let callee = state.gleam_function(b, &function.symbol, function.params.len());
    let wip = start_body(b, callee.function);
    let mut body = Body {
        wip,
        state,
        function,
        vars: vec![None; function.vars.len()],
        uncounted: vec![false; function.vars.len()],
        joins: HashMap::new(),
        overflow: None,
        ints: bits::known_ints(function),
    };
    for (index, param) in function.params.iter().enumerate() {
        let value = body.wip.arg(index as u32);
        body.bind(*param, value);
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
    vars: Vec<Option<Value>>,
    /// Variables known to hold an immediate or a static object (a literal, a
    /// constant, a function reference): `Dup` and `Drop` do nothing for them.
    uncounted: Vec<bool>,
    joins: HashMap<nir::JoinId, Join>,
    /// The block panicking with an Int overflow, shared by the function.
    overflow: Option<Block>,
    /// The `Int` literals of variables bound to one, for the bit array fast
    /// paths.
    ints: HashMap<Var, i64>,
}

impl Body<'_, '_, '_> {
    fn finish(mut self) {
        if let Some(block) = self.overflow {
            self.switch_to(block);
            let message = self.state.string(self.wip.builder, &INT_OVERFLOW.into());
            let line = self.function.line;
            self.panic(nir::PanicKind::Panic.code(), line, message.to_value());
        }
        // Blocks are created before the branches into them are known.
        for block in &mut self.wip.blocks {
            block.incoming = block.branches;
        }
        self.wip.finish();
        self.wip.deinit();
    }

    // --- Helpers ---------------------------------------------------------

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
            CallConv::CCC,
            FunctionInstructionCallKind::Normal,
            args,
        )
    }

    /// Allocates an object of `size` bytes with `header`, returning its
    /// pointer.
    fn alloc(&mut self, size: u64, header: u64) -> Value {
        let size = self.int(size);
        let pointer = self.call_runtime(RuntimeFunction::Alloc, &[size]);
        let header = self.int(header);
        self.store_at(pointer, 0, header);
        pointer
    }

    fn word_of(&mut self, pointer: Value) -> Value {
        self.wip
            .cast(FunctionInstructionTag::Ptrtoint, pointer, Type::I64, b"")
    }

    // --- Statements ------------------------------------------------------

    fn stmt(&mut self, stmt: &Stmt) {
        nir::with_stack(|| self.stmt_unguarded(stmt))
    }

    fn stmt_unguarded(&mut self, mut stmt: &Stmt) {
        loop {
            match stmt {
                Stmt::Let { var, expr, body } => {
                    if let Stmt::Return(returned) = &**body
                        && returned == var
                        && let Some(result) = self.tail_call(expr)
                    {
                        let _ = self.wip.ret(result);
                        return;
                    }
                    let value = self.expr(expr);
                    self.bind(*var, value);
                    let uncounted = match expr {
                        Expr::Var(other) => self.is_uncounted(*other),
                        Expr::Int(_)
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

    /// A panic in the current function, at `line`.
    fn panic(&mut self, kind: u32, line: u32, message: Value) {
        let symbol = self.function.symbol.clone();
        let prefix = format!("{}.", self.state.module.name);
        let name = symbol.strip_prefix(prefix.as_str()).unwrap_or(&symbol);
        self.panic_in(kind, name, line, message);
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
                let args = self.vars(args);
                self.prim(*op, &args)
            }
            Expr::Construct { tag, fields } => {
                let header = header_word(1, *tag, KIND_FIELDS, fields.len());
                let pointer = self.alloc(8 + 8 * fields.len() as u64, header);
                for (index, field) in fields.iter().enumerate() {
                    let value = self.var(*field);
                    self.store_at(pointer, 8 + 8 * index as u64, value);
                }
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
                let offset = match layout {
                    ObjectLayout::Fields(_) => 8 + 8 * *index as u64,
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

    /// Branches to the overflow panic if `overflowed` (an `i1`) is set.
    fn check_overflow(&mut self, overflowed: Value) {
        let panic = match self.overflow {
            Some(block) => block,
            None => {
                let block = self.block();
                self.overflow = Some(block);
                block
            }
        };
        let ok = self.block();
        let _ = self
            .wip
            .br_cond(overflowed, panic, ok, WipFunctionBrCondWeights::None);
        self.switch_to(ok);
    }

    /// `lhs op rhs` with an `llvm.*.with.overflow` intrinsic, panicking on
    /// overflow.
    fn checked(&mut self, intrinsic: Intrinsic, lhs: Value, rhs: Value) -> Value {
        let result = self.wip.call_intrinsic(
            FastMathKind::Normal,
            FunctionAttributes::NONE,
            intrinsic,
            &[Type::I64],
            &[lhs, rhs],
            b"",
        );
        let overflowed = self.wip.extract_value(result, &[1], b"");
        self.check_overflow(overflowed);
        self.wip.extract_value(result, &[0], b"")
    }

    /// The `double` of a `Float` object.
    fn unbox_float(&mut self, word: Value) -> Value {
        let pointer = self.at(word, 8);
        self.load(Type::DOUBLE, pointer, 8)
    }

    /// A new `Float` object holding `x`.
    fn box_float(&mut self, x: Value) -> Value {
        let pointer = self.alloc(16, header_word(1, 0, KIND_FLOAT, 0));
        self.store_at(pointer, 8, x);
        self.word_of(pointer)
    }

    fn prim(&mut self, op: PrimOp, args: &[Value]) -> Value {
        use FunctionInstructionTag as T;
        let (a, b) = match *args {
            [a] if op.arity() == 1 => (a, a),
            [a, b] if op.arity() == 2 => (a, b),
            _ => panic!("{} takes {} arguments", op.name(), op.arity()),
        };
        match op {
            // a + b - 1 = ((x + y) << 1) | 1
            PrimOp::IntAdd => {
                let one = self.int(1);
                let b = self.bin(T::Sub, b, one);
                self.checked(Intrinsic::SaddWithOverflow, a, b)
            }
            // a - (b - 1) = ((x - y) << 1) | 1
            PrimOp::IntSub => {
                let one = self.int(1);
                let b = self.bin(T::Sub, b, one);
                self.checked(Intrinsic::SsubWithOverflow, a, b)
            }
            // (a - 1) * y + 1 = ((x * y) << 1) | 1
            PrimOp::IntMul => {
                let one = self.int(1);
                let a = self.bin(T::Sub, a, one);
                let y = self.bin(T::Ashr, b, one);
                let product = self.checked(Intrinsic::SmulWithOverflow, a, y);
                self.bin(T::Or, product, one)
            }
            PrimOp::IntDiv | PrimOp::IntRem => {
                let one = self.int(1);
                let zero = self.int(0);
                let x = self.bin(T::Ashr, a, one);
                let y = self.bin(T::Ashr, b, one);
                let by_zero = self.icmp(IntegerCondition::Eq, y, zero);
                let divisor = self.select(by_zero, one, y);
                let tag = if op == PrimOp::IntDiv {
                    T::Sdiv
                } else {
                    T::Srem
                };
                let result = self.bin(tag, x, divisor);
                let result = self.select(by_zero, zero, result);
                // Only -2^62 / -1 is out of range.
                let doubled = if op == PrimOp::IntDiv {
                    self.checked(Intrinsic::SaddWithOverflow, result, result)
                } else {
                    self.bin(T::Shl, result, one)
                };
                self.bin(T::Or, doubled, one)
            }
            // 2 - a = ((-x) << 1) | 1
            PrimOp::IntNegate => {
                let two = self.int(2);
                self.checked(Intrinsic::SsubWithOverflow, two, a)
            }
            // Fixnums compare like the integers they encode.
            PrimOp::IntLt => self.compare_ints(IntegerCondition::Slt, a, b),
            PrimOp::IntLtEq => self.compare_ints(IntegerCondition::Sle, a, b),
            PrimOp::IntGt => self.compare_ints(IntegerCondition::Sgt, a, b),
            PrimOp::IntGtEq => self.compare_ints(IntegerCondition::Sge, a, b),
            PrimOp::FloatAdd => self.float_op(T::Fadd, a, b),
            PrimOp::FloatSub => self.float_op(T::Fsub, a, b),
            PrimOp::FloatMul => self.float_op(T::Fmul, a, b),
            PrimOp::FloatDiv => {
                let x = self.unbox_float(a);
                let y = self.unbox_float(b);
                let quotient = self.bin(T::Fdiv, x, y);
                let zero = self.wip.builder.double_value(0.0);
                let by_zero =
                    self.wip
                        .fcmp(FastMathKind::Normal, FloatCondition::Oeq, y, zero, b"");
                let result = self.select(by_zero, zero, quotient);
                self.box_float(result)
            }
            PrimOp::FloatNegate => {
                let x = self.unbox_float(a);
                let negated = self.wip.un(T::Fneg, x, b"");
                self.box_float(negated)
            }
            PrimOp::FloatLt => self.compare_floats(FloatCondition::Olt, a, b),
            PrimOp::FloatLtEq => self.compare_floats(FloatCondition::Ole, a, b),
            PrimOp::FloatGt => self.compare_floats(FloatCondition::Ogt, a, b),
            PrimOp::FloatGtEq => self.compare_floats(FloatCondition::Oge, a, b),
            PrimOp::EqFloat => self.compare_floats(FloatCondition::Oeq, a, b),
            // 1 (False) <-> 3 (True)
            PrimOp::BoolNot => {
                let two = self.int(2);
                self.bin(T::Xor, a, two)
            }
            PrimOp::EqImmediate => self.compare_ints(IntegerCondition::Eq, a, b),
            PrimOp::EqString => self.call_runtime(RuntimeFunction::StringEq, &[a, b]),
            PrimOp::Eq => self.call_runtime(RuntimeFunction::Eq, &[a, b]),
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

    fn compare_ints(&mut self, condition: IntegerCondition, a: Value, b: Value) -> Value {
        let result = self.icmp(condition, a, b);
        self.bool_word(result)
    }

    fn compare_floats(&mut self, condition: FloatCondition, a: Value, b: Value) -> Value {
        let x = self.unbox_float(a);
        let y = self.unbox_float(b);
        let result = self.wip.fcmp(FastMathKind::Normal, condition, x, y, b"");
        self.bool_word(result)
    }

    fn float_op(&mut self, tag: FunctionInstructionTag, a: Value, b: Value) -> Value {
        let x = self.unbox_float(a);
        let y = self.unbox_float(b);
        let result = self.bin(tag, x, y);
        self.box_float(result)
    }
}
