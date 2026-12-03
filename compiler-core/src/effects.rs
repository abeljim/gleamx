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
//! - `Handle`: after lowering its subject is an `Fn` expression of no
//!   arguments, each operation clause's body is an `Fn` taking the
//!   operation's arguments followed by the continuation, and the value
//!   clause's body is an `Fn` of one argument.
//!
//! Functions that are total are left as they are, apart from any effectful
//! anonymous functions or handlers they contain.

use std::{
    borrow::Cow,
    collections::{HashSet, VecDeque},
    sync::Arc,
};

use ecow::{EcoString, eco_format};
use src_span::SrcSpan;
use vec1::Vec1;

use crate::{
    ast::{
        Arg, ArgNames, Assignment, AssignmentKind, BinOp, Clause, ClauseGuard, FunctionLiteralKind,
        Pattern, PipelineAssignmentKind, Statement, TypeAst, TypedArg, TypedExpr, TypedFunction,
        TypedModule, TypedOperationClause, TypedReturnClause, TypedStatement, UnqualifiedImport,
        visit::{self, Visit},
    },
    exhaustiveness::CompiledCase,
    type_::{
        ModuleValueConstructor, Type, ValueConstructor, ValueConstructorVariant, effects,
        error::VariableOrigin, expression::Purity, fn_with_effects,
    },
};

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
                .is_some_and(|effects| may_yield(&effects, &HashSet::new()))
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
            _subject: &'ast TypedExpr,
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
        .any(|function| !function.body.is_empty() && may_yield(&function.effects, &HashSet::new()))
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
///
/// An effect-polymorphic function, one whose effects are just a variable
/// such as `list.map`, is compiled twice. The direct copy keeps the function's
/// name and assumes the variable is the empty row, so it is the same code
/// plain Gleam would produce. The effectful copy, named with
/// `EFFECTFUL_SUFFIX`, handles yields. Each reference to such a function
/// picks the copy that matches its effects where it is used.
pub fn lower_module(module: &mut TypedModule) {
    let module_name = module.name.clone();
    let local_copies: HashSet<EcoString> = module
        .type_info
        .values
        .iter()
        .filter(|(_, value)| {
            matches!(
                &value.variant,
                ValueConstructorVariant::ModuleFn {
                    effectful_copy: true,
                    module,
                    ..
                } if *module == module_name
            )
        })
        .map(|(name, _)| name.clone())
        .collect();

    let mut imports = vec![];
    let functions = std::mem::take(&mut module.definitions.functions);
    for function in functions {
        if function.body.is_empty() {
            module.definitions.functions.push(function);
            continue;
        }
        let name = function
            .name
            .as_ref()
            .map(|(_, name)| name.clone())
            .unwrap_or_default();

        if local_copies.contains(&name) {
            let own_variable = effects::flatten(&function.effects).tail_id();
            // The effectful copy is always compiled from the Gleam body, even
            // when the function has an external implementation, which can't
            // handle effects.
            let mut effectful = function.clone();
            if let Some((location, _)) = effectful.name {
                effectful.name = Some((location, effectful_name(&name)));
            }
            effectful.external_erlang = None;
            effectful.external_javascript = None;
            let direct = lower_function(
                function,
                own_variable.into_iter().collect(),
                &module_name,
                &local_copies,
                &mut imports,
            );
            let effectful = lower_function(
                effectful,
                HashSet::new(),
                &module_name,
                &local_copies,
                &mut imports,
            );
            module.definitions.functions.push(direct);
            module.definitions.functions.push(effectful);
        } else {
            module.definitions.functions.push(lower_function(
                function,
                HashSet::new(),
                &module_name,
                &local_copies,
                &mut imports,
            ));
        }
    }

    add_effectful_imports(module, imports);
}

/// Functions that are effect-polymorphic also exist under this name, in their
/// effectful form.
pub const EFFECTFUL_SUFFIX: &str = "$effects";

fn effectful_name(name: &str) -> EcoString {
    eco_format!("{name}{EFFECTFUL_SUFFIX}")
}

fn lower_function(
    mut function: TypedFunction,
    total_variables: HashSet<u64>,
    module_name: &EcoString,
    local_copies: &HashSet<EcoString>,
    imports: &mut Vec<EffectfulImport>,
) -> TypedFunction {
    let mut lowerer = Lowerer {
        next_variable: 0,
        effects: function.effects.clone(),
        total_variables,
    };
    let body = std::mem::take(&mut function.body);
    let mut body = if may_yield(&function.effects, &lowerer.total_variables) {
        lowerer.statements(body)
    } else {
        body.into_iter()
            .map(|statement| lowerer.nested_statement(statement))
            .collect()
    };

    let mut references = References {
        total_variables: &lowerer.total_variables,
        module_name,
        local_copies,
        imports,
    };
    for statement in &mut body {
        references.statement(statement);
    }
    function.body = body;
    function
}

