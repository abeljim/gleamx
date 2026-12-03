// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 The Gleam contributors

//! Lowering of effectful code before code generation.
//!
//! Code that may perform effects is compiled in direct style, with a check
//! after every call that may yield to a handler. A yield is a reserved runtime
//! value carrying the operation and a continuation; when a call returns one,
//! the caller extends the continuation with the rest of its own computation
//! and returns the yield to its own caller. See "Implementation" in
//! `EFFECTS.md` for the full picture.
//!
//! This pass rewrites the typed AST so that the back ends only have to
//! implement three nodes:
//!
//! - `EffectBind { value, continuation }`: evaluate `value`; if it yielded,
//!   extend the yield with `continuation`, otherwise call `continuation` with
//!   the value.
//! - `Perform`: build a yield. Only found in the functions generated for
//!   effect operations.
//! - `Handle`: after lowering its body is a single zero argument `Fn`
//!   expression, each operation clause's body is an `Fn` taking the
//!   operation's arguments followed by `resume`, and the return clause's body
//!   is an `Fn` of one argument.
//!
//! Functions that are total are left as they are, apart from any effectful
//! anonymous functions or handlers they contain.

use std::{borrow::Cow, collections::VecDeque, sync::Arc};

use ecow::{EcoString, eco_format};
use src_span::SrcSpan;
use vec1::Vec1;

use crate::{
    ast::{
        Arg, ArgNames, Assignment, AssignmentKind, BinOp, CallArg, Clause, ClauseGuard,
        FunctionLiteralKind, OperationKind, Pattern, PipelineAssignmentKind, Statement, TypeAst,
        TypedArg, TypedExpr, TypedModule, TypedOperationClause, TypedReturnClause, TypedStatement,
        visit::{self, Visit},
    },
    exhaustiveness::CompiledCase,
    type_::{
        Type, ValueConstructor, effects, error::VariableOrigin, expression::Purity, fn_with_effects,
    },
};

/// The name `resume` is bound to in operation clauses.
pub const RESUME_VARIABLE: &str = "resume";

/// Variables introduced by lowering start with this prefix, which no
/// variable that can be referenced in Gleam code has. Each one is unique
/// within its function.
const VARIABLE_PREFIX: &str = "_effect";

pub fn is_lowering_variable(name: &str) -> bool {
    name.starts_with(VARIABLE_PREFIX)
}

/// The module with its effectful code lowered, ready for code generation.
pub fn lowered(module: &TypedModule) -> Cow<'_, TypedModule> {
    if needs_lowering(module) {
        let mut module = module.clone();
        lower_module(&mut module);
        Cow::Owned(module)
    } else {
        Cow::Borrowed(module)
    }
}

/// Whether a module has any code that lowering would change: an effectful
/// function, anonymous function, or a handler.
fn needs_lowering(module: &TypedModule) -> bool {
    struct Finder {
        found: bool,
    }

    impl<'ast> Visit<'ast> for Finder {
        fn visit_typed_expr_fn(
            &mut self,
            location: &'ast SrcSpan,
            type_: &'ast Arc<Type>,
            kind: &'ast FunctionLiteralKind,
            arguments: &'ast [TypedArg],
            body: &'ast Vec1<TypedStatement>,
            return_annotation: &'ast Option<TypeAst>,
        ) {
            if type_
                .fn_effects()
                .is_some_and(|effects| may_yield(&effects))
            {
                self.found = true;
            }
            visit::visit_typed_expr_fn(
                self,
                location,
                type_,
                kind,
                arguments,
                body,
                return_annotation,
            );
        }

        fn visit_typed_expr_handle(
            &mut self,
            _location: &'ast SrcSpan,
            _type_: &'ast Arc<Type>,
            _body: &'ast Vec1<TypedStatement>,
            _clauses: &'ast [TypedOperationClause],
            _return_clause: &'ast Option<Box<TypedReturnClause>>,
        ) {
            self.found = true;
        }
    }

    if module
        .definitions
        .functions
        .iter()
        .any(|function| !function.body.is_empty() && may_yield(&function.effects))
    {
        return true;
    }
    let mut finder = Finder { found: false };
    for function in &module.definitions.functions {
        finder.visit_typed_function(function);
        if finder.found {
            return true;
        }
    }
    false
}

