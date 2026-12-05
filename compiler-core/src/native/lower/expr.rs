//! Expressions, statements, calls and anonymous functions.

use super::builder::{FloatWord, FnCtx, Frame, hole};
use super::{
    Error, FloatSignature, Lowerer, Result, check_field_count, constructor_tag, float_unbox,
    string_literal, tuple_arity, uniform,
};
use crate::ast::{
    BinOp, SrcSpan, Statement, TypedArg, TypedAssert, TypedExpr, TypedPipelineAssignment,
    TypedStatement,
};
use crate::native::nir::{
    self, Expr, JoinId, Linkage, ObjectLayout, PanicKind, PrimOp, Repr, Stmt, Var,
};
use crate::type_::{
    ModuleValueConstructor, Type, TypedCallArg, ValueConstructor, ValueConstructorVariant,
};
use ecow::{EcoString, eco_format};
use std::sync::Arc;

/// Where the value of an expression in tail position goes.
#[derive(Clone, Copy, Debug)]
pub(super) enum Cont {
    /// Return it from the function.
    Return,
    /// Pass it to a join point.
    Jump(JoinId),
}

impl Lowerer<'_> {
    /// Finish the current block by passing `var` to `cont`.
    pub(super) fn ret(&mut self, var: Var, cont: Cont) -> Stmt {
        let tail = match cont {
            Cont::Return => {
                let returns_float = self.ctx().returns_float;
                Stmt::Return(self.coerce(var, returns_float))
            }
            Cont::Jump(id) => Stmt::Jump {
                id,
                args: vec![var],
            },
        };
        self.finish(tail)
    }

    /// The value of a non-tail expression that needs control flow: `lower`
    /// gets a join point to pass the value to.
    pub(super) fn join_value(
        &mut self,
        repr: Repr,
        lower: impl FnOnce(&mut Self, Cont) -> Result<Stmt>,
    ) -> Result<Var> {
        let id = self.ctx().new_join();
        let result = self.new_var(repr);
        let rest = self.branch(|this| lower(this, Cont::Jump(id)))?;
        self.ctx().frames.push(Frame::Splice(Stmt::Join {
            id,
            params: vec![result],
            body: Box::new(hole()),
            rest: Box::new(rest),
        }));
        Ok(result)
    }

    /// A function or block body in tail position.
    pub(super) fn body(&mut self, statements: &[TypedStatement], cont: Cont) -> Result<Stmt> {
        let (last, init) = statements.split_last().expect("non-empty body");
        for statement in init {
            let _ = self.statement(statement)?;
        }
        self.tail_statement(last, cont)
    }

    fn statement(&mut self, statement: &TypedStatement) -> Result<Var> {
        self.at(statement.location(), |this| this.statement_here(statement))
    }

    fn statement_here(&mut self, statement: &TypedStatement) -> Result<Var> {
        match statement {
            Statement::Expression(expression) => self.expr(expression),
            Statement::Assignment(assignment) => self.assignment(assignment),
            Statement::Use(use_) => self.expr(&use_.call),
            Statement::Assert(assert) => self.assert(assert),
        }
    }

    fn tail_statement(&mut self, statement: &TypedStatement, cont: Cont) -> Result<Stmt> {
        match statement {
            Statement::Expression(expression) => self.tail(expression, cont),
            Statement::Use(use_) => self.tail(&use_.call, cont),
            Statement::Assignment(_) | Statement::Assert(_) => {
                let var = self.statement(statement)?;
                Ok(self.ret(var, cont))
            }
        }
    }

    /// An expression in tail position: its value goes to `cont`.
    pub(super) fn tail(&mut self, expression: &TypedExpr, cont: Cont) -> Result<Stmt> {
        self.at(expression.location(), |this| {
            this.tail_here(expression, cont)
        })
    }

    fn tail_here(&mut self, expression: &TypedExpr, cont: Cont) -> Result<Stmt> {
        match expression {
            TypedExpr::Block { statements, .. } => {
                let scope = self.ctx().scope.clone();
                let result = self.body(statements, cont);
                self.ctx().scope = scope;
                result
            }
            TypedExpr::Pipeline {
                first_value,
                assignments,
                finally,
                ..
            } => {
                let scope = self.ctx().scope.clone();
                let result = self
                    .pipeline_assignments(first_value, assignments)
                    .and_then(|previous| match finally.as_ref() {
                        TypedExpr::Echo {
                            expression: None, ..
                        } => {
                            let var = self.pipeline_step(finally, previous)?;
                            Ok(self.ret(var, cont))
                        }
                        _ => self.tail(finally, cont),
                    });
                self.ctx().scope = scope;
                result
            }
            TypedExpr::Case {
                subjects,
                clauses,
                compiled_case,
                location,
                ..
            } => self.case(subjects, clauses, compiled_case, *location, cont),
            TypedExpr::BinOp {
                name: name @ (BinOp::And | BinOp::Or),
                left,
                right,
                ..
            } => {
                let left = self.expr(left)?;
                let statement = self.bool_branch(
                    left,
                    *name == BinOp::And,
                    |this, cont| this.tail(right, cont),
                    cont,
                )?;
                Ok(self.finish(statement))
            }
            _ => {
                let var = self.expr(expression)?;
                Ok(self.ret(var, cont))
            }
        }
    }

    /// `left && right` or `left || right`: `right` is only evaluated when
    /// needed. Returns an unfinished `If`.
    pub(super) fn bool_branch(
        &mut self,
        left: Var,
        is_and: bool,
        right: impl FnOnce(&mut Self, Cont) -> Result<Stmt>,
        cont: Cont,
    ) -> Result<Stmt> {
        let right = self.branch(|this| right(this, cont))?;
        let short = self.branch(|this| {
            let tag = if is_and { 0 } else { 1 };
            let var = this.let_(Expr::Nullary { tag }, Repr::Immediate);
            Ok(this.ret(var, cont))
        })?;
        let (then, otherwise) = if is_and {
            (right, short)
        } else {
            (short, right)
        };
        Ok(Stmt::If {
            condition: left,
            then: Box::new(then),
            otherwise: Box::new(otherwise),
        })
    }

    /// Binds the steps of a pipeline before the last one, returning the
    /// value of the last of them.
    fn pipeline_assignments(
        &mut self,
        first_value: &TypedPipelineAssignment,
        assignments: &[(TypedPipelineAssignment, crate::ast::PipelineAssignmentKind)],
    ) -> Result<Var> {
        let mut previous = self.expr(&first_value.value)?;
        self.ctx().bind(&first_value.name, previous);
        for (assignment, _) in assignments {
            previous = self.pipeline_step(&assignment.value, previous)?;
            self.ctx().bind(&assignment.name, previous);
        }
        Ok(previous)
    }

    /// A step of a pipeline, after the step whose value is `previous`: an
    /// `echo` without an expression echoes `previous`.
    fn pipeline_step(&mut self, step: &TypedExpr, previous: Var) -> Result<Var> {
        match step {
            TypedExpr::Echo {
                expression: None,
                location,
                type_,
                message,
            } => self.echo(previous, type_, message.as_deref(), *location),
            _ => self.expr(step),
        }
    }

    /// `echo value as message`: prints the location, the message and the
    /// inspected value to stderr like the Erlang target, and returns `value`.
    fn echo(
        &mut self,
        value: Var,
        type_: &Arc<Type>,
        message: Option<&TypedExpr>,
        location: SrcSpan,
    ) -> Result<Var> {
        let message = message.map(|message| self.expr(message)).transpose()?;
        let type_ = self.type_desc(type_);
        let text = self.let_(Expr::Inspect { value, type_ }, Repr::Boxed);
        // The location is grey, like on the Erlang and JavaScript targets.
        let location = eco_format!(
            "\x1b[90m{}:{}\x1b[39m",
            self.config.path,
            self.line(location)
        );
        let header = match message {
            None => self.let_(Expr::String(location), Repr::Boxed),
            Some(message) => {
                let location = self.let_(Expr::String(eco_format!("{location} ")), Repr::Boxed);
                self.prim(PrimOp::StringConcat, vec![location, message])
            }
        };
        let _ = self.prim(PrimOp::Echo, vec![header, text]);
        Ok(value)
    }

    /// An expression in non-tail position: returns the variable holding its
    /// value.
    pub(super) fn expr(&mut self, expression: &TypedExpr) -> Result<Var> {
        self.at(expression.location(), |this| this.expr_here(expression))
    }

    fn expr_here(&mut self, expression: &TypedExpr) -> Result<Var> {
        match expression {
            TypedExpr::Int {
                int_value: value, ..
            } => Ok(self.int_literal(value)),
            TypedExpr::Float { float_value, .. } => Ok(self.float_literal(float_value.value())),
            TypedExpr::String { value, .. } => {
                Ok(self.let_(Expr::String(string_literal(value)), Repr::Boxed))
            }

            TypedExpr::Block { statements, .. } => {
                let scope = self.ctx().scope.clone();
                let mut result = Ok(None);
                for statement in statements {
                    result = self.statement(statement).map(Some);
                    if result.is_err() {
                        break;
                    }
                }
                self.ctx().scope = scope;
                Ok(result?.expect("non-empty block"))
            }

            TypedExpr::Pipeline {
                first_value,
                assignments,
                finally,
                ..
            } => {
                let scope = self.ctx().scope.clone();
                let result = self
                    .pipeline_assignments(first_value, assignments)
                    .and_then(|previous| self.pipeline_step(finally, previous));
                self.ctx().scope = scope;
                result
            }

            TypedExpr::Var {
                constructor,
                name,
                location,
            } => self.var(name, constructor, *location),

            TypedExpr::Fn {
                location,
                arguments,
                body,
                ..
            } => self.anonymous_function(arguments, body, *location),

            TypedExpr::List { elements, tail, .. } => {
                let elements = elements
                    .iter()
                    .map(|element| self.expr(element))
                    .collect::<Result<Vec<_>>>()?;
                let mut list = match tail {
                    Some(tail) => self.expr(tail)?,
                    None => self.let_(Expr::Nullary { tag: 0 }, Repr::Immediate),
                };
                for element in elements.into_iter().rev() {
                    list = self.let_(
                        Expr::Construct {
                            tag: 1,
                            fields: vec![element, list],
                            raw: 0,
                        },
                        Repr::Boxed,
                    );
                }
                Ok(list)
            }

            TypedExpr::Call {
                location,
                type_,
                fun,
                arguments,
            } => self.call(fun, arguments, type_, *location),

            TypedExpr::BinOp {
                name: BinOp::And | BinOp::Or,
                ..
            }
            | TypedExpr::Case { .. } => {
                let repr = self.repr(&expression.type_());
                self.join_value(repr, |this, cont| this.tail(expression, cont))
            }

            TypedExpr::BinOp {
                name, left, right, ..
            } => self.bin_op(*name, left, right),

            TypedExpr::RecordAccess {
                index,
                record,
                type_,
                ..
            } => {
                let object = self.expr(record)?;
                let layout = self.record_layout(&record.type_(), *index);
                let repr = self.repr(type_);
                Ok(self.let_(
                    Expr::Field {
                        object,
                        index: *index as u32,
                        layout,
                    },
                    repr,
                ))
            }

            TypedExpr::ModuleSelect {
                location,
                type_,
                label,
                module_name,
                constructor,
                ..
            } => match constructor {
                ModuleValueConstructor::Record {
                    name,
                    variant_index,
                    arity,
                    ..
                } => {
                    let raw = self.constructor_raw(type_, *variant_index);
                    self.constructor_value(
                        module_name,
                        name,
                        *arity as usize,
                        *variant_index,
                        raw,
                        *location,
                    )
                }
                ModuleValueConstructor::Fn { module, name, .. } => {
                    let arity = type_.fn_arity().expect("function type") as u32;
                    let symbol = self.function_value(module, name);
                    Ok(self.let_(Expr::FunctionRef { symbol, arity }, Repr::Boxed))
                }
                ModuleValueConstructor::Constant { literal, .. } => {
                    self.module_constant_ref(module_name, label, literal)
                }
            },

            TypedExpr::Tuple { elements, .. } => {
                let fields = elements
                    .iter()
                    .map(|element| self.expr(element))
                    .collect::<Result<Vec<_>>>()?;
                self.construct(0, fields, 0, expression.location())
            }

            TypedExpr::TupleIndex {
                index,
                tuple,
                type_,
                ..
            } => {
                let object = self.expr(tuple)?;
                let count = tuple_arity(&tuple.type_());
                let repr = self.repr(type_);
                Ok(self.let_(
                    Expr::Field {
                        object,
                        index: *index as u32,
                        layout: ObjectLayout::fields(count),
                    },
                    repr,
                ))
            }

            TypedExpr::Todo {
                location,
                message,
                type_,
                ..
            } => self.panic(PanicKind::Todo, message.as_deref(), *location, type_),

            TypedExpr::Panic {
                location,
                message,
                type_,
            } => self.panic(PanicKind::Panic, message.as_deref(), *location, type_),

            TypedExpr::Echo {
                expression: Some(expression),
                location,
                type_,
                message,
            } => {
                let value = self.expr(expression)?;
                self.echo(value, type_, message.as_deref(), *location)
            }
            TypedExpr::Echo {
                expression: None, ..
            } => unreachable!("echo without an expression outside of a pipeline"),

            TypedExpr::BitArray { segments, .. } => self.bit_array(segments),

            TypedExpr::RecordUpdate {
                location,
                type_,
                record_assignment,
                constructor,
                arguments,
            } => {
                let scope = self.ctx().scope.clone();
                let result = match record_assignment {
                    Some(assignment) => self.assignment(assignment).map(|_| ()),
                    None => Ok(()),
                }
                .and_then(|()| self.call(constructor, arguments, type_, *location));
                self.ctx().scope = scope;
                result
            }

            TypedExpr::NegateBool { value, .. } => {
                let value = self.expr(value)?;
                Ok(self.prim(PrimOp::BoolNot, vec![value]))
            }

            TypedExpr::NegateInt { value, .. } => {
                if let TypedExpr::Int {
                    int_value: value, ..
                } = value.as_ref()
                {
                    return Ok(self.int_literal(&-value));
                }
                let value = self.expr(value)?;
                Ok(self.prim(PrimOp::IntNegate, vec![value]))
            }

            TypedExpr::Invalid { location, .. } => Err(Error::Unsupported {
                feature: "invalid expressions".into(),
                location: *location,
            }),
        }
    }

    pub(super) fn prim(&mut self, op: PrimOp, args: Vec<Var>) -> Var {
        let repr = match op {
            PrimOp::FloatAdd
            | PrimOp::FloatSub
            | PrimOp::FloatMul
            | PrimOp::FloatDiv
            | PrimOp::FloatNegate
            | PrimOp::FloatUnbox => Repr::Float,
            PrimOp::StringConcat | PrimOp::StringDropPrefix | PrimOp::FloatBox => Repr::Boxed,
            // The remainder of a division by a fixnum (or 0) is smaller than
            // it: a fixnum.
            PrimOp::IntRem
                if args
                    .get(1)
                    .is_some_and(|divisor| self.ctx().repr(*divisor) == Repr::Immediate) =>
            {
                Repr::Immediate
            }
            PrimOp::IntAdd
            | PrimOp::IntSub
            | PrimOp::IntMul
            | PrimOp::IntDiv
            | PrimOp::IntRem
            | PrimOp::IntNegate => Repr::Any,
            _ => Repr::Immediate,
        };
        self.let_(Expr::Prim { op, args }, repr)
    }

    /// A `FIELDS` object (a `RAW_FIELDS` one when `raw`, the constructor's
    /// raw field mask, is not 0), or the immediate of the tag without
    /// fields.
    pub(super) fn construct(
        &mut self,
        tag: u32,
        fields: Vec<Var>,
        raw: u64,
        location: SrcSpan,
    ) -> Result<Var> {
        if fields.is_empty() {
            return Ok(self.let_(Expr::Nullary { tag }, Repr::Immediate));
        }
        check_field_count(fields.len(), "a record or tuple", location)?;
        Ok(self.let_(Expr::Construct { tag, fields, raw }, Repr::Boxed))
    }

    fn bin_op(&mut self, name: BinOp, left: &TypedExpr, right: &TypedExpr) -> Result<Var> {
        let left_var = self.expr(left)?;
        let right_var = self.expr(right)?;
        let args = vec![left_var, right_var];
        let op = match name {
            BinOp::And | BinOp::Or => {
                unreachable!("short-circuit operators are lowered with joins")
            }
            BinOp::Eq => return Ok(self.equal(&left.type_(), args)),
            BinOp::NotEq => {
                let equal = self.equal(&left.type_(), args);
                return Ok(self.prim(PrimOp::BoolNot, vec![equal]));
            }
            BinOp::LtInt => PrimOp::IntLt,
            BinOp::LtEqInt => PrimOp::IntLtEq,
            BinOp::LtFloat => PrimOp::FloatLt,
            BinOp::LtEqFloat => PrimOp::FloatLtEq,
            BinOp::GtEqInt => PrimOp::IntGtEq,
            BinOp::GtInt => PrimOp::IntGt,
            BinOp::GtEqFloat => PrimOp::FloatGtEq,
            BinOp::GtFloat => PrimOp::FloatGt,
            BinOp::AddInt => PrimOp::IntAdd,
            BinOp::AddFloat => PrimOp::FloatAdd,
            BinOp::SubInt => PrimOp::IntSub,
            BinOp::SubFloat => PrimOp::FloatSub,
            BinOp::MultInt => PrimOp::IntMul,
            BinOp::MultFloat => PrimOp::FloatMul,
            BinOp::DivInt => PrimOp::IntDiv,
            BinOp::DivFloat => PrimOp::FloatDiv,
            BinOp::RemainderInt => PrimOp::IntRem,
            BinOp::Concatenate => PrimOp::StringConcat,
        };
        Ok(self.prim(op, args))
    }

    /// `==` on two values of type `type_`.
    pub(super) fn equal(&mut self, type_: &Arc<Type>, args: Vec<Var>) -> Var {
        let op = if type_.is_int() {
            PrimOp::IntEq
        } else if self.repr(type_) == Repr::Immediate {
            PrimOp::EqImmediate
        } else if type_.is_float() {
            PrimOp::EqFloat
        } else if type_.is_string() {
            PrimOp::EqString
        } else {
            PrimOp::Eq
        };
        self.prim(op, args)
    }

    fn panic(
        &mut self,
        kind: PanicKind,
        message: Option<&TypedExpr>,
        location: SrcSpan,
        type_: &Arc<Type>,
    ) -> Result<Var> {
        let message = message.map(|message| self.expr(message)).transpose()?;
        let panic = self.panic_stmt(kind, message, location);
        self.ctx().frames.push(Frame::Splice(panic));
        // The rest of the block is unreachable: this variable is never read.
        let repr = self.repr(type_);
        Ok(self.new_var(repr))
    }

    pub(super) fn panic_stmt(
        &mut self,
        kind: PanicKind,
        message: Option<Var>,
        location: SrcSpan,
    ) -> Stmt {
        Stmt::Panic {
            kind,
            message,
            function: self.current_function.clone(),
            line: self.line(location),
        }
    }

    /// `assert value as message`: the value of the statement is `Nil`.
    fn assert(&mut self, assert: &TypedAssert) -> Result<Var> {
        let condition = self.expr(&assert.value)?;
        let failure = self.branch(|this| {
            let message = assert
                .message
                .as_ref()
                .map(|message| this.expr(message))
                .transpose()?;
            let panic = this.panic_stmt(PanicKind::Assert, message, assert.location);
            Ok(this.finish(panic))
        })?;
        self.ctx().frames.push(Frame::Splice(Stmt::If {
            condition,
            then: Box::new(hole()),
            otherwise: Box::new(failure),
        }));
        Ok(self.let_(Expr::Nullary { tag: 0 }, Repr::Immediate))
    }

    fn var(
        &mut self,
        name: &EcoString,
        constructor: &ValueConstructor,
        location: SrcSpan,
    ) -> Result<Var> {
        match &constructor.variant {
            ValueConstructorVariant::LocalVariable { .. } => Ok(self.lookup(name)),
            ValueConstructorVariant::ModuleConstant {
                module,
                name,
                literal,
                ..
            } => self.module_constant_ref(module, name, literal),
            ValueConstructorVariant::LocalConstant { literal } => self.constant_expr(literal),
            ValueConstructorVariant::ModuleFn {
                name,
                module,
                arity,
                ..
            } => {
                let symbol = self.function_value(module, name);
                let arity = *arity as u32;
                Ok(self.let_(Expr::FunctionRef { symbol, arity }, Repr::Boxed))
            }
            ValueConstructorVariant::Record {
                name,
                arity,
                module,
                variant_index,
                ..
            } => {
                let raw = self.constructor_raw(&constructor.type_, *variant_index);
                self.constructor_value(module, name, *arity as usize, *variant_index, raw, location)
            }
        }
    }

    /// A record constructor as a value: the immediate of a constructor
    /// without fields, or this module's wrapper function. `raw` is the
    /// constructor's raw field mask.
    pub(super) fn constructor_value(
        &mut self,
        module: &EcoString,
        name: &EcoString,
        arity: usize,
        variant_index: u16,
        raw: u64,
        location: SrcSpan,
    ) -> Result<Var> {
        let tag = constructor_tag(module, name, variant_index);
        if arity == 0 {
            return Ok(self.let_(Expr::Nullary { tag }, Repr::Immediate));
        }
        let symbol = self.constructor_wrapper(module, name, arity, tag, raw, location)?;
        Ok(self.let_(
            Expr::FunctionRef {
                symbol,
                arity: arity as u32,
            },
            Repr::Boxed,
        ))
    }

    fn call(
        &mut self,
        fun: &TypedExpr,
        arguments: &[TypedCallArg],
        type_: &Arc<Type>,
        location: SrcSpan,
    ) -> Result<Var> {
        let repr = self.repr(type_);
        match fun {
            TypedExpr::Var {
                constructor:
                    ValueConstructor {
                        variant:
                            ValueConstructorVariant::Record {
                                name,
                                module,
                                variant_index,
                                ..
                            },
                        ..
                    },
                ..
            } => {
                let args = self.arguments(arguments)?;
                let raw = self.constructor_raw(type_, *variant_index);
                self.construct(
                    constructor_tag(module, name, *variant_index),
                    args,
                    raw,
                    location,
                )
            }
            TypedExpr::ModuleSelect {
                module_name,
                constructor:
                    ModuleValueConstructor::Record {
                        name,
                        variant_index,
                        ..
                    },
                ..
            } => {
                let args = self.arguments(arguments)?;
                let raw = self.constructor_raw(type_, *variant_index);
                self.construct(
                    constructor_tag(module_name, name, *variant_index),
                    args,
                    raw,
                    location,
                )
            }
            TypedExpr::Var {
                constructor:
                    ValueConstructor {
                        variant: ValueConstructorVariant::ModuleFn { name, module, .. },
                        ..
                    },
                ..
            }
            | TypedExpr::ModuleSelect {
                constructor: ModuleValueConstructor::Fn { name, module, .. },
                ..
            } => {
                if let [argument] = arguments
                    && is_string_inspect(module, name)
                {
                    let value = self.expr(&argument.value)?;
                    let type_ = self.type_desc(&argument.value.type_());
                    return Ok(self.let_(Expr::Inspect { value, type_ }, Repr::Boxed));
                }
                let args = self.arguments(arguments)?;
                // Arguments and result are unboxed `Float`s where the
                // declared type says `Float`, words elsewhere.
                let signature = self
                    .float_signature(module, name)
                    .or_else(|| FloatSignature::of(&fun.type_()))
                    .unwrap_or_default();
                let args = args
                    .into_iter()
                    .enumerate()
                    .map(|(index, arg)| {
                        let float = signature.params.get(index).copied().unwrap_or(false);
                        self.coerce(arg, float)
                    })
                    .collect();
                let symbol = self.symbol(module, name);
                let result_repr = match (signature.result, repr) {
                    (true, _) => Repr::Float,
                    (false, Repr::Float) => Repr::Boxed,
                    (false, repr) => repr,
                };
                let result = self.let_(Expr::Call { symbol, args }, result_repr);
                Ok(self.coerce(result, repr == Repr::Float))
            }
            _ => {
                let closure = self.expr(fun)?;
                let args = self.arguments(arguments)?;
                Ok(self.let_(Expr::CallClosure { closure, args }, repr))
            }
        }
    }

    /// The arguments of a call, already in parameter order in the typed AST.
    fn arguments(&mut self, arguments: &[TypedCallArg]) -> Result<Vec<Var>> {
        arguments
            .iter()
            .map(|argument| self.expr(&argument.value))
            .collect()
    }

    /// Closure conversion: the body becomes the private function
    /// `"<module>.<function>$<n>"` taking the closure first; variables of the
    /// enclosing functions it uses are captured when first looked up (see
    /// `lookup_at`) and read from the closure on entry.
    fn anonymous_function(
        &mut self,
        arguments: &[TypedArg],
        body: &[TypedStatement],
        location: SrcSpan,
    ) -> Result<Var> {
        self.closure_counter += 1;
        let symbol = eco_format!(
            "{}.{}${}",
            self.name,
            self.current_function,
            self.closure_counter
        );

        let mut ctx = FnCtx::new();
        ctx.location = self.location(location);
        let closure = ctx.new_var(None, Repr::Boxed);
        ctx.closure = Some(closure);
        ctx.params.push(closure);
        // Closures take words: `Float` arguments are unboxed on entry.
        for argument in arguments {
            let repr = self.repr(&argument.type_);
            let mut var = ctx.new_var(None, uniform(repr));
            ctx.params.push(var);
            if repr == Repr::Float {
                let unboxed = ctx.new_var(None, Repr::Float);
                ctx.frames.push(Frame::Let {
                    var: unboxed,
                    expr: float_unbox(var),
                });
                let _ = ctx.float_words.insert(unboxed, FloatWord::Var(var));
                var = unboxed;
            }
            if let Some(name) = argument.get_variable_name() {
                ctx.bind(name, var);
            }
        }
        self.fns.push(ctx);
        let body = self.body(body, Cont::Return);
        let ctx = self.fns.pop().expect("anonymous function context");
        let mut body = body?;

        let count = ctx.captures.len();
        check_field_count(count, "an anonymous function capturing values", location)?;
        for (index, capture) in ctx.captures.iter().enumerate().rev() {
            body = Stmt::Let {
                var: capture.inner,
                expr: Expr::Field {
                    object: closure,
                    index: index as u32,
                    layout: ObjectLayout::Closure(count as u32),
                },
                body: Box::new(body),
            };
        }
        let line = self.line(location);
        self.functions.push(nir::Function {
            symbol: symbol.clone(),
            linkage: Linkage::Private,
            params: ctx.params,
            vars: ctx.vars,
            body,
            line,
            borrowed: vec![],
            borrowed_return: None,
            lent: vec![],
        });

        let captures = ctx.captures.iter().map(|capture| capture.outer).collect();
        Ok(self.let_(
            Expr::MakeClosure {
                code: symbol,
                captures,
            },
            Repr::Boxed,
        ))
    }
}

/// Whether a function is the standard library's `string.inspect`, whose calls
/// are lowered to [`Expr::Inspect`] with the type of the argument (its
/// external could only inspect the untyped word).
fn is_string_inspect(module: &str, name: &str) -> bool {
    module == "gleam/string" && name == "inspect"
}
