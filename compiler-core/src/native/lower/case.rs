//! Decision trees (`case`, `let`, `let assert`) and clause guards.
//!
//! The exhaustiveness checker compiles patterns to a [`Decision`] tree. Its
//! variables are the subjects and the values reached through them (fields of
//! a checked variant, elements of a tuple, head and tail of a list); they are
//! read from their parent with `Field` the first time they are needed on a
//! path, see [`Paths`]. The rest of a string after a prefix pattern is also
//! computed (copied) the first time it is needed.
//!
//! A clause body reached from a single place in the tree is lowered there.
//! One reached from several places (alternative patterns, or a clause after a
//! guard or a catch-all) is a join point whose parameters are the clause's
//! variables, sorted by name.

use super::builder::{Frame, hole};
use super::expr::Cont;
use super::{Error, Lowerer, Result, check_field_count, is_bool, string_literal, tuple_arity};
use crate::ast::{
    AssignmentKind, ClauseGuard, Pattern, SrcSpan, TypedAssignment, TypedClause, TypedClauseGuard,
    TypedExpr,
};
use crate::exhaustiveness::{
    Body, BoundValue, CompiledCase, Decision, FallbackCheck, ReadAction, ReadType, RuntimeCheck,
    Variable, VariableUsage,
};
use crate::native::nir::{
    self, Expr, JoinId, ObjectLayout, PanicKind, PrimOp, Repr, Stmt, SwitchOn, Var,
};
use ecow::EcoString;
use std::collections::{BTreeMap, HashMap};

/// What a decision tree variable is bound to on the current path.
#[derive(Clone, Debug)]
enum PathValue {
    Bound(Var),
    /// Not read yet: field `index` of decision variable `parent`.
    Field {
        parent: usize,
        index: u32,
        layout: ObjectLayout,
        repr: Repr,
    },
    /// Not computed yet: the `String` decision variable `parent` without
    /// `prefix`, which it starts with.
    StringRest {
        parent: usize,
        prefix: EcoString,
    },
}

/// The decision variables on the current path, and the bit array segments
/// read and codepoint lengths decoded on it (by bit array decision variable
/// and read), so a segment is read once.
#[derive(Clone, Debug, Default)]
pub(super) struct Paths {
    values: im::HashMap<usize, PathValue>,
    segments: im::HashMap<(usize, ReadAction), Var>,
    /// Keyed by `VariableUsage::CodepointLength`s.
    codepoint_lengths: im::HashMap<(usize, VariableUsage), Var>,
}

impl Paths {
    fn new() -> Self {
        Self::default()
    }

    fn get(&self, id: &usize) -> Option<&PathValue> {
        self.values.get(id)
    }

    fn insert(&mut self, id: usize, value: PathValue) -> Option<PathValue> {
        self.values.insert(id, value)
    }

    pub(super) fn segment(&self, bit_array: usize, read: &ReadAction) -> Option<Var> {
        self.segments.get(&(bit_array, read.clone())).copied()
    }

    pub(super) fn insert_segment(&mut self, bit_array: usize, read: ReadAction, var: Var) {
        let _ = self.segments.insert((bit_array, read), var);
    }

    pub(super) fn codepoint_length(&self, bit_array: usize, length: &VariableUsage) -> Option<Var> {
        self.codepoint_lengths
            .get(&(bit_array, length.clone()))
            .copied()
    }

    pub(super) fn insert_codepoint_length(
        &mut self,
        bit_array: usize,
        length: VariableUsage,
        var: Var,
    ) {
        let _ = self.codepoint_lengths.insert((bit_array, length), var);
    }
}

/// Where a clause body is lowered.
#[derive(Clone, Debug)]
enum Target {
    /// At the only `Run` reaching it.
    Inline,
    /// In a join point.
    Join { id: JoinId, names: Vec<EcoString> },
}

struct Tree<'t> {
    kind: TreeKind<'t>,
    /// For errors about unsupported patterns.
    location: SrcSpan,
}

