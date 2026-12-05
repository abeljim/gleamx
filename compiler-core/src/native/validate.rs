//! Checks that NIR is well formed, and after `rc` that reference counting is
//! balanced.
//!
//! Before and after `rc`:
//!
//! - every variable is defined once (as a parameter, by a `let`, or as a join
//!   point parameter), exists in `vars`, and is only used in its scope;
//! - every join point is defined once and every `Jump` targets a join point
//!   in scope (its own body, for loops) with the right number of arguments;
//! - primitive operations, calls to functions of the same module and calls
//!   to the module's externals have the right number of arguments; objects
//!   have at most 255 fields, constructed ones at least one; field indices are
//!   within the layout, and so are raw fields; switch keys are distinct (and
//!   fixnums for `Int` switches); `Int` literals are fixnums and `BigInt`
//!   literals are not; the raw fields of constant objects are `Float`s;
//! - custom type descriptors are defined once, their fields only use the
//!   type's parameters, and an `Inspect`'s type uses none;
//! - unboxed `Float`s ([`Repr::Float`]) are only used where one is expected
//!   (see [`floats`]).
//!
//! Before `rc` there is no `Dup` or `Drop`. After `rc`, an abstract
//! interpretation of every path checks linearity: each counted variable is
//! consumed exactly once. It tracks how many references each variable owns;
//! a `Field` result owns none but is valid while its object is alive. A
//! consuming use or `Drop` takes a reference, `Dup` adds one. At a `Return`
//! nothing may be left; at a `Jump` exactly the join point's free variables
//! may be left, one reference each (its body consumes them). A join body is
//! checked once, owning its parameters and its free variables. A `Panic`
//! path may leak (the program exits).

use super::nir::{
    BitArrayOp, ConstantValue, Expr, Function, JoinId, Module, ObjectLayout, Repr, Segment, Stmt,
    SwitchOn, TypeDesc, Var, is_raw, with_stack,
};
use super::nir::{MAX_FIXNUM, MIN_FIXNUM, fixnum_value};
use super::rc::{
    Operands, Signatures, VarSet, borrowed_vars, join_free_vars, lender, let_operands, signatures,
};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The output of `lower`: no `Dup` or `Drop`.
    BeforeRc,
    /// The output of `rc`: reference counting must balance.
    AfterRc,
}

/// The most value fields an object can have.
const MAX_FIELDS: u32 = 255;

