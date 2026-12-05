//! Reference counting: inserts `Dup`/`Drop` so every counted variable is
//! consumed exactly once (owned calling convention).
//!
//! This is the "precise" reference counting of Perceus (Reinking et al.,
//! PLDI 2021) without reuse, with join points handled like Lean's
//! `ExplicitRC` (Ullrich and de Moura, IFL 2019).
//!
//! Every counted variable (`Repr` other than `Immediate`) in scope is *owned*:
//! the code after its definition must consume it exactly once on every path
//! that does not panic. The pass works bottom up: the rewrite of a statement
//! assumes it owns exactly the statement's counted free variables, and the
//! enclosing statement drops whatever else it owns at the start of the child
//! ("as early as possible"):
//!
//! - `let x = e`: an operand that `e` consumes is dupped once for each extra
//!   use (used again later, or several times in `e`). Owned variables dead
//!   after `e` (operands `e` only borrows, or `x` itself when unused) are
//!   dropped at the start of the body. A `Field` result is borrowed from its
//!   object, so it is dupped right after the `let` when it is used (and left
//!   alone when it is not).
//! - Branches drop, first thing, the owned variables they do not use.
//! - A join point's body owns its parameters and its free variables: at a
//!   `Jump` the live variables are exactly the arguments and the join's free
//!   variables, so everything else is dropped before the jump.
//! - A path ending in `Panic` needs no drops: the program exits.
//!
//! Drops are only ever placed at the start of a statement, so in
//! `let x = call f(..); return x` nothing comes between the call and the
//! return and tail calls stay tail calls.

use super::nir::{Expr, Function, JoinId, Module, ObjectLayout, Stmt, Symbol, Var, with_stack};
use std::collections::{BTreeSet, HashMap};

/// A set of counted variables, ordered so the output is deterministic.
pub type VarSet = BTreeSet<Var>;

pub fn module(mut module: Module) -> Module {
    let signatures = signatures(&module);
    for function in &mut module.functions {
        function_rc(function, &signatures);
    }
    module
}

/// Which parameters each function of `module` borrows, for those that
/// borrow any (see [`Function::borrowed`]); other callees own them all.
pub fn signatures(module: &Module) -> HashMap<Symbol, Vec<bool>> {
    module
        .functions
        .iter()
        .filter(|function| !function.borrowed.is_empty())
        .map(|function| {
            let borrowed = function
                .params
                .iter()
                .map(|param| function.borrowed.contains(param))
                .collect();
            (function.symbol.clone(), borrowed)
        })
        .collect()
}

/// The variables `function` does not own: its borrowed parameters and the
/// results of reading fields of them (transitively). They stay valid for the
/// whole call, are never dropped, and are dupped where they are consumed.
pub fn borrowed_vars(function: &Function) -> VarSet {
    fn collect(function: &Function, stmt: &Stmt, borrowed: &mut VarSet) {
        with_stack(|| collect_unguarded(function, stmt, borrowed))
    }
    fn collect_unguarded(function: &Function, mut stmt: &Stmt, borrowed: &mut VarSet) {
        loop {
            match stmt {
                Stmt::Let { var, expr, body } => {
                    if let Expr::Field { object, .. } = expr
                        && borrowed.contains(object)
                        && function.repr(*var).is_counted()
                    {
                        let _ = borrowed.insert(*var);
                    }
                    stmt = body;
                }
                Stmt::Dup { body, .. } | Stmt::Drop { body, .. } => stmt = body,
                Stmt::Switch { cases, default, .. } => {
                    for (_, case) in cases {
                        collect(function, case, borrowed);
                    }
                    stmt = default;
                }
                Stmt::If {
                    then, otherwise, ..
                } => {
                    collect(function, then, borrowed);
                    stmt = otherwise;
                }
                Stmt::Join { body, rest, .. } => {
                    collect(function, body, borrowed);
                    stmt = rest;
                }
                Stmt::Return(_) | Stmt::Jump { .. } | Stmt::Panic { .. } => return,
            }
        }
    }
    let mut borrowed: VarSet = function.borrowed.iter().copied().collect();
    if !borrowed.is_empty() {
        collect(function, &function.body, &mut borrowed);
    }
    borrowed
}