enum TreeKind<'t> {
    Case {
        clauses: &'t [TypedClause],
        targets: HashMap<usize, Target>,
        cont: Cont,
    },
    Let {
        /// `Inline`: the rest of the block is spliced in at the `Run`.
        target: Target,
        /// The variables bound at the `Run` of an `Inline` target.
        bound: Option<Vec<(EcoString, Var)>>,
        assert: Option<(Option<&'t TypedExpr>, SrcSpan)>,
    },
}

/// The bodies reached by each clause, with how many times each is reached.
fn clause_bodies<'d>(decision: &'d Decision, bodies: &mut BTreeMap<usize, (usize, &'d Body)>) {
    let mut add = |body: &'d Body| {
        let _ = bodies
            .entry(body.clause_index)
            .and_modify(|(count, _)| *count += 1)
            .or_insert((1, body));
    };
    match decision {
        Decision::Run { body } => add(body),
        Decision::Guard {
            if_true, if_false, ..
        } => {
            add(if_true);
            clause_bodies(if_false, bodies);
        }
        Decision::Switch {
            choices, fallback, ..
        } => {
            for (_, choice) in choices {
                clause_bodies(choice, bodies);
            }
            clause_bodies(fallback, bodies);
        }
        Decision::Fail => {}
    }
}

/// The names bound by a body, sorted, with the representation of each.
fn bound_names(lowerer: &Lowerer<'_>, body: &Body) -> Vec<(EcoString, Repr)> {
    let mut names = BTreeMap::new();
    for (name, value) in &body.bindings {
        let repr = match value {
            BoundValue::Variable(variable) => lowerer.repr(&variable.type_),
            BoundValue::LiteralInt(value) => match nir::fixnum_value(value) {
                Some(_) => Repr::Immediate,
                None => Repr::Any,
            },
            BoundValue::LiteralString(_) => Repr::Boxed,
            BoundValue::LiteralFloat(_) => Repr::Float,
            BoundValue::BitArraySlice { read_action, .. } => match read_action.type_ {
                ReadType::Int => Repr::Any,
                ReadType::UtfCodepoint(_) => Repr::Immediate,
                ReadType::Float => Repr::Float,
                ReadType::BitArray | ReadType::String => Repr::Boxed,
            },
        };
        let _ = names.insert(name.clone(), repr);
    }
    names.into_iter().collect()
}

impl<'a> Lowerer<'a> {
    pub(super) fn case(
        &mut self,
        subjects: &[TypedExpr],
        clauses: &[TypedClause],
        compiled_case: &CompiledCase,
        location: SrcSpan,
        cont: Cont,
    ) -> Result<Stmt> {
        let mut paths = Paths::new();
        for (subject, variable) in subjects.iter().zip(&compiled_case.subject_variables) {
            let var = self.expr(subject)?;
            let _ = paths.insert(variable.id, PathValue::Bound(var));
        }

        let mut bodies = BTreeMap::new();
        clause_bodies(&compiled_case.tree, &mut bodies);
        let mut targets = HashMap::new();
        let mut joins = vec![];
        for (clause_index, (count, body)) in bodies {
            if count == 1 {
                let _ = targets.insert(clause_index, Target::Inline);
                continue;
            }
            let id = self.ctx().new_join();
            let names = bound_names(self, body);
            let params = names
                .iter()
                .map(|(name, repr)| self.ctx().new_var(Some(name.clone()), *repr))
                .collect::<Vec<_>>();
            let names = names.into_iter().map(|(name, _)| name).collect::<Vec<_>>();
            joins.push((clause_index, id, names.clone(), params));
            let _ = targets.insert(clause_index, Target::Join { id, names });
        }

        let mut tree = Tree {
            kind: TreeKind::Case {
                clauses,
                targets,
                cont,
            },
            location,
        };
        let mut statement =
            self.branch(|this| this.decision(&mut tree, paths, &compiled_case.tree))?;
        for (clause_index, id, names, params) in joins.into_iter().rev() {
            let body = self.branch(|this| {
                for (name, param) in names.iter().zip(&params) {
                    this.ctx().bind(name, *param);
                }
                this.tail(&clause(clauses, clause_index).then, cont)
            })?;
            statement = Stmt::Join {
                id,
                params,
                body: Box::new(body),
                rest: Box::new(statement),
            };
        }
        Ok(self.finish(statement))
    }