/// Lower every function in a module that may perform effects.
pub fn lower_module(module: &mut TypedModule) {
    for function in &mut module.definitions.functions {
        if function.body.is_empty() {
            continue;
        }
        let mut lowerer = Lowerer {
            next_variable: 0,
            effects: function.effects.clone(),
        };
        let body = std::mem::take(&mut function.body);
        function.body = if may_yield(&function.effects) {
            lowerer.statements(body)
        } else {
            body.into_iter()
                .map(|statement| lowerer.nested_statement(statement))
                .collect()
        };
    }
}

/// Whether code with these effects may yield to a handler.
pub fn may_yield(effects: &Arc<Type>) -> bool {
    !effects::is_total(effects)
}

fn call_may_yield(fun: &TypedExpr) -> bool {
    fun.type_()
        .fn_effects()
        .is_some_and(|effects| may_yield(&effects))
}

/// Whether evaluating an expression may produce a yield. Anonymous functions
/// are not evaluated when they are created, so their bodies don't count.
fn yields(expression: &TypedExpr) -> bool {
    match expression {
        TypedExpr::Call { fun, arguments, .. } => {
            call_may_yield(fun)
                || yields(fun)
                || arguments.iter().any(|argument| yields(&argument.value))
        }
        TypedExpr::Handle { outer_effects, .. } => may_yield(outer_effects),
        TypedExpr::Perform { .. } | TypedExpr::EffectBind { .. } => true,
        TypedExpr::Fn { .. } => false,
        TypedExpr::Block { statements, .. } => statements.iter().any(statement_yields),
        TypedExpr::Case {
            subjects, clauses, ..
        } => subjects.iter().any(yields) || clauses.iter().any(|clause| yields(&clause.then)),
        TypedExpr::Pipeline {
            first_value,
            assignments,
            finally,
            ..
        } => {
            yields(&first_value.value)
                || assignments
                    .iter()
                    .any(|(assignment, _)| yields(&assignment.value))
                || yields(finally)
        }
        _ => children(expression).into_iter().any(yields),
    }
}

fn statement_yields(statement: &TypedStatement) -> bool {
    match statement {
        Statement::Expression(expression) => yields(expression),
        Statement::Assignment(assignment) => yields(&assignment.value),
        Statement::Use(use_) => yields(&use_.call),
        Statement::Assert(assert) => {
            yields(&assert.value) || assert.message.as_ref().is_some_and(yields)
        }
    }
}