pub fn module(module: &Module, phase: Phase) -> Result<(), Vec<String>> {
    let mut errors = vec![];
    let mut symbols = HashSet::new();
    for function in &module.functions {
        if !symbols.insert(&function.symbol) {
            errors.push(format!("function {} is defined twice", function.symbol));
        }
    }
    let mut custom_types = HashSet::new();
    for custom_type in &module.custom_types {
        if !custom_types.insert(&custom_type.symbol) {
            errors.push(format!("type {} is defined twice", custom_type.symbol));
        }
        for constructor in &custom_type.constructors {
            for field in &constructor.fields {
                if let Some(error) = type_desc(field, custom_type.parameters) {
                    errors.push(format!(
                        "type {} constructor {}: {error}",
                        custom_type.symbol, constructor.name
                    ));
                }
            }
        }
    }
    for constant in &module.constants {
        if let Some(error) = constant_value(&constant.value) {
            errors.push(format!("constant {}: {error}", constant.symbol));
        }
    }
    for function in &module.functions {
        errors.extend(self::function(module, function, phase));
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Whether raw field mask `raw` has a bit for a field beyond `count`.
fn raw_beyond(raw: u64, count: usize) -> bool {
    count < 64 && raw >> count != 0
}

/// Why a constant value is invalid, if it is: an object without fields or
/// with more than 255, or whose raw fields are not `Float`s.
fn constant_value(value: &ConstantValue) -> Option<String> {
    match value {
        ConstantValue::Object { fields, raw, .. } => {
            if fields.is_empty() || fields.len() > MAX_FIELDS as usize {
                return Some(format!("object with {} fields", fields.len()));
            }
            if raw_beyond(*raw, fields.len()) {
                return Some(format!(
                    "raw fields {raw:#x} beyond {} fields",
                    fields.len()
                ));
            }
            fields.iter().enumerate().find_map(|(index, field)| {
                let raw_field = is_raw(*raw, index as u32);
                if raw_field && !matches!(field, ConstantValue::Float(_)) {
                    Some(format!("raw field {index} is not a Float"))
                } else {
                    constant_value(field)
                }
            })
        }
        ConstantValue::Int(_)
        | ConstantValue::BigInt(_)
        | ConstantValue::Float(_)
        | ConstantValue::String(_)
        | ConstantValue::Nullary { .. }
        | ConstantValue::FunctionRef { .. }
        | ConstantValue::ConstantRef(_)
        | ConstantValue::BitArray { .. } => None,
    }
}

/// Why a type descriptor is invalid where `parameters` type parameters are in
/// scope, if it is.
fn type_desc(desc: &TypeDesc, parameters: u32) -> Option<String> {
    match desc {
        TypeDesc::Param(n) if *n >= parameters => Some(format!(
            "type parameter ${n} with {parameters} parameters in scope"
        )),
        TypeDesc::List(element) => type_desc(element, parameters),
        TypeDesc::Result(first, second) | TypeDesc::Dict(first, second) => {
            type_desc(first, parameters).or_else(|| type_desc(second, parameters))
        }
        TypeDesc::Tuple(descs) | TypeDesc::Custom { args: descs, .. } => {
            descs.iter().find_map(|desc| type_desc(desc, parameters))
        }
        TypeDesc::Param(_)
        | TypeDesc::Unknown
        | TypeDesc::Int
        | TypeDesc::Float
        | TypeDesc::String
        | TypeDesc::BitArray
        | TypeDesc::UtfCodepoint
        | TypeDesc::Bool
        | TypeDesc::Nil
        | TypeDesc::Fn { .. } => None,
    }
}

pub fn function(module: &Module, function: &Function, phase: Phase) -> Vec<String> {
    let signatures = signatures(module);
    let mut checker = Checker {
        module,
        function,
        phase,
        errors: vec![],
        defined: HashSet::new(),
        in_scope: HashSet::new(),
        joins_defined: HashSet::new(),
        joins_in_scope: HashMap::new(),
        join_free: join_free_vars(function, &signatures),
        borrowed: borrowed_vars(function, &signatures),
        lent: function.lent.iter().copied().collect(),
        signatures,
    };
    for param in &function.params {
        checker.define(*param);
    }
    checker.stmt(&function.body);
    checker.errors.extend(floats(module, function));
    if checker.errors.is_empty() && phase == Phase::AfterRc {
        let mut state = State::default();
        for param in &function.params {
            if checker.counted(*param) && !function.borrowed.contains(param) {
                state.add(*param);
            }
        }
        checker.linear(&function.body, state);
    }
    checker
        .errors
        .into_iter()
        .map(|error| format!("{}: {error}", function.symbol))
        .collect()
}

struct Checker<'a> {
    module: &'a Module,
    function: &'a Function,
    phase: Phase,
    errors: Vec<String>,
    defined: HashSet<Var>,
    in_scope: HashSet<Var>,
    joins_defined: HashSet<JoinId>,
    /// Join points in scope, with their arity.
    joins_in_scope: HashMap<JoinId, usize>,
    join_free: HashMap<JoinId, VarSet>,
    /// Borrowed parameters and what is borrowed from them: alive
    /// throughout.
    borrowed: VarSet,
    /// [`Function::lent`]: alive while their lenders are.
    lent: HashMap<Var, Var>,
    signatures: Signatures,
}

impl Checker<'_> {
    fn error(&mut self, error: String) {
        self.errors.push(error);
    }

    fn exists(&self, var: Var) -> bool {
        (var.0 as usize) < self.function.vars.len()
    }

    fn counted(&self, var: Var) -> bool {
        self.exists(var) && self.function.repr(var).is_counted()
    }

    fn define(&mut self, var: Var) {
        if !self.exists(var) {
            self.error(format!("v{} is not in the variable table", var.0));
            return;
        }
        if !self.defined.insert(var) {
            self.error(format!("v{} is defined twice", var.0));
        }
        let _ = self.in_scope.insert(var);
    }

    fn leave(&mut self, var: Var) {
        let _ = self.in_scope.remove(&var);
    }

    fn use_(&mut self, var: Var) {
        if !self.exists(var) {
            self.error(format!("v{} is not in the variable table", var.0));
        } else if !self.in_scope.contains(&var) {
            self.error(format!("v{} is used out of scope", var.0));
        }
    }

    // --- Structure and scope --------------------------------------------

    fn stmt(&mut self, stmt: &Stmt) {
        with_stack(|| self.stmt_unguarded(stmt))
    }

    fn stmt_unguarded(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Let { var, expr, body } => {
                self.expr(expr);
                self.define(*var);
                self.stmt(body);
                self.leave(*var);
            }
            Stmt::Return(var) => self.use_(*var),
            Stmt::Switch {
                value,
                on,
                cases,
                default,
            } => {
                self.use_(*value);
                let mut keys = HashSet::new();
                for (key, case) in cases {
                    if !keys.insert(*key) {
                        self.error(format!("switch on v{} has case {key} twice", value.0));
                    }
                    if *on == SwitchOn::Tag && *key < 0 {
                        self.error(format!("switch on v{} has negative tag {key}", value.0));
                    }
                    if *on == SwitchOn::Int && !is_fixnum(*key) {
                        self.error(format!(
                            "switch on v{} has case {key} outside the fixnum range",
                            value.0
                        ));
                    }
                    self.stmt(case);
                }
                self.stmt(default);
            }
            Stmt::If {
                condition,
                then,
                otherwise,
            } => {
                self.use_(*condition);
                self.stmt(then);
                self.stmt(otherwise);
            }
            Stmt::Join {
                id,
                params,
                body,
                rest,
            } => {
                if !self.joins_defined.insert(*id) {
                    self.error(format!("join point j{} is defined twice", id.0));
                }
                let shadowed = self.joins_in_scope.insert(*id, params.len());
                for param in params {
                    self.define(*param);
                }
                self.stmt(body);
                for param in params {
                    self.leave(*param);
                }
                self.stmt(rest);
                match shadowed {
                    Some(arity) => _ = self.joins_in_scope.insert(*id, arity),
                    None => _ = self.joins_in_scope.remove(id),
                }
            }
            Stmt::Jump { id, args } => {
                for arg in args {
                    self.use_(*arg);
                }
                match self.joins_in_scope.get(id) {
                    None => self.error(format!("jump to j{} which is not in scope", id.0)),
                    Some(arity) if *arity != args.len() => self.error(format!(
                        "jump to j{} with {} arguments, it takes {arity}",
                        id.0,
                        args.len()
                    )),
                    Some(_) => {}
                }
            }
            Stmt::Dup { var, body } | Stmt::Drop { var, body } => {
                let what = if matches!(stmt, Stmt::Dup { .. }) {
                    "dup"
                } else {
                    "drop"
                };
                if self.phase == Phase::BeforeRc {
                    self.error(format!("{what} of v{} before rc", var.0));
                }
                self.use_(*var);
                if self.exists(*var) && !self.counted(*var) {
                    self.error(format!("{what} of immediate v{}", var.0));
                }
                self.stmt(body);
            }
            Stmt::Panic { message, .. } => {
                if let Some(message) = message {
                    self.use_(*message);
                }
            }
        }
    }

    fn expr(&mut self, expr: &Expr) {
        for var in Operands::of(expr).vars() {
            self.use_(*var);
        }
        match expr {
            Expr::Prim { op, args } => {
                if args.len() != op.arity() {
                    self.error(format!(
                        "{} with {} arguments, it takes {}",
                        op.name(),
                        args.len(),
                        op.arity()
                    ));
                }
            }
            Expr::Call { symbol, args } => {
                let callee = self.module.functions.iter().find(|f| &f.symbol == symbol);
                if let Some(callee) = callee
                    && callee.params.len() != args.len()
                {
                    self.error(format!(
                        "call to {symbol} with {} arguments, it takes {}",
                        args.len(),
                        callee.params.len()
                    ));
                }
            }
            Expr::CallExternal { symbol, args } => {
                match self.module.externals.iter().find(|e| &e.symbol == symbol) {
                    None => self.error(format!("call to undeclared external {symbol}")),
                    Some(external) if external.arity as usize != args.len() => self.error(format!(
                        "call to external {symbol} with {} arguments, it takes {}",
                        args.len(),
                        external.arity
                    )),
                    Some(_) => {}
                }
            }
            Expr::Construct { fields, raw, .. } | Expr::Reuse { fields, raw, .. } => {
                if fields.is_empty() {
                    self.error("construct without fields".into());
                }
                if fields.len() > MAX_FIELDS as usize {
                    self.error(format!("construct with {} fields", fields.len()));
                }
                if raw_beyond(*raw, fields.len()) {
                    self.error(format!(
                        "construct with raw fields {raw:#x} beyond its {} fields",
                        fields.len()
                    ));
                }
            }
            Expr::MakeClosure { captures, .. } => {
                if captures.len() > MAX_FIELDS as usize {
                    self.error(format!("closure with {} captures", captures.len()));
                }
            }
            Expr::Field {
                object,
                index,
                layout,
            } => {
                let count = match layout {
                    ObjectLayout::Fields { count, .. } | ObjectLayout::Closure(count) => *count,
                };
                if count > MAX_FIELDS || *index >= count {
                    self.error(format!(
                        "field {index} of v{} with layout of {count} fields",
                        object.0
                    ));
                }
                if let ObjectLayout::Fields { raw, .. } = layout
                    && raw_beyond(*raw, count as usize)
                {
                    self.error(format!(
                        "field {index} of v{} with raw fields {raw:#x} beyond its {count} fields",
                        object.0
                    ));
                }
            }
            Expr::Inspect { type_, .. } => {
                if let Some(error) = type_desc(type_, 0) {
                    self.error(format!("inspect: {error}"));
                }
            }
            Expr::BitArray(op) => self.bit_array_op(op),
            Expr::Int(n) => {
                if !is_fixnum(*n) {
                    self.error(format!("Int literal {n} outside the fixnum range"));
                }
            }
            Expr::BigInt(n) => {
                if fixnum_value(n).is_some() {
                    self.error(format!("BigInt literal {n} in the fixnum range"));
                }
            }
            Expr::Reset { object, kept, .. } => {
                if !self.counted(*object) {
                    self.error(format!("reset of the uncounted v{}", object.0));
                }
                for (_, var) in kept {
                    self.use_(*var);
                }
            }
            Expr::Var(_)
            | Expr::Float(_)
            | Expr::String(_)
            | Expr::Nullary { .. }
            | Expr::Constant(_)
            | Expr::FunctionRef { .. }
            | Expr::CallClosure { .. } => {}
        }
    }

    /// Bit array operands: bit arrays, strings and floats are boxed, code
    /// points immediate, `Int`s (values, sizes and offsets) not boxed;
    /// literal bytes hold their bits.
    fn bit_array_op(&mut self, op: &BitArrayOp) {
        let function = self.function;
        let mut errors = vec![];
        let mut expect = |var: Var, repr: Repr, what: &str| {
            let actual = function.repr(var);
            if actual != repr && actual != Repr::Any {
                errors.push(format!("bit array {what} v{} is {actual:?}", var.0));
            }
        };
        let literal = |bytes: &[u8], size: u64| (bytes.len() as u64) * 8 >= size;
        match op {
            BitArrayOp::Build(segments) => {
                for segment in segments {
                    match segment {
                        Segment::Literal { bytes, size } => {
                            if !literal(bytes, *size) {
                                self.errors
                                    .push(format!("literal segment of {size} bits is too short"));
                            }
                        }
                        Segment::Int { value, size, .. } => {
                            expect(*value, Repr::Immediate, "int segment");
                            expect(*size, Repr::Immediate, "segment size");
                        }
                        Segment::Float { value, size, .. } => {
                            expect(*value, Repr::Float, "float segment");
                            expect(*size, Repr::Immediate, "segment size");
                        }
                        Segment::Bits { value, size } => {
                            expect(*value, Repr::Boxed, "bits segment");
                            if let Some(size) = size {
                                expect(*size, Repr::Immediate, "segment size");
                            }
                        }
                        Segment::String { value, .. } => {
                            expect(*value, Repr::Boxed, "string segment")
                        }
                        Segment::Codepoint { value, .. } => {
                            expect(*value, Repr::Immediate, "codepoint segment")
                        }
                    }
                }
            }
            BitArrayOp::Length { bits } => expect(*bits, Repr::Boxed, "operand"),
            BitArrayOp::ReadInt {
                bits, offset, size, ..
            }
            | BitArrayOp::ReadFloat {
                bits, offset, size, ..
            }
            | BitArrayOp::IsFiniteFloat {
                bits, offset, size, ..
            } => {
                expect(*bits, Repr::Boxed, "operand");
                expect(*offset, Repr::Immediate, "offset");
                expect(*size, Repr::Immediate, "size");
            }
            BitArrayOp::CodepointLength { bits, offset, .. }
            | BitArrayOp::ReadCodepoint { bits, offset, .. } => {
                expect(*bits, Repr::Boxed, "operand");
                expect(*offset, Repr::Immediate, "offset");
            }
            BitArrayOp::Slice { bits, offset, size } => {
                expect(*bits, Repr::Boxed, "operand");
                expect(*offset, Repr::Immediate, "offset");
                if let Some(size) = size {
                    expect(*size, Repr::Immediate, "size");
                }
            }
            BitArrayOp::Matches {
                bits,
                offset,
                expected,
                size,
            } => {
                expect(*bits, Repr::Boxed, "operand");
                expect(*offset, Repr::Immediate, "offset");
                if !literal(expected, *size) {
                    self.errors
                        .push(format!("bits_matches of {size} bits is too short"));
                }
            }
        }
        self.errors.extend(errors);
    }

    // --- Linearity ------------------------------------------------------

    fn linear(&mut self, stmt: &Stmt, state: State) {
        with_stack(|| self.linear_unguarded(stmt, state))
    }

    fn linear_unguarded(&mut self, stmt: &Stmt, mut state: State) {
        match stmt {
            Stmt::Let { var, expr, body } => {
                let var_counted = self.counted(*var);
                let (consumed, borrowed) = let_operands(expr, var_counted, &self.signatures);
                for operand in consumed {
                    self.consume(&mut state, operand, "consumed");
                }
                for operand in borrowed {
                    self.borrow(&state, operand);
                }
                if let Expr::Reset { object, kept, .. } = expr {
                    // The kept fields take over the object's references.
                    for (_, field) in kept {
                        if state.borrowed_from.remove(field) == Some(*object) {
                            state.add(*field);
                        } else {
                            self.error(format!(
                                "reset of v{} keeps v{}, which is not borrowed from it",
                                object.0, field.0
                            ));
                        }
                    }
                }
                if var_counted {
                    match lender(expr, &self.signatures) {
                        Some(lender) => {
                            let _ = state.borrowed_from.insert(*var, lender);
                        }
                        None => state.add(*var),
                    }
                }
                self.linear(body, state)
            }
            Stmt::Return(var)
                if self.function.borrowed_return.is_some() && self.borrowed.contains(var) =>
            {
                // Returned without a reference: the caller borrows it too.
                self.leaks(&state, &VarSet::new(), "return");
            }
            Stmt::Return(var) => {
                self.consume(&mut state, *var, "returned");
                self.leaks(&state, &VarSet::new(), "return");
            }
            Stmt::Switch {
                value,
                cases,
                default,
                ..
            } => {
                self.borrow(&state, *value);
                for (_, case) in cases {
                    self.linear(case, state.clone());
                }
                self.linear(default, state);
            }
            Stmt::If {
                condition,
                then,
                otherwise,
            } => {
                self.borrow(&state, *condition);
                self.linear(then, state.clone());
                self.linear(otherwise, state);
            }
            Stmt::Join {
                id,
                params,
                body,
                rest,
            } => {
                let mut body_state = State::default();
                let handed_over = self.handed_over(*id);
                for var in params.iter().chain(&handed_over) {
                    if self.counted(*var) {
                        body_state.add(*var);
                    }
                }
                self.linear(body, body_state);
                self.linear(rest, state);
            }
            Stmt::Jump { id, args } => {
                for arg in args {
                    self.consume(&mut state, *arg, "passed to a join point");
                }
                let handed_over = self.handed_over(*id);
                self.leaks(&state, &handed_over, &format!("jump to j{}", id.0));
            }
            Stmt::Dup { var, body } => {
                if self.alive(&state, *var) {
                    state.add(*var);
                } else {
                    self.error(format!("dup of v{} which is not alive", var.0));
                }
                self.linear(body, state)
            }
            Stmt::Drop { var, body } => {
                self.consume(&mut state, *var, "dropped");
                self.linear(body, state)
            }
            Stmt::Panic { message, .. } => {
                if let Some(message) = message {
                    self.borrow(&state, *message);
                }
            }
        }
    }

    fn handed_over(&self, id: JoinId) -> VarSet {
        self.join_free.get(&id).cloned().unwrap_or_default()
    }

    fn alive(&self, state: &State, var: Var) -> bool {
        let mut var = var;
        loop {
            // An immediate (or what is borrowed from one: a static object)
            // needs no reference.
            if !self.counted(var) || state.owned(var) > 0 || self.borrowed.contains(&var) {
                return true;
            }
            match state.borrowed_from.get(&var).or(self.lent.get(&var)) {
                Some(lender) => var = *lender,
                None => return false,
            }
        }
    }

    fn borrow(&mut self, state: &State, var: Var) {
        if self.counted(var) && !self.alive(state, var) {
            self.error(format!("v{} is read but not alive", var.0));
        }
    }

    fn consume(&mut self, state: &mut State, var: Var, how: &str) {
        if !self.counted(var) {
            return;
        }
        if let Some(owned) = state.owned.get_mut(&var)
            && *owned > 0
        {
            *owned -= 1;
        } else if state.borrowed_from.contains_key(&var) {
            self.error(format!("v{} is {how} but is a borrowed field", var.0));
        } else {
            self.error(format!("v{} is {how} but not owned", var.0));
        }
    }

    /// Checks that `state` owns one reference to each of `expected`, and
    /// nothing else.
    fn leaks(&mut self, state: &State, expected: &VarSet, at: &str) {
        let mut vars: VarSet = state.owned.keys().copied().collect();
        vars.extend(expected.iter().copied());
        for var in vars {
            let owned = state.owned(var);
            let expected = u32::from(expected.contains(&var));
            if owned != expected {
                self.error(format!(
                    "v{} has {owned} references at {at}, expected {expected}",
                    var.0
                ));
            }
        }
    }
}