    /// `let` and `let assert`. Returns the value of the statement: the
    /// subject.
    pub(super) fn assignment(&mut self, assignment: &TypedAssignment) -> Result<Var> {
        let subject = self.expr(&assignment.value)?;
        if let Pattern::Variable { name, .. } = &assignment.pattern {
            self.ctx().bind(name, subject);
            return Ok(subject);
        }

        let compiled_case = &assignment.compiled_case;
        let mut paths = Paths::new();
        let variable = compiled_case
            .subject_variables
            .first()
            .expect("let with a subject");
        let _ = paths.insert(variable.id, PathValue::Bound(subject));
        let assert = match &assignment.kind {
            AssignmentKind::Assert {
                location, message, ..
            } => Some((message.as_ref(), *location)),
            AssignmentKind::Let | AssignmentKind::Generated => None,
        };

        let mut bodies = BTreeMap::new();
        clause_bodies(&compiled_case.tree, &mut bodies);
        let runs: usize = bodies.values().map(|(count, _)| count).sum();

        if runs <= 1 {
            let mut tree = Tree {
                kind: TreeKind::Let {
                    target: Target::Inline,
                    bound: None,
                    assert,
                },
                location: assignment.location,
            };
            let statement =
                self.branch(|this| this.decision(&mut tree, paths, &compiled_case.tree))?;
            self.ctx().frames.push(Frame::Splice(statement));
            let TreeKind::Let { bound, .. } = tree.kind else {
                unreachable!()
            };
            match bound {
                Some(bound) => {
                    for (name, var) in bound {
                        self.ctx().bind(&name, var);
                    }
                }
                // The pattern never matches: the rest of the block is
                // unreachable, but still lowered.
                None => {
                    for variable in assignment.pattern.bound_variables() {
                        let repr = self.repr(&variable.type_);
                        let var = self.new_var(repr);
                        self.ctx().bind(&variable.name(), var);
                    }
                }
            }
        } else {
            let (_, body) = bodies.values().next().expect("a body");
            let names = bound_names(self, body);
            let params = names
                .iter()
                .map(|(name, repr)| self.ctx().new_var(Some(name.clone()), *repr))
                .collect::<Vec<_>>();
            let names = names.into_iter().map(|(name, _)| name).collect::<Vec<_>>();
            let id = self.ctx().new_join();
            let mut tree = Tree {
                kind: TreeKind::Let {
                    target: Target::Join {
                        id,
                        names: names.clone(),
                    },
                    bound: None,
                    assert,
                },
                location: assignment.location,
            };
            let rest = self.branch(|this| this.decision(&mut tree, paths, &compiled_case.tree))?;
            self.ctx().frames.push(Frame::Splice(Stmt::Join {
                id,
                params: params.clone(),
                body: Box::new(hole()),
                rest: Box::new(rest),
            }));
            for (name, param) in names.iter().zip(params) {
                self.ctx().bind(name, param);
            }
        }
        Ok(subject)
    }

    /// Lower a decision tree node, finishing the current block.
    fn decision(
        &mut self,
        tree: &mut Tree<'_>,
        mut paths: Paths,
        decision: &Decision,
    ) -> Result<Stmt> {
        match decision {
            Decision::Run { body } => self.run(tree, &mut paths, body),
            Decision::Guard {
                guard,
                if_true,
                if_false,
            } => self.guard_decision(tree, paths, *guard, if_true, if_false),
            Decision::Switch {
                var,
                choices,
                fallback,
                fallback_check,
            } => self.switch(tree, paths, var, choices, fallback, fallback_check),
            Decision::Fail => match &tree.kind {
                TreeKind::Let {
                    assert: Some((message, location)),
                    ..
                } => {
                    let (message, location) = (*message, *location);
                    let message = message.map(|message| self.expr(message)).transpose()?;
                    let panic = self.panic_stmt(PanicKind::LetAssert, message, location);
                    Ok(self.finish(panic))
                }
                TreeKind::Let { assert: None, .. } | TreeKind::Case { .. } => {
                    unreachable!("inexhaustive pattern reached native lowering")
                }
            },
        }
    }