/// An unqualified import of a function whose effectful copy is used, which
/// the JavaScript back end needs to import too.
struct EffectfulImport {
    module: EcoString,
    name: EcoString,
    alias: EcoString,
}

fn add_effectful_imports(module: &mut TypedModule, imports: Vec<EffectfulImport>) {
    for EffectfulImport {
        module: imported_module,
        name,
        alias,
    } in imports
    {
        let Some(import) = module
            .definitions
            .imports
            .iter_mut()
            .find(|import| import.module == imported_module)
        else {
            continue;
        };
        let name = effectful_name(&name);
        let as_name = (alias != name).then(|| effectful_name(&alias));
        let already_imported = import
            .unqualified_values
            .iter()
            .any(|existing| existing.name == name && existing.as_name == as_name);
        if !already_imported {
            import.unqualified_values.push(UnqualifiedImport {
                name,
                location: SrcSpan::default(),
                name_position: 0,
                as_name,
            });
        }
    }
}

/// Points each reference to an effect-polymorphic function at the copy that
/// matches its effects.
struct References<'a> {
    total_variables: &'a HashSet<u64>,
    module_name: &'a EcoString,
    local_copies: &'a HashSet<EcoString>,
    imports: &'a mut Vec<EffectfulImport>,
}

impl References<'_> {
    fn needs_effectful_copy(&self, type_: &Arc<Type>) -> bool {
        type_
            .fn_effects()
            .is_some_and(|effects| may_yield(&effects, self.total_variables))
    }

    fn expression(&mut self, expression: &mut TypedExpr) {
        match expression {
            TypedExpr::Var {
                name, constructor, ..
            } => {
                let needs_effectful_copy = self.needs_effectful_copy(&constructor.type_);
                if let ValueConstructorVariant::ModuleFn {
                    name: function_name,
                    module,
                    effectful_copy,
                    external_erlang,
                    external_javascript,
                    ..
                } = &mut constructor.variant
                {
                    let has_copy = if module == self.module_name {
                        self.local_copies.contains(function_name)
                    } else {
                        *effectful_copy
                    };
                    if has_copy && needs_effectful_copy {
                        if module != self.module_name {
                            self.imports.push(EffectfulImport {
                                module: module.clone(),
                                name: function_name.clone(),
                                alias: name.clone(),
                            });
                        }
                        *function_name = effectful_name(function_name);
                        *name = effectful_name(name);
                        *external_erlang = None;
                        *external_javascript = None;
                    }
                }
            }

            TypedExpr::ModuleSelect {
                label,
                constructor:
                    ModuleValueConstructor::Fn {
                        name,
                        effectful_copy: true,
                        external_erlang,
                        external_javascript,
                        ..
                    },
                type_,
                ..
            } => {
                if self.needs_effectful_copy(type_) {
                    *name = effectful_name(name);
                    *label = effectful_name(label);
                    *external_erlang = None;
                    *external_javascript = None;
                }
            }

            TypedExpr::Block { statements, .. } => {
                for statement in statements.iter_mut() {
                    self.statement(statement);
                }
            }
            TypedExpr::Fn { body, .. } => {
                for statement in body.iter_mut() {
                    self.statement(statement);
                }
            }
            TypedExpr::Pipeline {
                first_value,
                assignments,
                finally,
                ..
            } => {
                self.expression(&mut first_value.value);
                for (assignment, _) in assignments {
                    self.expression(&mut assignment.value);
                }
                self.expression(finally);
            }
            TypedExpr::Case {
                subjects, clauses, ..
            } => {
                for subject in subjects {
                    self.expression(subject);
                }
                for clause in clauses {
                    self.expression(&mut clause.then);
                }
            }
            TypedExpr::Handle {
                subject,
                clauses,
                return_clause,
                ..
            } => {
                self.expression(subject);
                for clause in clauses {
                    self.expression(&mut clause.body);
                }
                if let Some(clause) = return_clause {
                    self.expression(&mut clause.body);
                }
            }
            TypedExpr::EffectBind {
                value,
                continuation,
                ..
            } => {
                self.expression(value);
                self.expression(continuation);
            }
            TypedExpr::RecordUpdate {
                updated_record,
                constructor,
                arguments,
                ..
            } => {
                self.expression(updated_record);
                self.expression(constructor);
                for argument in arguments {
                    self.expression(&mut argument.value);
                }
            }
            expression => {
                for child in children_mut(expression) {
                    self.expression(child);
                }
            }
        }
    }

    fn statement(&mut self, statement: &mut TypedStatement) {
        match statement {
            Statement::Expression(expression) => self.expression(expression),
            Statement::Assignment(assignment) => self.expression(&mut assignment.value),
            Statement::Use(use_) => self.expression(&mut use_.call),
            Statement::Assert(assert) => {
                self.expression(&mut assert.value);
                if let Some(message) = &mut assert.message {
                    self.expression(message);
                }
            }
        }
    }
}