/// The consumed and the borrowed operands of `let x = expr` (`x` counted or
/// not), given the borrowing functions' `signatures`: a call passes the
/// arguments of borrowed parameters without consuming them.
pub fn let_operands(
    expr: &Expr,
    result_counted: bool,
    signatures: &HashMap<Symbol, Vec<bool>>,
) -> (Vec<Var>, Vec<Var>) {
    if let Expr::Call { symbol, args } = expr
        && let Some(signature) = signatures.get(symbol)
    {
        let (borrowed, consumed): (Vec<_>, Vec<_>) = args
            .iter()
            .enumerate()
            .partition(|(index, _)| signature.get(*index) == Some(&true));
        let vars = |args: Vec<(usize, &Var)>| args.into_iter().map(|(_, var)| *var).collect();
        return (vars(consumed), vars(borrowed));
    }
    match Operands::of_let(expr, result_counted) {
        Operands::Consumed(vars) => (vars, vec![]),
        Operands::Borrowed(vars) => (vec![], vars),
    }
}

fn function_rc(function: &mut Function, signatures: &HashMap<Symbol, Vec<bool>>) {
    let joins = join_free_vars(function);
    let borrowed = borrowed_vars(function);
    let body = std::mem::replace(&mut function.body, Stmt::Return(Var(0)));
    let rc = Rc {
        function: &*function,
        joins,
        borrowed,
        signatures,
    };
    let params: VarSet = function
        .params
        .iter()
        .copied()
        .filter(|param| rc.counted(*param))
        .collect();
    let (body, used, panics) = rc.stmt(body);
    let body = rc.drop_unused(&params, &used, body, panics);
    function.body = keep_reset_fields(body);
}

/// Drop specialization for `reset` (Lean's `ExpandResetReuse`): `rc` dups
/// the fields read from an object before its `reset`, and a unique object's
/// reset then drops them again. When a field's result is dupped right after
/// its read and not used before the reset, the dup is removed and the reset
/// keeps the field instead (see [`Expr::Reset`]): no count changes when the
/// object is unique.
fn keep_reset_fields(body: Stmt) -> Stmt {
    let mut kept = HashMap::new();
    collect_kept(&body, &mut Vec::new(), &mut kept);
    if kept.is_empty() {
        return body;
    }
    let undupped: VarSet = kept
        .values()
        .flat_map(|fields: &Vec<(u32, Var)>| fields.iter().map(|(_, var)| *var))
        .collect();
    apply_kept(body, &mut kept, &undupped)
}

/// A field read and dupped, not used since: (result, object, index).
type Candidate = (Var, Var, u32);

/// Finds, for each `reset` (by its result), the fields it can keep.
fn collect_kept(
    stmt: &Stmt,
    candidates: &mut Vec<Candidate>,
    kept: &mut HashMap<Var, Vec<(u32, Var)>>,
) {
    with_stack(|| collect_kept_unguarded(stmt, candidates, kept))
}

fn collect_kept_unguarded(
    mut stmt: &Stmt,
    candidates: &mut Vec<Candidate>,
    kept: &mut HashMap<Var, Vec<(u32, Var)>>,
) {
    let unused = |candidates: &mut Vec<Candidate>, used: &[Var]| {
        candidates.retain(|(field, _, _)| !used.contains(field));
    };
    loop {
        match stmt {
            Stmt::Let {
                var,
                expr:
                    Expr::Field {
                        object,
                        index,
                        layout: layout @ ObjectLayout::Fields { .. },
                    },
                body,
            } if *index < 64
                // A raw field is not counted (and its read not dupped).
                && !layout.is_raw(*index)
                && matches!(&**body, Stmt::Dup { var: dupped, .. } if dupped == var) =>
            {
                unused(candidates, &[*object]);
                candidates.push((*var, *object, *index));
                let Stmt::Dup { body, .. } = &**body else {
                    unreachable!("matched above")
                };
                stmt = body;
            }
            Stmt::Let {
                var,
                expr: Expr::Reset { object, .. },
                body,
            } => {
                // One variable per field: the field has one reference to give.
                let mut fields: Vec<(u32, Var)> = vec![];
                for (field, from, index) in candidates.iter() {
                    if from == object && !fields.iter().any(|(taken, _)| taken == index) {
                        fields.push((*index, *field));
                    }
                }
                candidates.retain(|(_, from, _)| from != object);
                if !fields.is_empty() {
                    let _ = kept.insert(*var, fields);
                }
                unused(candidates, &[*object]);
                stmt = body;
            }
            Stmt::Let { expr, body, .. } => {
                unused(candidates, Operands::of(expr).vars());
                stmt = body;
            }
            Stmt::Dup { var, body } | Stmt::Drop { var, body } => {
                unused(candidates, &[*var]);
                stmt = body;
            }
            Stmt::Switch { cases, default, .. } => {
                for (_, case) in cases {
                    collect_kept(case, &mut Vec::new(), kept);
                }
                collect_kept(default, &mut Vec::new(), kept);
                return;
            }
            Stmt::If {
                then, otherwise, ..
            } => {
                collect_kept(then, &mut Vec::new(), kept);
                collect_kept(otherwise, &mut Vec::new(), kept);
                return;
            }
            Stmt::Join { body, rest, .. } => {
                collect_kept(body, &mut Vec::new(), kept);
                collect_kept(rest, &mut Vec::new(), kept);
                return;
            }
            Stmt::Return(_) | Stmt::Jump { .. } | Stmt::Panic { .. } => return,
        }
    }
}