    fn run(&mut self, tree: &mut Tree<'_>, paths: &mut Paths, body: &Body) -> Result<Stmt> {
        let mut bound: Vec<(EcoString, Var)> = vec![];
        for (name, value) in &body.bindings {
            let var = self.bound_value(paths, value, tree.location)?;
            bound.push((name.clone(), var));
        }
        let find = |name: &EcoString| {
            bound
                .iter()
                .rev()
                .find(|(bound_name, _)| bound_name == name)
                .map(|(_, var)| *var)
                .expect("clause variable bound")
        };

        match &mut tree.kind {
            TreeKind::Case {
                clauses,
                targets,
                cont,
            } => match targets.get(&body.clause_index).expect("clause target") {
                Target::Inline => {
                    let (clauses, cont) = (*clauses, *cont);
                    for (name, var) in &bound {
                        self.ctx().bind(name, *var);
                    }
                    self.tail(&clause(clauses, body.clause_index).then, cont)
                }
                Target::Join { id, names } => {
                    let tail = Stmt::Jump {
                        id: *id,
                        args: names.iter().map(find).collect(),
                    };
                    Ok(self.finish(tail))
                }
            },
            TreeKind::Let {
                target, bound: out, ..
            } => match target {
                Target::Inline => {
                    *out = Some(bound);
                    Ok(self.finish(hole()))
                }
                Target::Join { id, names } => {
                    let tail = Stmt::Jump {
                        id: *id,
                        args: names.iter().map(find).collect(),
                    };
                    Ok(self.finish(tail))
                }
            },
        }
    }

    fn bound_value(
        &mut self,
        paths: &mut Paths,
        value: &BoundValue,
        location: SrcSpan,
    ) -> Result<Var> {
        match value {
            BoundValue::Variable(variable) => Ok(self.materialize(paths, variable.id)),
            BoundValue::LiteralString(value) => {
                Ok(self.let_(Expr::String(string_literal(value)), Repr::Boxed))
            }
            BoundValue::LiteralInt(value) => Ok(self.int_literal(value)),
            BoundValue::LiteralFloat(value) => {
                let value = value.replace("_", "").parse().expect("float literal");
                Ok(self.float_literal(value))
            }
            BoundValue::BitArraySlice {
                bit_array,
                read_action,
            } => {
                let bits = self.materialize(paths, bit_array.id);
                self.read_segment(paths, bits, bit_array.id, read_action, location)
            }
        }
    }

    /// The variable holding decision variable `id` on this path, reading it
    /// from its parent if needed.
    fn materialize(&mut self, paths: &mut Paths, id: usize) -> Var {
        match paths.get(&id).cloned().expect("decision variable in scope") {
            PathValue::Bound(var) => var,
            PathValue::Field {
                parent,
                index,
                layout,
                repr,
            } => {
                let object = self.materialize(paths, parent);
                let var = self.let_(
                    Expr::Field {
                        object,
                        index,
                        layout,
                    },
                    repr,
                );
                let _ = paths.insert(id, PathValue::Bound(var));
                var
            }
            PathValue::StringRest { parent, prefix } => {
                let string = self.materialize(paths, parent);
                let prefix = self.let_(Expr::String(prefix), Repr::Boxed);
                let var = self.prim(PrimOp::StringDropPrefix, vec![string, prefix]);
                let _ = paths.insert(id, PathValue::Bound(var));
                var
            }
        }
    }