/// Whether code with these effects may yield to a handler, given that the
/// variables in `total_variables` are the empty row.
pub fn may_yield(effects: &Arc<Type>, total_variables: &HashSet<u64>) -> bool {
    !effects::is_total_given(effects, total_variables)
}

fn call_may_yield(fun: &TypedExpr, total: &HashSet<u64>) -> bool {
    fun.type_()
        .fn_effects()
        .is_some_and(|effects| may_yield(&effects, total))
}

/// Whether evaluating an expression may produce a yield. Anonymous functions
/// are not evaluated when they are created, so their bodies don't count.
fn yields(expression: &TypedExpr, total: &HashSet<u64>) -> bool {
    let yields = |expression: &TypedExpr| yields(expression, total);
    match expression {
        TypedExpr::Call { fun, arguments, .. } => {
            call_may_yield(fun, total)
                || yields(fun)
                || arguments.iter().any(|argument| yields(&argument.value))
        }
        TypedExpr::Handle { outer_effects, .. } => may_yield(outer_effects, total),
        // Ambient operations never yield: see "Ambient effects" in `EFFECTS.md`.
        TypedExpr::Perform { effect, .. } => !effect.ambient,
        TypedExpr::EffectBind { .. } => true,
        TypedExpr::Fn { .. } => false,
        TypedExpr::Block { statements, .. } => statements
            .iter()
            .any(|statement| statement_yields(statement, total)),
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

fn statement_yields(statement: &TypedStatement, total: &HashSet<u64>) -> bool {
    let yields = |expression: &TypedExpr| yields(expression, total);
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
    /// Effect variables taken to be the empty row in the copy being lowered.
    total_variables: HashSet<u64>,
}

impl Lowerer {
    fn yields(&self, expression: &TypedExpr) -> bool {
        yields(expression, &self.total_variables)
    }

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

                Statement::Expression(expression) if self.yields(&expression) => {
                    let value = self.expression(expression);
                    let rest = self.statements(queue.drain(..).collect());
                    let location = value.location();
                    let argument = discard_argument(location, value.type_());
                    output.push(Statement::Expression(self.bind(value, argument, rest)));
                }

                Statement::Expression(expression) => {
                    output.push(Statement::Expression(self.nested(expression)));
                }

                Statement::Assignment(mut assignment) if self.yields(&assignment.value) => {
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

                Statement::Assert(mut assert) if self.yields(&assert.value) => {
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
        if !self.yields(&expression) {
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
            } if self.yields(&right) => {
                self.short_circuit(location, type_, operator, *left, *right)
            }

            TypedExpr::Handle {
                location,
                type_,
                effect,
                subject,
                clauses,
                return_clause,
                outer_effects,
            } => self.handle(
                location,
                type_,
                effect,
                *subject,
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
        let last_yielding = children.iter().rposition(|child| self.yields(child));
        for (index, child) in children.iter_mut().enumerate() {
            let value = take(child);
            match last_yielding {
                Some(last) if index <= last && !is_trivial(&value) => {
                    let location = value.location();
                    let (name, variable) = self.fresh_variable(location, value.type_());
                    let child_yields = self.yields(&value);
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
        let left_yields = self.yields(&left);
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
        subject: TypedExpr,
        clauses: Vec<TypedOperationClause>,
        return_clause: Option<Box<TypedReturnClause>>,
        outer_effects: Arc<Type>,
    ) -> TypedExpr {
        // The subject is run by the handler, so it becomes a function.
        let outer = std::mem::replace(
            &mut self.effects,
            effects::row(vec![effect.clone()], Some(outer_effects.clone())),
        );
        let subject_location = subject.location();
        let subject = vec![Statement::Expression(self.expression(subject))];
        let subject = self.function(subject_location, vec![], subject);
        self.effects = outer;

        // Each clause becomes a function of the operation's arguments followed
        // by the continuation.
        let clauses = clauses
            .into_iter()
            .map(|mut clause| {
                let value = take(&mut clause.body);
                let mut arguments = std::mem::take(&mut clause.arguments);
                let body = if effect.ambient {
                    // Runs where the operation is performed, returning its
                    // result instead of resuming.
                    let resume = match &clause.resume.names {
                        ArgNames::Named { location, .. }
                        | ArgNames::NamedLabelled {
                            name_location: location,
                            ..
                        } => *location,
                        ArgNames::Discard { location, .. }
                        | ArgNames::LabelledDiscard {
                            name_location: location,
                            ..
                        } => *location,
                    };
                    let value = strip_tail_resume(value, resume);
                    vec![Statement::Expression(self.nested(value))]
                } else {
                    arguments.push(clause.resume.clone());
                    vec![Statement::Expression(self.expression(value))]
                };
                clause.body = self.function(clause.location, arguments, body);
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
            subject: Box::new(subject),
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
                    Some(function_effects)
                        if may_yield(&function_effects, &self.total_variables) =>
                    {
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
                subject,
                clauses,
                return_clause,
                outer_effects,
            } => self.handle(
                location,
                type_,
                effect,
                *subject,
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

/// Whether `expression` refers to the variable defined at `definition`.
fn is_variable_defined_at(expression: &TypedExpr, definition: SrcSpan) -> bool {
    matches!(
        expression,
        TypedExpr::Var {
            constructor: ValueConstructor {
                variant: ValueConstructorVariant::LocalVariable { location, .. },
                ..
            },
            ..
        } if *location == definition
    )
}

/// How many times a handler clause resumes in tail position, if every way
/// through it ends by resuming.
fn tail_resumptions(expression: &TypedExpr, resume: SrcSpan) -> Option<usize> {
    match expression {
        TypedExpr::Block { statements, .. } => match statements.last() {
            Statement::Expression(expression) => tail_resumptions(expression, resume),
            Statement::Assignment(_) | Statement::Use(_) | Statement::Assert(_) => None,
        },
        TypedExpr::Case { clauses, .. } => clauses
            .iter()
            .map(|clause| tail_resumptions(&clause.then, resume))
            .sum(),
        TypedExpr::Call { fun, arguments, .. }
            if arguments.len() == 1 && is_variable_defined_at(fun, resume) =>
        {
            Some(1)
        }
        _ => None,
    }
}

/// Whether a clause handling an ambient effect's operation can run where the
/// operation is performed: it calls `resume`, defined at `resume`, exactly
/// once on every path, as the last thing it does. See "Ambient effects" in
/// `EFFECTS.md`.
pub fn is_tail_resumptive(body: &TypedExpr, resume: SrcSpan) -> bool {
    struct References {
        resume: SrcSpan,
        count: usize,
    }

    impl<'ast> Visit<'ast> for References {
        fn visit_typed_expr_var(
            &mut self,
            _location: &'ast SrcSpan,
            constructor: &'ast ValueConstructor,
            _name: &'ast EcoString,
        ) {
            if let ValueConstructorVariant::LocalVariable { location, .. } = &constructor.variant
                && *location == self.resume
            {
                self.count += 1;
            }
        }
    }

    let mut references = References { resume, count: 0 };
    references.visit_typed_expr(body);
    tail_resumptions(body, resume) == Some(references.count)
}

/// Replace each tail call `resume(value)` with `value`, turning a
/// tail-resumptive clause into a function returning the operation's result.
fn strip_tail_resume(expression: TypedExpr, resume: SrcSpan) -> TypedExpr {
    match expression {
        TypedExpr::Block {
            location,
            statements,
        } => {
            let mut statements = statements.into_vec();
            if let Some(Statement::Expression(last)) = statements.pop() {
                statements.push(Statement::Expression(strip_tail_resume(last, resume)));
            }
            block(location, statements)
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
            subjects,
            clauses: clauses
                .into_iter()
                .map(|mut clause| {
                    clause.then = strip_tail_resume(clause.then, resume);
                    clause
                })
                .collect(),
            compiled_case,
        },
        TypedExpr::Call {
            fun, mut arguments, ..
        } if arguments.len() == 1 && is_variable_defined_at(&fun, resume) => {
            arguments.remove(0).value
        }
        expression => expression,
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