/// Removes the dups of `undupped` fields right after their reads, and sets
/// the kept fields of resets.
fn apply_kept(stmt: Stmt, kept: &mut HashMap<Var, Vec<(u32, Var)>>, undupped: &VarSet) -> Stmt {
    with_stack(|| apply_kept_unguarded(stmt, kept, undupped))
}

fn apply_kept_unguarded(
    stmt: Stmt,
    kept: &mut HashMap<Var, Vec<(u32, Var)>>,
    undupped: &VarSet,
) -> Stmt {
    let boxed = |stmt: Stmt, kept: &mut HashMap<_, _>| Box::new(apply_kept(stmt, kept, undupped));
    match stmt {
        Stmt::Let {
            var,
            expr: expr @ Expr::Field { .. },
            body,
        } if undupped.contains(&var) => {
            let Stmt::Dup { var: dupped, body } = *body else {
                unreachable!("a kept field is dupped right after its read")
            };
            debug_assert_eq!(dupped, var);
            Stmt::Let {
                var,
                expr,
                body: boxed(*body, kept),
            }
        }
        Stmt::Let {
            var,
            expr: Expr::Reset { object, .. },
            body,
        } => Stmt::Let {
            var,
            expr: Expr::Reset {
                object,
                kept: kept.remove(&var).unwrap_or_default(),
            },
            body: boxed(*body, kept),
        },
        Stmt::Let { var, expr, body } => Stmt::Let {
            var,
            expr,
            body: boxed(*body, kept),
        },
        Stmt::Dup { var, body } => Stmt::Dup {
            var,
            body: boxed(*body, kept),
        },
        Stmt::Drop { var, body } => Stmt::Drop {
            var,
            body: boxed(*body, kept),
        },
        Stmt::Switch {
            value,
            on,
            cases,
            default,
        } => Stmt::Switch {
            value,
            on,
            cases: cases
                .into_iter()
                .map(|(key, case)| (key, apply_kept(case, kept, undupped)))
                .collect(),
            default: boxed(*default, kept),
        },
        Stmt::If {
            condition,
            then,
            otherwise,
        } => Stmt::If {
            condition,
            then: boxed(*then, kept),
            otherwise: boxed(*otherwise, kept),
        },
        Stmt::Join {
            id,
            params,
            body,
            rest,
        } => Stmt::Join {
            id,
            params,
            body: boxed(*body, kept),
            rest: boxed(*rest, kept),
        },
        Stmt::Return(_) | Stmt::Jump { .. } | Stmt::Panic { .. } => stmt,
    }
}

struct Rc<'a> {
    function: &'a Function,
    /// The counted free variables of each join point's body, minus its
    /// parameters: what a jump to it hands over.
    joins: HashMap<JoinId, VarSet>,
    /// See [`borrowed_vars`].
    borrowed: VarSet,
    signatures: &'a HashMap<Symbol, Vec<bool>>,
}