    /// Record the variables a successful check gives access to.
    fn record_check(
        &mut self,
        paths: &mut Paths,
        variable: &Variable,
        check: &RuntimeCheck,
        location: SrcSpan,
    ) -> Result<()> {
        let mut raw = 0;
        let fields: Vec<&Variable> = match check {
            RuntimeCheck::Variant { fields, index, .. } => {
                raw = self.constructor_raw(&variable.type_, *index as u16);
                fields.iter().collect()
            }
            RuntimeCheck::Tuple { elements, .. } => elements.iter().collect(),
            RuntimeCheck::NonEmptyList { first, rest } => vec![first, rest],
            RuntimeCheck::StringPrefix { prefix, rest } => {
                let value = PathValue::StringRest {
                    parent: variable.id,
                    prefix: string_literal(prefix),
                };
                let _ = paths.insert(rest.id, value);
                return Ok(());
            }
            RuntimeCheck::BitArray { .. }
            | RuntimeCheck::Int { .. }
            | RuntimeCheck::Float { .. }
            | RuntimeCheck::String { .. }
            | RuntimeCheck::EmptyList => vec![],
        };
        check_field_count(fields.len(), "a record or tuple pattern", location)?;
        let layout = ObjectLayout::Fields {
            count: fields.len() as u32,
            raw,
        };
        for (index, field) in fields.into_iter().enumerate() {
            let value = PathValue::Field {
                parent: variable.id,
                index: index as u32,
                layout,
                repr: self.repr(&field.type_),
            };
            let _ = paths.insert(field.id, value);
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn switch(
        &mut self,
        tree: &mut Tree<'_>,
        mut paths: Paths,
        variable: &Variable,
        choices: &[(RuntimeCheck, Decision)],
        fallback: &Decision,
        fallback_check: &FallbackCheck,
    ) -> Result<Stmt> {
        let location = tree.location;
        let Some((first, first_decision)) = choices.first() else {
            // Only one possibility: no check needed.
            if let FallbackCheck::RuntimeCheck { check } = fallback_check {
                self.record_check(&mut paths, variable, check, location)?;
            }
            return self.decision(tree, paths, fallback);
        };

        match first {
            // A tuple always matches its tuple check.
            RuntimeCheck::Tuple { .. } => {
                self.record_check(&mut paths, variable, first, location)?;
                self.decision(tree, paths, first_decision)
            }
            RuntimeCheck::BitArray { .. } => {
                let bits = self.materialize(&mut paths, variable.id);
                self.bit_array_checks(tree, paths, bits, variable.id, choices, fallback)
            }

            RuntimeCheck::Variant { .. }
            | RuntimeCheck::EmptyList
            | RuntimeCheck::NonEmptyList { .. }
                if is_bool(&variable.type_) =>
            {
                // `True` is variant 0 of the prelude's `Bool`, `False` 1.
                let value = self.materialize(&mut paths, variable.id);
                let mut if_true = fallback;
                let mut if_false = fallback;
                for (check, decision) in choices {
                    match check {
                        RuntimeCheck::Variant { index: 0, .. } => if_true = decision,
                        _ => if_false = decision,
                    }
                }
                let then = self.branch(|this| this.decision(tree, paths.clone(), if_true))?;
                let otherwise = self.branch(|this| this.decision(tree, paths.clone(), if_false))?;
                Ok(self.finish(Stmt::If {
                    condition: value,
                    then: Box::new(then),
                    otherwise: Box::new(otherwise),
                }))
            }

            RuntimeCheck::Variant { .. }
            | RuntimeCheck::EmptyList
            | RuntimeCheck::NonEmptyList { .. } => {
                let value = self.materialize(&mut paths, variable.id);
                let mut cases = Vec::with_capacity(choices.len());
                for (check, decision) in choices {
                    let tag = match check {
                        RuntimeCheck::Variant { index, .. } => *index as i64,
                        RuntimeCheck::EmptyList => 0,
                        RuntimeCheck::NonEmptyList { .. } => 1,
                        _ => unreachable!("mixed checks in a switch"),
                    };
                    let case = self.branch(|this| {
                        let mut paths = paths.clone();
                        this.record_check(&mut paths, variable, check, location)?;
                        this.decision(tree, paths, decision)
                    })?;
                    cases.push((tag, case));
                }
                let default = self.branch(|this| {
                    let mut paths = paths.clone();
                    if let FallbackCheck::RuntimeCheck { check } = fallback_check {
                        this.record_check(&mut paths, variable, check, location)?;
                    }
                    this.decision(tree, paths, fallback)
                })?;
                Ok(self.finish(Stmt::Switch {
                    value,
                    on: SwitchOn::Tag,
                    cases,
                    default: Box::new(default),
                }))
            }

            RuntimeCheck::Int { .. } => {
                let value = self.materialize(&mut paths, variable.id);
                // Fixnum keys are a switch; a `BIGINT` never equals one, so
                // keys outside the fixnum range are compared in its default
                // branch.
                let mut cases = Vec::with_capacity(choices.len());
                let mut big = vec![];
                for (check, decision) in choices {
                    let RuntimeCheck::Int { int_value: key } = check else {
                        unreachable!("mixed checks in a switch")
                    };
                    match nir::fixnum_value(key) {
                        Some(key) => {
                            let case =
                                self.branch(|this| this.decision(tree, paths.clone(), decision))?;
                            cases.push((key, case));
                        }
                        None => big.push((key, decision)),
                    }
                }
                let default = self.branch(|this| {
                    this.big_int_checks(tree, paths.clone(), value, &big, fallback)
                })?;
                if cases.is_empty() {
                    return Ok(self.finish(default));
                }
                Ok(self.finish(Stmt::Switch {
                    value,
                    on: SwitchOn::Int,
                    cases,
                    default: Box::new(default),
                }))
            }

            RuntimeCheck::Float { .. }
            | RuntimeCheck::String { .. }
            | RuntimeCheck::StringPrefix { .. } => {
                let value = self.materialize(&mut paths, variable.id);
                self.literal_checks(tree, paths, variable, value, choices, fallback)
            }
        }
    }

    /// `if value == key1 { .. } else if value == key2 { .. } else ..` for
    /// `Int` keys outside the fixnum range.
    fn big_int_checks(
        &mut self,
        tree: &mut Tree<'_>,
        paths: Paths,
        value: Var,
        keys: &[(&num_bigint::BigInt, &Decision)],
        fallback: &Decision,
    ) -> Result<Stmt> {
        let Some(((key, decision), rest)) = keys.split_first() else {
            return self.decision(tree, paths, fallback);
        };
        let key = self.int_literal(key);
        let condition = self.prim(PrimOp::IntEq, vec![value, key]);
        let then = self.branch(|this| this.decision(tree, paths.clone(), decision))?;
        let otherwise =
            self.branch(|this| this.big_int_checks(tree, paths.clone(), value, rest, fallback))?;
        Ok(self.finish(Stmt::If {
            condition,
            then: Box::new(then),
            otherwise: Box::new(otherwise),
        }))
    }

    /// `if value == literal1 { .. } else if value == literal2 { .. } else ..`
    /// for `Float` and `String` checks, and string prefix checks
    /// (`string_starts_with`), in order.
    fn literal_checks(
        &mut self,
        tree: &mut Tree<'_>,
        paths: Paths,
        variable: &Variable,
        value: Var,
        choices: &[(RuntimeCheck, Decision)],
        fallback: &Decision,
    ) -> Result<Stmt> {
        let Some(((check, decision), rest)) = choices.split_first() else {
            return self.decision(tree, paths, fallback);
        };
        let location = tree.location;
        let (literal, op) = match check {
            RuntimeCheck::Float { float_value } => {
                (self.float_literal(float_value.value()), PrimOp::EqFloat)
            }
            RuntimeCheck::String { value } => (
                self.let_(Expr::String(string_literal(value)), Repr::Boxed),
                PrimOp::EqString,
            ),
            RuntimeCheck::StringPrefix { prefix, .. } => (
                self.let_(Expr::String(string_literal(prefix)), Repr::Boxed),
                PrimOp::StringStartsWith,
            ),
            _ => unreachable!("mixed checks in a switch"),
        };
        let condition = self.prim(op, vec![value, literal]);
        let then = self.branch(|this| {
            let mut paths = paths.clone();
            this.record_check(&mut paths, variable, check, location)?;
            this.decision(tree, paths, decision)
        })?;
        let otherwise = self.branch(|this| {
            this.literal_checks(tree, paths.clone(), variable, value, rest, fallback)
        })?;
        Ok(self.finish(Stmt::If {
            condition,
            then: Box::new(then),
            otherwise: Box::new(otherwise),
        }))
    }

    /// `if test1 { .. } else if test2 { .. } else ..` for the bit array
    /// tests on `bits` (decision variable `id`).
    fn bit_array_checks(
        &mut self,
        tree: &mut Tree<'_>,
        mut paths: Paths,
        bits: Var,
        id: usize,
        choices: &[(RuntimeCheck, Decision)],
        fallback: &Decision,
    ) -> Result<Stmt> {
        let Some(((check, decision), rest)) = choices.split_first() else {
            return self.decision(tree, paths, fallback);
        };
        let RuntimeCheck::BitArray { test } = check else {
            unreachable!("mixed checks in a switch")
        };
        let condition = self.bit_array_test(&mut paths, bits, id, test, tree.location)?;
        let then = self.branch(|this| this.decision(tree, paths.clone(), decision))?;
        let otherwise = self
            .branch(|this| this.bit_array_checks(tree, paths.clone(), bits, id, rest, fallback))?;
        Ok(self.finish(Stmt::If {
            condition,
            then: Box::new(then),
            otherwise: Box::new(otherwise),
        }))
    }

    /// Bind the variables the guard uses, evaluate it, then run the clause or
    /// carry on with the rest of the tree.
    fn guard_decision(
        &mut self,
        tree: &mut Tree<'_>,
        mut paths: Paths,
        clause_index: usize,
        if_true: &Body,
        if_false: &Decision,
    ) -> Result<Stmt> {
        let TreeKind::Case { clauses, .. } = &tree.kind else {
            unreachable!("guard in a let decision tree")
        };
        let guard = clause(clauses, clause_index)
            .guard
            .as_ref()
            .expect("guarded clause has a guard");
        let referenced = guard.referenced_variables();

        let scope = self.ctx().scope.clone();
        let mut condition = Ok(None);
        for (name, value) in &if_true.bindings {
            if referenced.contains(name) {
                match self.bound_value(&mut paths, value, tree.location) {
                    Ok(var) => self.ctx().bind(name, var),
                    Err(error) => condition = Err(error),
                }
            }
        }
        if condition.is_ok() {
            condition = self.guard(guard).map(Some);
        }
        self.ctx().scope = scope;
        let condition = condition?.expect("guard condition");

        let then = self.branch(|this| this.run(tree, &mut paths.clone(), if_true))?;
        let otherwise = self.branch(|this| this.decision(tree, paths.clone(), if_false))?;
        Ok(self.finish(Stmt::If {
            condition,
            then: Box::new(then),
            otherwise: Box::new(otherwise),
        }))
    }

    /// The value of a clause guard expression.
    fn guard(&mut self, guard: &TypedClauseGuard) -> Result<Var> {
        let op = match guard {
            ClauseGuard::GtInt { .. } => Some(PrimOp::IntGt),
            ClauseGuard::GtEqInt { .. } => Some(PrimOp::IntGtEq),
            ClauseGuard::LtInt { .. } => Some(PrimOp::IntLt),
            ClauseGuard::LtEqInt { .. } => Some(PrimOp::IntLtEq),
            ClauseGuard::GtFloat { .. } => Some(PrimOp::FloatGt),
            ClauseGuard::GtEqFloat { .. } => Some(PrimOp::FloatGtEq),
            ClauseGuard::LtFloat { .. } => Some(PrimOp::FloatLt),
            ClauseGuard::LtEqFloat { .. } => Some(PrimOp::FloatLtEq),
            ClauseGuard::AddInt { .. } => Some(PrimOp::IntAdd),
            ClauseGuard::AddFloat { .. } => Some(PrimOp::FloatAdd),
            ClauseGuard::SubInt { .. } => Some(PrimOp::IntSub),
            ClauseGuard::SubFloat { .. } => Some(PrimOp::FloatSub),
            ClauseGuard::MultInt { .. } => Some(PrimOp::IntMul),
            ClauseGuard::MultFloat { .. } => Some(PrimOp::FloatMul),
            ClauseGuard::DivInt { .. } => Some(PrimOp::IntDiv),
            ClauseGuard::DivFloat { .. } => Some(PrimOp::FloatDiv),
            ClauseGuard::RemainderInt { .. } => Some(PrimOp::IntRem),
            _ => None,
        };
        if let Some(op) = op {
            let (left, right) = guard_operands(guard);
            let left = self.guard(left)?;
            let right = self.guard(right)?;
            return Ok(self.prim(op, vec![left, right]));
        }

        match guard {
            ClauseGuard::Block { value, .. } => self.guard(value),
            ClauseGuard::Equals { left, right, .. }
            | ClauseGuard::NotEquals { left, right, .. } => {
                let left_var = self.guard(left)?;
                let right_var = self.guard(right)?;
                let equal = self.equal(&left.type_(), vec![left_var, right_var]);
                if let ClauseGuard::NotEquals { .. } = guard {
                    Ok(self.prim(PrimOp::BoolNot, vec![equal]))
                } else {
                    Ok(equal)
                }
            }
            ClauseGuard::And { left, right, .. } | ClauseGuard::Or { left, right, .. } => {
                let is_and = matches!(guard, ClauseGuard::And { .. });
                let left = self.guard(left)?;
                self.join_value(Repr::Immediate, |this, cont| {
                    let statement = this.bool_branch(
                        left,
                        is_and,
                        |this, cont| {
                            let right = this.guard(right)?;
                            Ok(this.ret(right, cont))
                        },
                        cont,
                    )?;
                    Ok(this.finish(statement))
                })
            }
            ClauseGuard::Not { expression, .. } => {
                let value = self.guard(expression)?;
                Ok(self.prim(PrimOp::BoolNot, vec![value]))
            }
            ClauseGuard::Var { name, .. } => Ok(self.lookup(name)),
            ClauseGuard::TupleIndex {
                index,
                type_,
                tuple,
                ..
            } => {
                let object = self.guard(tuple)?;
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
            ClauseGuard::FieldAccess {
                index,
                type_,
                container,
                label_location,
                ..
            } => {
                let Some(index) = index else {
                    return Err(Error::Unsupported {
                        feature: "guard field access without a known index".into(),
                        location: *label_location,
                    });
                };
                let object = self.guard(container)?;
                let layout = self.record_layout(&container.type_(), *index);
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
            ClauseGuard::ModuleSelect {
                label,
                module_name,
                literal,
                ..
            } => self.module_constant_ref(module_name, label, literal),
            ClauseGuard::Constant(constant) => self.constant_expr(constant),
            _ => unreachable!("binary operator guards are handled above"),
        }
    }
}

fn guard_operands(guard: &TypedClauseGuard) -> (&TypedClauseGuard, &TypedClauseGuard) {
    match guard {
        ClauseGuard::GtInt { left, right, .. }
        | ClauseGuard::GtEqInt { left, right, .. }
        | ClauseGuard::LtInt { left, right, .. }
        | ClauseGuard::LtEqInt { left, right, .. }
        | ClauseGuard::GtFloat { left, right, .. }
        | ClauseGuard::GtEqFloat { left, right, .. }
        | ClauseGuard::LtFloat { left, right, .. }
        | ClauseGuard::LtEqFloat { left, right, .. }
        | ClauseGuard::AddInt { left, right, .. }
        | ClauseGuard::AddFloat { left, right, .. }
        | ClauseGuard::SubInt { left, right, .. }
        | ClauseGuard::SubFloat { left, right, .. }
        | ClauseGuard::MultInt { left, right, .. }
        | ClauseGuard::MultFloat { left, right, .. }
        | ClauseGuard::DivInt { left, right, .. }
        | ClauseGuard::DivFloat { left, right, .. }
        | ClauseGuard::RemainderInt { left, right, .. } => (left, right),
        _ => unreachable!("not a binary operator guard"),
    }
}

fn clause(clauses: &[TypedClause], index: usize) -> &TypedClause {
    clauses.get(index).expect("clause index")
}