/// The direct subexpressions of an expression, in evaluation order. Blocks,
/// pipelines, case expressions, anonymous functions and handlers have their
/// own rules and are not covered here.
fn children(expression: &TypedExpr) -> Vec<&TypedExpr> {
    match expression {
        TypedExpr::Int { .. }
        | TypedExpr::Float { .. }
        | TypedExpr::String { .. }
        | TypedExpr::Var { .. }
        | TypedExpr::ModuleSelect { .. }
        | TypedExpr::Invalid { .. }
        | TypedExpr::Fn { .. }
        | TypedExpr::Block { .. }
        | TypedExpr::Pipeline { .. }
        | TypedExpr::Case { .. }
        | TypedExpr::Handle { .. }
        | TypedExpr::EffectBind { .. } => vec![],

        TypedExpr::Call { fun, arguments, .. } => std::iter::once(fun.as_ref())
            .chain(arguments.iter().map(|argument| &argument.value))
            .collect(),
        TypedExpr::Perform { arguments, .. } => arguments.iter().collect(),
        TypedExpr::List { elements, tail, .. } => elements.iter().chain(tail.as_deref()).collect(),
        TypedExpr::Tuple { elements, .. } => elements.iter().collect(),
        TypedExpr::BinOp { left, right, .. } => vec![left, right],
        TypedExpr::RecordAccess { record, .. } | TypedExpr::PositionalAccess { record, .. } => {
            vec![record]
        }
        TypedExpr::TupleIndex { tuple, .. } => vec![tuple],
        TypedExpr::Todo { message, .. } | TypedExpr::Panic { message, .. } => {
            message.iter().map(|message| message.as_ref()).collect()
        }
        TypedExpr::Echo {
            expression,
            message,
            ..
        } => expression
            .iter()
            .chain(message.iter())
            .map(|e| e.as_ref())
            .collect(),
        TypedExpr::BitArray { segments, .. } => segments
            .iter()
            .map(|segment| segment.value.as_ref())
            .collect(),
        TypedExpr::RecordUpdate {
            updated_record,
            arguments,
            ..
        } => std::iter::once(updated_record.as_ref())
            .chain(
                arguments
                    .iter()
                    .filter(|argument| argument.implicit.is_none())
                    .map(|argument| &argument.value),
            )
            .collect(),
        TypedExpr::NegateBool { value, .. } | TypedExpr::NegateInt { value, .. } => vec![value],
    }
}

fn children_mut(expression: &mut TypedExpr) -> Vec<&mut TypedExpr> {
    match expression {
        TypedExpr::Int { .. }
        | TypedExpr::Float { .. }
        | TypedExpr::String { .. }
        | TypedExpr::Var { .. }
        | TypedExpr::ModuleSelect { .. }
        | TypedExpr::Invalid { .. }
        | TypedExpr::Fn { .. }
        | TypedExpr::Block { .. }
        | TypedExpr::Pipeline { .. }
        | TypedExpr::Case { .. }
        | TypedExpr::Handle { .. }
        | TypedExpr::EffectBind { .. } => vec![],

        TypedExpr::Call { fun, arguments, .. } => std::iter::once(fun.as_mut())
            .chain(arguments.iter_mut().map(|argument| &mut argument.value))
            .collect(),
        TypedExpr::Perform { arguments, .. } => arguments.iter_mut().collect(),
        TypedExpr::List { elements, tail, .. } => {
            elements.iter_mut().chain(tail.as_deref_mut()).collect()
        }
        TypedExpr::Tuple { elements, .. } => elements.iter_mut().collect(),
        TypedExpr::BinOp { left, right, .. } => vec![left, right],
        TypedExpr::RecordAccess { record, .. } | TypedExpr::PositionalAccess { record, .. } => {
            vec![record]
        }
        TypedExpr::TupleIndex { tuple, .. } => vec![tuple],
        TypedExpr::Todo { message, .. } | TypedExpr::Panic { message, .. } => {
            message.iter_mut().map(|message| message.as_mut()).collect()
        }
        TypedExpr::Echo {
            expression,
            message,
            ..
        } => expression
            .iter_mut()
            .chain(message.iter_mut())
            .map(|e| e.as_mut())
            .collect(),
        TypedExpr::BitArray { segments, .. } => segments
            .iter_mut()
            .map(|segment| segment.value.as_mut())
            .collect(),
        TypedExpr::RecordUpdate {
            updated_record,
            arguments,
            ..
        } => std::iter::once(updated_record.as_mut())
            .chain(
                arguments
                    .iter_mut()
                    .filter(|argument| argument.implicit.is_none())
                    .map(|argument| &mut argument.value),
            )
            .collect(),
        TypedExpr::NegateBool { value, .. } | TypedExpr::NegateInt { value, .. } => vec![value],
    }
}

/// Expressions whose evaluation has no effects and whose position relative to
/// other expressions therefore doesn't matter.
fn is_trivial(expression: &TypedExpr) -> bool {
    matches!(
        expression,
        TypedExpr::Int { .. }
            | TypedExpr::Float { .. }
            | TypedExpr::String { .. }
            | TypedExpr::Var { .. }
            | TypedExpr::ModuleSelect { .. }
            | TypedExpr::Fn { .. }
    )
}