impl Rc<'_> {
    /// Whether `var` is counted and owned: borrowed variables are not.
    fn counted(&self, var: Var) -> bool {
        self.function.repr(var).is_counted() && !self.borrowed.contains(&var)
    }

    /// `stmt` with a dup before it of each borrowed variable in `consumed`,
    /// once per occurrence: a borrowed variable that is consumed needs a
    /// reference of its own.
    fn dup_borrowed(&self, consumed: &[Var], mut stmt: Stmt) -> Stmt {
        for var in consumed.iter().rev() {
            if self.borrowed.contains(var) {
                stmt = Stmt::Dup {
                    var: *var,
                    body: Box::new(stmt),
                };
            }
        }
        stmt
    }

    /// The rewritten statement, its counted free variables (which the
    /// rewritten statement owns and consumes), and whether every path through
    /// it ends in a `Panic` (conservatively: a jump counts as not panicking).
    fn stmt(&self, stmt: Stmt) -> (Stmt, VarSet, bool) {
        with_stack(|| self.stmt_unguarded(stmt))
    }

    fn stmt_unguarded(&self, stmt: Stmt) -> (Stmt, VarSet, bool) {
        match stmt {
            Stmt::Let { var, expr, body } => self.let_(var, expr, *body),

            Stmt::Return(var) => {
                let free = self.counted_set([var]);
                (self.dup_borrowed(&[var], Stmt::Return(var)), free, false)
            }

            Stmt::Switch {
                value,
                on,
                cases,
                default,
            } => {
                let cases: Vec<_> = cases
                    .into_iter()
                    .map(|(key, case)| (key, self.stmt(case)))
                    .collect();
                let default = self.stmt(*default);
                let mut free = self.counted_set([value]);
                for (_, (_, used, _)) in &cases {
                    free.extend(used.iter().copied());
                }
                free.extend(default.1.iter().copied());
                let panics = default.2 && cases.iter().all(|(_, (_, _, panics))| *panics);
                let cases = cases
                    .into_iter()
                    .map(|(key, (case, used, panics))| {
                        (key, self.drop_unused(&free, &used, case, panics))
                    })
                    .collect();
                let default = Box::new(self.drop_unused(&free, &default.1, default.0, default.2));
                let stmt = Stmt::Switch {
                    value,
                    on,
                    cases,
                    default,
                };
                (stmt, free, panics)
            }

            Stmt::If {
                condition,
                then,
                otherwise,
            } => {
                let (then, then_used, then_panics) = self.stmt(*then);
                let (otherwise, otherwise_used, otherwise_panics) = self.stmt(*otherwise);
                let mut free = self.counted_set([condition]);
                free.extend(then_used.iter().copied());
                free.extend(otherwise_used.iter().copied());
                let then = self.drop_unused(&free, &then_used, then, then_panics);
                let otherwise =
                    self.drop_unused(&free, &otherwise_used, otherwise, otherwise_panics);
                let stmt = Stmt::If {
                    condition,
                    then: Box::new(then),
                    otherwise: Box::new(otherwise),
                };
                (stmt, free, then_panics && otherwise_panics)
            }

            Stmt::Join {
                id,
                params,
                body,
                rest,
            } => {
                let (body, body_used, body_panics) = self.stmt(*body);
                let mut owned = self.handed_over(id);
                owned.extend(params.iter().copied().filter(|var| self.counted(*var)));
                debug_assert!(body_used.is_subset(&owned));
                let body = self.drop_unused(&owned, &body_used, body, body_panics);
                let (rest, free, panics) = self.stmt(*rest);
                let stmt = Stmt::Join {
                    id,
                    params,
                    body: Box::new(body),
                    rest: Box::new(rest),
                };
                (stmt, free, panics)
            }

            Stmt::Jump { id, args } => {
                let handed_over = self.handed_over(id);
                let consumed = self.counted_vec(&args);
                let mut free = handed_over.clone();
                free.extend(consumed.iter().copied());
                let jump = self.dup_borrowed(
                    &args,
                    Stmt::Jump {
                        id,
                        args: args.clone(),
                    },
                );
                let stmt = self.dup_consumed(&consumed, &handed_over, jump);
                (stmt, free, false)
            }

            Stmt::Panic {
                kind,
                message,
                function,
                line,
            } => {
                let free = self.counted_set(message);
                let stmt = Stmt::Panic {
                    kind,
                    message,
                    function,
                    line,
                };
                (stmt, free, true)
            }

            Stmt::Dup { .. } | Stmt::Drop { .. } => panic!(
                "rc: function {} already has reference counting",
                self.function.symbol
            ),
        }
    }

    fn let_(&self, var: Var, expr: Expr, body: Stmt) -> (Stmt, VarSet, bool) {
        let (body, body_used, panics) = self.stmt(body);
        let field = matches!(expr, Expr::Field { .. });
        let var_counted = self.counted(var);
        let (all_consumed, borrowed) = let_operands(&expr, var_counted, self.signatures);
        let consumed = self.counted_vec(&all_consumed);
        let borrowed = self.counted_vec(&borrowed);

        let mut free = body_used.clone();
        let _ = free.remove(&var);
        free.extend(consumed.iter().copied());
        free.extend(borrowed.iter().copied());

        // What the body owns: everything not consumed by `expr`, the
        // consumed variables it uses again (dupped below), and the result.
        let mut body_owned: VarSet = free
            .iter()
            .copied()
            .filter(|v| !consumed.contains(v) || body_used.contains(v))
            .collect();
        let dup_result = field && var_counted && body_used.contains(&var);
        if var_counted && (!field || dup_result) {
            let _ = body_owned.insert(var);
        }

        let mut body = self.drop_unused(&body_owned, &body_used, body, panics);
        if dup_result {
            body = Stmt::Dup {
                var,
                body: Box::new(body),
            };
        }
        let stmt = Stmt::Let {
            var,
            expr,
            body: Box::new(body),
        };
        let stmt = self.dup_borrowed(&all_consumed, stmt);
        (self.dup_consumed(&consumed, &body_used, stmt), free, panics)
    }

    /// Dups each consumed variable once per extra use: once per repeated
    /// occurrence in `consumed`, and once more if `live_after` holds it.
    fn dup_consumed(&self, consumed: &[Var], live_after: &VarSet, mut stmt: Stmt) -> Stmt {
        let distinct: VarSet = consumed.iter().copied().collect();
        for var in distinct.into_iter().rev() {
            let uses = consumed.iter().filter(|v| **v == var).count();
            let dups = uses - 1 + usize::from(live_after.contains(&var));
            for _ in 0..dups {
                stmt = Stmt::Dup {
                    var,
                    body: Box::new(stmt),
                };
            }
        }
        stmt
    }

    /// Drops the owned variables `stmt` does not use at its start, unless
    /// `stmt` always panics (`panics`).
    fn drop_unused(&self, owned: &VarSet, used: &VarSet, mut stmt: Stmt, panics: bool) -> Stmt {
        if panics {
            return stmt;
        }
        let unused: Vec<Var> = owned.difference(used).copied().collect();
        for var in unused.into_iter().rev() {
            stmt = Stmt::Drop {
                var,
                body: Box::new(stmt),
            };
        }
        stmt
    }

    /// What a jump to `id` hands over besides its arguments.
    fn handed_over(&self, id: JoinId) -> VarSet {
        self.joins.get(&id).cloned().unwrap_or_default()
    }

    fn counted_set(&self, vars: impl IntoIterator<Item = Var>) -> VarSet {
        vars.into_iter().filter(|var| self.counted(*var)).collect()
    }

    fn counted_vec(&self, vars: &[Var]) -> Vec<Var> {
        vars.iter()
            .copied()
            .filter(|var| self.counted(*var))
            .collect()
    }
}