/// The references each variable owns on one path.
#[derive(Clone, Default)]
struct State {
    owned: HashMap<Var, u32>,
    /// For a `Field` result: the object it is borrowed from.
    borrowed_from: HashMap<Var, Var>,
}

impl State {
    fn owned(&self, var: Var) -> u32 {
        self.owned.get(&var).copied().unwrap_or(0)
    }

    fn add(&mut self, var: Var) {
        *self.owned.entry(var).or_default() += 1;
    }
}

/// Checks that unboxed `Float`s ([`Repr::Float`]) and words are not mixed
/// up: `Float` primitives take and give unboxed `Float`s, `float_box` and
/// `float_unbox` convert, a raw field is an unboxed `Float` (constructed
/// from one and read into one), another `Field` may read a boxed `Float`
/// into an unboxed one, and a literal can be either. Everything else takes
/// words: other fields, captures, closure and external calls, inspected
/// values, switches,
/// conditions, panic messages and bit array operands (but `Float` segments).
/// A move keeps the representation, jump arguments have their parameters'
/// representation, calls to functions of the module pass their parameters'
/// representation, and the function returns the same representation
/// everywhere.
fn floats(module: &Module, function: &Function) -> Vec<String> {
    let mut checker = FloatChecker {
        module,
        function,
        errors: vec![],
        joins: HashMap::new(),
        returns: None,
    };
    checker.stmt(&function.body);
    checker.errors
}