fn take(expression: &mut TypedExpr) -> TypedExpr {
    let placeholder = TypedExpr::Invalid {
        location: expression.location(),
        type_: expression.type_(),
        extra_information: None,
    };
    std::mem::replace(expression, placeholder)
}

/// A value computed before the expression that uses it.
struct Binding {
    name: EcoString,
    location: SrcSpan,
    value: TypedExpr,
    yields: bool,
}

struct Lowerer {
    next_variable: usize,
    /// The effects of the function being lowered. Only used to give the
    /// generated continuations a sensible type.
    effects: Arc<Type>,
}

impl Lowerer {
    fn fresh_variable(&mut self, location: SrcSpan, type_: Arc<Type>) -> (EcoString, TypedExpr) {
        let name = eco_format!("{VARIABLE_PREFIX}{}", self.next_variable);
        self.next_variable += 1;
        let variable = local_variable(name.clone(), location, type_);
        (name, variable)
    }

    /// Lower a sequence of statements that may yield, returning statements
    /// whose value is either the value of the sequence or a yield.
    fn statements(&mut self, statements: Vec<TypedStatement>) -> Vec<TypedStatement> {
        let mut queue: VecDeque<TypedStatement> = statements.into();
        let mut output = Vec::with_capacity(queue.len());

        while let Some(statement) = queue.pop_front() {
            let is_last = queue.is_empty();
            match statement {
                Statement::Use(use_) => queue.push_front(Statement::Expression(*use_.call)),

                Statement::Expression(expression) if is_last => {
                    output.push(Statement::Expression(self.expression(expression)));
                }

                Statement::Expression(expression) if yields(&expression) => {
                    let value = self.expression(expression);
                    let rest = self.statements(queue.drain(..).collect());
                    let location = value.location();
                    let argument = discard_argument(location, value.type_());
                    output.push(Statement::Expression(self.bind(value, argument, rest)));
                }

                Statement::Expression(expression) => {
                    output.push(Statement::Expression(self.nested(expression)));
                }

                Statement::Assignment(mut assignment) if yields(&assignment.value) => {
                    let value = take(&mut assignment.value);
                    let location = value.location();
                    let type_ = value.type_();
                    let (name, variable) = self.fresh_variable(location, type_.clone());
                    assignment.value = variable;
                    let value = self.expression(value);
                    let mut rest = vec![Statement::Assignment(assignment)];
                    rest.extend(self.statements(queue.drain(..).collect()));
                    let argument = named_argument(name, location, type_);
                    output.push(Statement::Expression(self.bind(value, argument, rest)));
                }

                Statement::Assignment(mut assignment) => {
                    assignment.value = self.nested(take(&mut assignment.value));
                    output.push(Statement::Assignment(assignment));
                }

                Statement::Assert(mut assert) if yields(&assert.value) => {
                    let value = take(&mut assert.value);
                    let location = value.location();
                    let type_ = value.type_();
                    let (name, variable) = self.fresh_variable(location, type_.clone());
                    assert.value = variable;
                    let value = self.expression(value);
                    let mut rest = vec![Statement::Assert(assert)];
                    rest.extend(self.statements(queue.drain(..).collect()));
                    let argument = named_argument(name, location, type_);
                    output.push(Statement::Expression(self.bind(value, argument, rest)));
                }

                Statement::Assert(mut assert) => {
                    assert.value = self.nested(take(&mut assert.value));
                    output.push(Statement::Assert(assert));
                }
            }
        }

        output
    }