/// The variables an expression reads, and whether it consumes them.
#[derive(Debug)]
pub enum Operands {
    Consumed(Vec<Var>),
    Borrowed(Vec<Var>),
}

impl Operands {
    pub fn of(expr: &Expr) -> Operands {
        match expr {
            Expr::Int(_)
            | Expr::BigInt(_)
            | Expr::Float(_)
            | Expr::String(_)
            | Expr::Nullary { .. }
            | Expr::Constant(_)
            | Expr::FunctionRef { .. } => Operands::Consumed(vec![]),
            Expr::Var(var) => Operands::Consumed(vec![*var]),
            Expr::Call { args, .. } => Operands::Consumed(args.clone()),
            Expr::CallClosure { closure, args } => Operands::Consumed(
                std::iter::once(*closure)
                    .chain(args.iter().copied())
                    .collect(),
            ),
            Expr::Construct { fields, .. } => Operands::Consumed(fields.clone()),
            Expr::MakeClosure { captures, .. } => Operands::Consumed(captures.clone()),
            Expr::Reset { object, .. } => Operands::Consumed(vec![*object]),
            Expr::Reuse { token, fields, .. } => Operands::Consumed(
                std::iter::once(*token)
                    .chain(fields.iter().copied())
                    .collect(),
            ),
            Expr::CallExternal { args, .. } | Expr::Prim { args, .. } => {
                Operands::Borrowed(args.clone())
            }
            Expr::Field { object, .. } => Operands::Borrowed(vec![*object]),
            Expr::Inspect { value, .. } => Operands::Borrowed(vec![*value]),
            Expr::BitArray(op) => Operands::Borrowed(op.operands()),
        }
    }