struct FloatChecker<'a> {
    module: &'a Module,
    function: &'a Function,
    errors: Vec<String>,
    /// The parameters of the join points seen so far.
    joins: HashMap<JoinId, &'a [Var]>,
    /// Whether the first `Return` seen returns an unboxed `Float`.
    returns: Option<bool>,
}

impl<'a> FloatChecker<'a> {
    fn is_float(&self, var: Var) -> bool {
        self.function.repr(var) == Repr::Float
    }

    /// Checks that `var` is an unboxed `Float` exactly when `float`.
    fn expect(&mut self, var: Var, float: bool, what: &str) {
        if self.is_float(var) != float {
            let expected = if float { "an unboxed Float" } else { "a word" };
            self.errors
                .push(format!("{what} v{} is not {expected}", var.0));
        }
    }

    fn stmt(&mut self, stmt: &'a Stmt) {
        with_stack(|| self.stmt_unguarded(stmt))
    }

    fn stmt_unguarded(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::Let { var, expr, body } => {
                self.let_(*var, expr);
                self.stmt(body);
            }
            Stmt::Return(var) => {
                let float = self.is_float(*var);
                match self.returns {
                    None => self.returns = Some(float),
                    Some(returns) if returns != float => self.errors.push(format!(
                        "returns v{} but also returns {}",
                        var.0,
                        if returns { "unboxed Floats" } else { "words" }
                    )),
                    Some(_) => {}
                }
            }
            Stmt::Switch {
                value,
                cases,
                default,
                ..
            } => {
                self.expect(*value, false, "switch on");
                for (_, case) in cases {
                    self.stmt(case);
                }
                self.stmt(default);
            }
            Stmt::If {
                condition,
                then,
                otherwise,
            } => {
                self.expect(*condition, false, "condition");
                self.stmt(then);
                self.stmt(otherwise);
            }
            Stmt::Join {
                id,
                params,
                body,
                rest,
            } => {
                let _ = self.joins.insert(*id, params);
                self.stmt(body);
                self.stmt(rest);
            }
            Stmt::Jump { id, args } => {
                if let Some(params) = self.joins.get(id).copied() {
                    for (arg, param) in args.iter().zip(params) {
                        let float = self.is_float(*param);
                        self.expect(*arg, float, &format!("argument to j{}", id.0));
                    }
                }
            }
            Stmt::Dup { body, .. } | Stmt::Drop { body, .. } => self.stmt(body),
            Stmt::Panic { message, .. } => {
                if let Some(message) = message {
                    self.expect(*message, false, "panic message");
                }
            }
        }
    }

    fn let_(&mut self, var: Var, expr: &Expr) {
        use super::nir::PrimOp as P;
        let float = self.is_float(var);
        let result = |this: &mut Self, expected: bool| {
            if float != expected {
                this.expect(var, expected, "result");
            }
        };
        match expr {
            Expr::Var(other) => self.expect(*other, float, "moved"),
            // A raw field is an unboxed `Float`.
            Expr::Field { index, layout, .. } if layout.is_raw(*index) => result(self, true),
            // A literal is unboxed or a static object, another field read may
            // unbox.
            Expr::Float(_) | Expr::Field { .. } => {}
            Expr::Prim { op, args } => {
                let (operands, returns) = match op {
                    P::FloatAdd | P::FloatSub | P::FloatMul | P::FloatDiv | P::FloatNegate => {
                        (true, true)
                    }
                    P::FloatLt | P::FloatLtEq | P::FloatGt | P::FloatGtEq | P::EqFloat => {
                        (true, false)
                    }
                    P::FloatBox => (true, false),
                    P::FloatUnbox => (false, true),
                    _ => (false, false),
                };
                for arg in args {
                    self.expect(*arg, operands, op.name());
                }
                result(self, returns);
            }
            Expr::Call { symbol, args } => {
                let callee = self.module.functions.iter().find(|f| &f.symbol == symbol);
                if let Some(callee) = callee {
                    for (arg, param) in args.iter().zip(&callee.params) {
                        let float = callee.repr(*param) == Repr::Float;
                        self.expect(*arg, float, &format!("argument to {symbol}"));
                    }
                }
            }
            Expr::CallClosure { closure, args } => {
                self.expect(*closure, false, "closure");
                for arg in args {
                    self.expect(*arg, false, "closure argument");
                }
                result(self, false);
            }
            Expr::CallExternal { args, .. } => {
                for arg in args {
                    self.expect(*arg, false, "external argument");
                }
                result(self, false);
            }
            Expr::MakeClosure { captures, .. } => {
                for capture in captures {
                    self.expect(*capture, false, "capture");
                }
                result(self, false);
            }
            Expr::Construct { fields, raw, .. } => {
                for (index, field) in fields.iter().enumerate() {
                    self.expect(*field, is_raw(*raw, index as u32), "field");
                }
                result(self, false);
            }
            Expr::Reuse {
                token, fields, raw, ..
            } => {
                self.expect(*token, false, "reuse token");
                for (index, field) in fields.iter().enumerate() {
                    self.expect(*field, is_raw(*raw, index as u32), "field");
                }
                result(self, false);
            }
            Expr::Reset { object, kept, .. } => {
                self.expect(*object, false, "reset object");
                for (_, field) in kept {
                    self.expect(*field, false, "kept field");
                }
                result(self, false);
            }
            Expr::Inspect { value, .. } => {
                self.expect(*value, false, "inspected value");
                result(self, false);
            }
            Expr::BitArray(op) => {
                let floats: Vec<Var> = match op {
                    BitArrayOp::Build(segments) => segments
                        .iter()
                        .filter_map(|segment| match segment {
                            Segment::Float { value, .. } => Some(*value),
                            _ => None,
                        })
                        .collect(),
                    _ => vec![],
                };
                // `bit_array_op` checks the `Float` segments.
                for operand in op.operands() {
                    if !floats.contains(&operand) {
                        self.expect(operand, false, "bit array operand");
                    }
                }
                result(self, op.result_repr() == Repr::Float);
            }
            Expr::Int(_)
            | Expr::BigInt(_)
            | Expr::String(_)
            | Expr::Nullary { .. }
            | Expr::Constant(_)
            | Expr::FunctionRef { .. } => result(self, false),
        }
    }
}

fn is_fixnum(n: i64) -> bool {
    (MIN_FIXNUM..=MAX_FIXNUM).contains(&n)
}