    /// Lower an expression in tail position: the result evaluates to either
    /// the expression's value or a yield.
    fn expression(&mut self, expression: TypedExpr) -> TypedExpr {
        if !yields(&expression) {
            return self.nested(expression);
        }

        match expression {
            TypedExpr::Block {
                location,
                statements,
            } => block(location, self.statements(statements.into_vec())),

            TypedExpr::Pipeline {
                location,
                first_value,
                assignments,
                finally,
                finally_kind,
            } => {
                let mut previous = first_value.name.clone();
                let mut statements = vec![let_statement(
                    first_value.name,
                    first_value.location,
                    *first_value.value,
                )];
                for (assignment, kind) in assignments {
                    let value = fill_pipeline_echo(*assignment.value, kind, &previous);
                    previous = assignment.name.clone();
                    statements.push(let_statement(assignment.name, assignment.location, value));
                }
                statements.push(Statement::Expression(fill_pipeline_echo(
                    *finally,
                    finally_kind,
                    &previous,
                )));
                block(location, self.statements(statements))
            }

            TypedExpr::Case {
                location,
                type_,
                mut subjects,
                clauses,
                compiled_case,
            } => {
                let mut bindings = vec![];
                let mut subject_references: Vec<&mut TypedExpr> = subjects.iter_mut().collect();
                self.atomize(&mut subject_references, &mut bindings);
                let clauses = clauses
                    .into_iter()
                    .map(|mut clause| {
                        clause.then = self.expression(clause.then);
                        clause
                    })
                    .collect();
                let case = TypedExpr::Case {
                    location,
                    type_,
                    subjects,
                    clauses,
                    compiled_case,
                };
                self.wrap(bindings, case)
            }

            TypedExpr::BinOp {
                location,
                type_,
                operator: operator @ (BinOp::And | BinOp::Or),
                left,
                right,
                ..
            } if yields(&right) => self.short_circuit(location, type_, operator, *left, *right),

            TypedExpr::Handle {
                location,
                type_,
                effect,
                body,
                clauses,
                return_clause,
                outer_effects,
            } => self.handle(
                location,
                type_,
                effect,
                body,
                clauses,
                return_clause,
                outer_effects,
            ),

            TypedExpr::EffectBind { .. } => expression,

            mut expression => {
                let mut bindings = vec![];
                let mut children = children_mut(&mut expression);
                self.atomize(&mut children, &mut bindings);
                self.wrap(bindings, expression)
            }
        }
    }

    /// Move the subexpressions that must be evaluated before the last one
    /// that may yield out into bindings, so the yield can be caught before
    /// the enclosing expression continues.
    fn atomize(&mut self, children: &mut [&mut TypedExpr], bindings: &mut Vec<Binding>) {
        let last_yielding = children.iter().rposition(|child| yields(child));
        for (index, child) in children.iter_mut().enumerate() {
            let value = take(child);
            match last_yielding {
                Some(last) if index <= last && !is_trivial(&value) => {
                    let location = value.location();
                    let (name, variable) = self.fresh_variable(location, value.type_());
                    let child_yields = yields(&value);
                    let value = if child_yields {
                        self.expression(value)
                    } else {
                        self.nested(value)
                    };
                    bindings.push(Binding {
                        name,
                        location,
                        value,
                        yields: child_yields,
                    });
                    **child = variable;
                }
                _ => **child = self.nested(value),
            }
        }
    }

    fn wrap(&mut self, bindings: Vec<Binding>, expression: TypedExpr) -> TypedExpr {
        let mut result = expression;
        for binding in bindings.into_iter().rev() {
            let Binding {
                name,
                location,
                value,
                yields,
            } = binding;
            if yields {
                let argument = named_argument(name, location, value.type_());
                result = self.bind(value, argument, vec![Statement::Expression(result)]);
            } else {
                let mut statements = vec![let_statement(name, location, value)];
                match result {
                    TypedExpr::Block {
                        statements: rest, ..
                    } => statements.extend(rest),
                    result => statements.push(Statement::Expression(result)),
                }
                result = block(location, statements);
            }
        }
        result
    }