    /// The operands of `let x = expr`. `let x = y` moves `y` into `x`,
    /// unless `x` is not counted: then nothing owns the word and `y` is only
    /// read.
    pub fn of_let(expr: &Expr, result_counted: bool) -> Operands {
        match (expr, Operands::of(expr)) {
            (Expr::Var(_), Operands::Consumed(vars)) if !result_counted => Operands::Borrowed(vars),
            (_, operands) => operands,
        }
    }

    pub fn vars(&self) -> &[Var] {
        match self {
            Operands::Consumed(vars) | Operands::Borrowed(vars) => vars,
        }
    }
}

/// The counted free variables of every join point's body, minus its
/// parameters. A jump to a join point uses its arguments and these variables
/// (the body consumes them), so the sets of join points that jump to each
/// other depend on each other: they are computed to a fixpoint.
///
/// `Dup` and `Drop` count as uses, so this works before and after `rc`.
pub fn join_free_vars(function: &Function) -> HashMap<JoinId, VarSet> {
    let borrowed = borrowed_vars(function);
    let mut joins = HashMap::new();
    loop {
        let mut changed = false;
        let _ = free_vars(
            function,
            &borrowed,
            &function.body,
            &mut joins,
            &mut changed,
        );
        if !changed {
            return joins;
        }
    }
}

fn free_vars(
    function: &Function,
    borrowed: &VarSet,
    stmt: &Stmt,
    joins: &mut HashMap<JoinId, VarSet>,
    changed: &mut bool,
) -> VarSet {
    with_stack(|| free_vars_unguarded(function, borrowed, stmt, joins, changed))
}

fn free_vars_unguarded(
    function: &Function,
    borrowed: &VarSet,
    stmt: &Stmt,
    joins: &mut HashMap<JoinId, VarSet>,
    changed: &mut bool,
) -> VarSet {
    // Borrowed variables are not handed over: they are valid everywhere.
    let counted = |var: &Var| {
        !borrowed.contains(var)
            && function
                .vars
                .get(var.0 as usize)
                .is_some_and(|info| info.repr.is_counted())
    };
    match stmt {
        Stmt::Let { var, expr, body } => {
            let mut free = free_vars(function, borrowed, body, joins, changed);
            let _ = free.remove(var);
            free.extend(Operands::of(expr).vars().iter().filter(|v| counted(v)));
            free
        }
        Stmt::Return(var) => std::iter::once(*var).filter(counted).collect(),
        Stmt::Switch {
            value,
            cases,
            default,
            ..
        } => {
            let mut free = free_vars(function, borrowed, default, joins, changed);
            for (_, case) in cases {
                free.extend(free_vars(function, borrowed, case, joins, changed));
            }
            free.extend(std::iter::once(*value).filter(counted));
            free
        }
        Stmt::If {
            condition,
            then,
            otherwise,
        } => {
            let mut free = free_vars(function, borrowed, then, joins, changed);
            free.extend(free_vars(function, borrowed, otherwise, joins, changed));
            free.extend(std::iter::once(*condition).filter(counted));
            free
        }
        Stmt::Join {
            id,
            params,
            body,
            rest,
        } => {
            let mut body_free = free_vars(function, borrowed, body, joins, changed);
            for param in params {
                let _ = body_free.remove(param);
            }
            let known = joins.entry(*id).or_default();
            if *known != body_free {
                *known = body_free;
                *changed = true;
            }
            free_vars(function, borrowed, rest, joins, changed)
        }
        Stmt::Jump { id, args } => {
            let mut free = joins.get(id).cloned().unwrap_or_default();
            free.extend(args.iter().filter(|v| counted(v)));
            free
        }
        Stmt::Dup { var, body } | Stmt::Drop { var, body } => {
            let mut free = free_vars(function, borrowed, body, joins, changed);
            free.extend(std::iter::once(*var).filter(counted));
            free
        }
        Stmt::Panic { message, .. } => message.iter().copied().filter(counted).collect(),
    }
}