    /// `value` then `rest` with `argument` bound to the value.
    fn bind(
        &mut self,
        value: TypedExpr,
        argument: TypedArg,
        rest: Vec<TypedStatement>,
    ) -> TypedExpr {
        let location = value.location();
        let continuation = self.function(location, vec![argument], rest);
        let type_ = continuation
            .type_()
            .return_type()
            .expect("continuation is a function");
        TypedExpr::EffectBind {
            location,
            type_,
            value: Box::new(value),
            continuation: Box::new(continuation),
        }
    }

    fn function(
        &mut self,
        location: SrcSpan,
        arguments: Vec<TypedArg>,
        body: Vec<TypedStatement>,
    ) -> TypedExpr {
        let body = Vec1::try_from_vec(body).expect("function bodies are not empty");
        let type_ = fn_with_effects(
            arguments
                .iter()
                .map(|argument| argument.type_.clone())
                .collect(),
            body.last().type_(),
            self.effects.clone(),
        );
        TypedExpr::Fn {
            location,
            type_,
            kind: FunctionLiteralKind::Anonymous { head: location },
            arguments,
            body,
            return_annotation: None,
            purity: Purity::Impure,
        }
    }

    /// `left && right` and `left || right` where `right` may yield. The right
    /// operand must only be evaluated when needed, so this becomes:
    ///
    /// ```gleam
    /// let left = left
    /// case left {
    ///   _ if left -> right  // `&&`. For `||` this is `left`
    ///   _ -> left           // `&&`. For `||` this is `right`
    /// }
    /// ```
    fn short_circuit(
        &mut self,
        location: SrcSpan,
        type_: Arc<Type>,
        operator: BinOp,
        left: TypedExpr,
        right: TypedExpr,
    ) -> TypedExpr {
        let mut bindings = vec![];
        let mut left = left;
        let left_yields = yields(&left);
        let left_value = if left_yields {
            self.expression(take(&mut left))
        } else {
            self.nested(take(&mut left))
        };
        let (name, variable) = self.fresh_variable(location, type_.clone());
        bindings.push(Binding {
            name: name.clone(),
            location,
            value: left_value,
            yields: left_yields,
        });

        let right = self.expression(right);
        let (when_true, when_false) = match operator {
            BinOp::And => (right, variable.clone()),
            _ => (variable.clone(), right),
        };
        let guard = ClauseGuard::Var {
            location,
            type_: type_.clone(),
            name,
            definition_location: location,
            origin: VariableOrigin::generated(),
        };
        let discard = || {
            vec![Pattern::Discard {
                name: "_".into(),
                location,
                type_: type_.clone(),
            }]
        };
        let case = TypedExpr::Case {
            location,
            type_: type_.clone(),
            subjects: vec![variable],
            clauses: vec![
                Clause {
                    location,
                    pattern: discard(),
                    alternative_patterns: vec![],
                    guard: Some(guard),
                    then: when_true,
                },
                Clause {
                    location,
                    pattern: discard(),
                    alternative_patterns: vec![],
                    guard: None,
                    then: when_false,
                },
            ],
            compiled_case: CompiledCase::guarded_fallback(type_),
        };
        self.wrap(bindings, case)
    }

    /// Lower a handler into the shape described in the module documentation.
    #[allow(clippy::too_many_arguments)]
    fn handle(
        &mut self,
        location: SrcSpan,
        type_: Arc<Type>,
        effect: crate::type_::EffectLabel,
        body: Vec1<TypedStatement>,
        clauses: Vec<TypedOperationClause>,
        return_clause: Option<Box<TypedReturnClause>>,
        outer_effects: Arc<Type>,
    ) -> TypedExpr {
        let outer = std::mem::replace(
            &mut self.effects,
            effects::row(vec![effect.clone()], Some(outer_effects.clone())),
        );
        let body = self.statements(body.into_vec());
        let body = self.function(location, vec![], body);
        self.effects = outer;

        let clauses = clauses
            .into_iter()
            .map(|mut clause| {
                let clause_location = clause.location;
                let resume = local_variable(
                    RESUME_VARIABLE.into(),
                    clause_location,
                    clause.resume_type.clone(),
                );
                let value = take(&mut clause.body);
                let body = match clause.kind {
                    OperationKind::Ctl => vec![Statement::Expression(self.expression(value))],
                    // A tail-resumptive clause resumes with its value.
                    OperationKind::Fn => {
                        let result_type = value.type_();
                        let (name, variable) = self.fresh_variable(clause_location, result_type);
                        let call =
                            Statement::Expression(call(clause_location, resume, vec![variable]));
                        if yields(&value) {
                            let value = self.expression(value);
                            let argument = named_argument(name, clause_location, value.type_());
                            vec![Statement::Expression(self.bind(
                                value,
                                argument,
                                vec![call],
                            ))]
                        } else {
                            vec![
                                let_statement(name, clause_location, self.nested(value)),
                                call,
                            ]
                        }
                    }
                };
                let mut arguments = std::mem::take(&mut clause.arguments);
                arguments.push(named_argument(
                    RESUME_VARIABLE.into(),
                    clause_location,
                    clause.resume_type.clone(),
                ));
                clause.body = self.function(clause_location, arguments, body);
                clause
            })
            .collect();

        let return_clause = return_clause.map(|mut clause| {
            let value = take(&mut clause.body);
            let body = vec![Statement::Expression(self.expression(value))];
            let argument = clause.argument.clone();
            clause.body = self.function(clause.location, vec![argument], body);
            clause
        });

        TypedExpr::Handle {
            location,
            type_,
            effect,
            body: vec1::vec1![Statement::Expression(body)],
            clauses,
            return_clause,
            outer_effects,
        }
    }

    /// Lower the effectful functions and handlers inside an expression that
    /// does not itself yield, leaving its structure unchanged.
    fn nested(&mut self, expression: TypedExpr) -> TypedExpr {
        match expression {
            TypedExpr::Fn {
                location,
                type_,
                kind,
                arguments,
                body,
                return_annotation,
                purity,
            } => {
                let function_effects = type_.fn_effects();
                let body = match function_effects {
                    Some(function_effects) if may_yield(&function_effects) => {
                        let outer = std::mem::replace(&mut self.effects, function_effects);
                        let body = self.statements(body.into_vec());
                        self.effects = outer;
                        Vec1::try_from_vec(body).expect("function bodies are not empty")
                    }
                    _ => body.mapped(|statement| self.nested_statement(statement)),
                };
                TypedExpr::Fn {
                    location,
                    type_,
                    kind,
                    arguments,
                    body,
                    return_annotation,
                    purity,
                }
            }

            TypedExpr::Handle {
                location,
                type_,
                effect,
                body,
                clauses,
                return_clause,
                outer_effects,
            } => self.handle(
                location,
                type_,
                effect,
                body,
                clauses,
                return_clause,
                outer_effects,
            ),

            TypedExpr::Block {
                location,
                statements,
            } => TypedExpr::Block {
                location,
                statements: statements.mapped(|statement| self.nested_statement(statement)),
            },

            TypedExpr::Pipeline {
                location,
                mut first_value,
                assignments,
                finally,
                finally_kind,
            } => {
                first_value.value = Box::new(self.nested(*first_value.value));
                let assignments = assignments
                    .into_iter()
                    .map(|(mut assignment, kind)| {
                        assignment.value = Box::new(self.nested(*assignment.value));
                        (assignment, kind)
                    })
                    .collect();
                TypedExpr::Pipeline {
                    location,
                    first_value,
                    assignments,
                    finally: Box::new(self.nested(*finally)),
                    finally_kind,
                }
            }

            TypedExpr::Case {
                location,
                type_,
                subjects,
                clauses,
                compiled_case,
            } => TypedExpr::Case {
                location,
                type_,
                subjects: subjects
                    .into_iter()
                    .map(|subject| self.nested(subject))
                    .collect(),
                clauses: clauses
                    .into_iter()
                    .map(|mut clause| {
                        clause.then = self.nested(clause.then);
                        clause
                    })
                    .collect(),
                compiled_case,
            },

            mut expression => {
                for child in children_mut(&mut expression) {
                    let value = take(child);
                    *child = self.nested(value);
                }
                expression
            }
        }
    }

    fn nested_statement(&mut self, statement: TypedStatement) -> TypedStatement {
        match statement {
            Statement::Expression(expression) => Statement::Expression(self.nested(expression)),
            Statement::Assignment(mut assignment) => {
                assignment.value = self.nested(take(&mut assignment.value));
                Statement::Assignment(assignment)
            }
            Statement::Use(mut use_) => {
                use_.call = Box::new(self.nested(*use_.call));
                Statement::Use(use_)
            }
            Statement::Assert(mut assert) => {
                assert.value = self.nested(take(&mut assert.value));
                assert.message = assert.message.map(|message| self.nested(message));
                Statement::Assert(assert)
            }
        }
    }
}

/// A pipeline step written as `|> echo` refers to the previous step
/// implicitly. Once the pipeline is turned into a block it has to do so
/// explicitly.
fn fill_pipeline_echo(
    value: TypedExpr,
    kind: PipelineAssignmentKind,
    previous: &EcoString,
) -> TypedExpr {
    match (value, kind) {
        (
            TypedExpr::Echo {
                location,
                type_,
                expression: None,
                message,
            },
            PipelineAssignmentKind::Echo,
        ) => TypedExpr::Echo {
            location,
            expression: Some(Box::new(local_variable(
                previous.clone(),
                location,
                type_.clone(),
            ))),
            type_,
            message,
        },
        (value, _) => value,
    }
}

fn local_variable(name: EcoString, location: SrcSpan, type_: Arc<Type>) -> TypedExpr {
    TypedExpr::Var {
        location,
        constructor: ValueConstructor::local_variable(location, VariableOrigin::generated(), type_),
        name,
    }
}

fn named_argument(name: EcoString, location: SrcSpan, type_: Arc<Type>) -> TypedArg {
    Arg {
        names: ArgNames::Named { name, location },
        location,
        annotation: None,
        type_,
    }
}

fn discard_argument(location: SrcSpan, type_: Arc<Type>) -> TypedArg {
    Arg {
        names: ArgNames::Discard {
            name: "_".into(),
            location,
        },
        location,
        annotation: None,
        type_,
    }
}

fn call(location: SrcSpan, fun: TypedExpr, arguments: Vec<TypedExpr>) -> TypedExpr {
    let type_ = fun
        .type_()
        .return_type()
        .expect("called value is a function");
    TypedExpr::Call {
        location,
        type_,
        fun: Box::new(fun),
        arguments: arguments
            .into_iter()
            .map(|value| CallArg {
                label: None,
                location: value.location(),
                value,
                implicit: None,
            })
            .collect(),
        open_parenthesis: None,
    }
}

fn let_statement(name: EcoString, location: SrcSpan, value: TypedExpr) -> TypedStatement {
    let type_ = value.type_();
    Statement::Assignment(Box::new(Assignment {
        location,
        value,
        pattern: Pattern::Variable {
            location,
            name: name.clone(),
            type_: type_.clone(),
            origin: VariableOrigin::generated(),
        },
        kind: AssignmentKind::Generated,
        compiled_case: CompiledCase::simple_variable_assignment(name, type_),
        annotation: None,
    }))
}

fn block(location: SrcSpan, statements: Vec<TypedStatement>) -> TypedExpr {
    match Vec1::try_from_vec(statements) {
        Ok(statements) if statements.len() == 1 => match statements.into_vec().pop() {
            Some(Statement::Expression(expression)) => expression,
            Some(statement) => TypedExpr::Block {
                location,
                statements: vec1::vec1![statement],
            },
            None => unreachable!("one statement"),
        },
        Ok(statements) => TypedExpr::Block {
            location,
            statements,
        },
        Err(_) => unreachable!("blocks are never empty"),
    }
}
