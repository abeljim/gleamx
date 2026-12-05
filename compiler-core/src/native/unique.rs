//! Unique-argument variants (after `rc`): resets of objects known to be
//! unique skip their run-time check, in functions and in copies of them
//! specialised for unique arguments.
//!
//! A variable is *unique* at a point when its object has exactly one
//! reference (or it is an immediate): it was just allocated (`Construct`,
//! `Reuse`, `MakeClosure`), returned by a call known to return unique
//! values, or is a parameter the function is specialised for; and since
//! then nothing dupped it or passed it where it could be dupped (a borrowed
//! parameter, an external, a primitive). Field reads, switches and
//! inspection leave it unique. A `Reset` of a unique variable is marked
//! `unique` (see [`Expr::Reset`]): it drops the fields without checking the
//! count, and the reuse of its token skips the check for `Nil`.
//!
//! A call passing unique arguments to owned parameters of a function of the
//! module that can use them (resetting them, or passing them on to such a
//! parameter) calls a variant of the function, `f$unique<mask>` (the mask
//! of those parameters), a copy where they are unique. So a loop that
//! rebuilds its state (`loop(State(..state, n: state.n + 1))`) runs in the
//! variant after its first iteration, resetting the state unchecked.
//!
//! Elements read from a unique object are not known to be unique (they may
//! be shared with other objects), so a traversal of a list only benefits on
//! its first cell.

use super::nir::{Expr, Function, JoinId, Linkage, Module, Stmt, Symbol, Var, with_stack};
use super::rc::{Signatures, let_operands, signatures};
use std::collections::{BTreeMap, HashMap, HashSet};

/// A set of parameters, by index (the first 64 only).
type Mask = u64;

/// The most variants of one function (besides the function itself).
const MAX_VARIANTS: usize = 8;

pub fn module(mut module: Module) -> Module {
    let signatures = signatures(&module);
    let index: HashMap<Symbol, usize> = module
        .functions
        .iter()
        .enumerate()
        .map(|(i, function)| (function.symbol.clone(), i))
        .collect();
    let context = Context {
        functions: &module.functions,
        index: &index,
        signatures: &signatures,
    };
    let useful = useful_params(&context);
    let variants = variants(&context, &useful);

    let mut functions = Vec::with_capacity(module.functions.len());
    for (i, function) in std::mem::take(&mut module.functions)
        .into_iter()
        .enumerate()
    {
        let original = variants.get(&(i, 0)).cloned().unwrap_or_default();
        let mut copies = vec![];
        for ((_, mask), decisions) in variants.range((i, 1)..=(i, Mask::MAX)) {
            let mut copy = function.clone();
            copy.symbol = variant_symbol(&function.symbol, *mask);
            copy.linkage = Linkage::Private;
            let body = std::mem::replace(&mut copy.body, Stmt::Return(Var(0)));
            copy.body = apply(body, decisions);
            copies.push(copy);
        }
        let mut function = function;
        let body = std::mem::replace(&mut function.body, Stmt::Return(Var(0)));
        function.body = apply(body, &original);
        functions.push(function);
        functions.extend(copies);
    }
    module.functions = functions;
    module
}

fn variant_symbol(symbol: &Symbol, mask: Mask) -> Symbol {
    ecow::eco_format!("{symbol}$unique{mask}")
}

struct Context<'a> {
    functions: &'a [Function],
    index: &'a HashMap<Symbol, usize>,
    signatures: &'a Signatures,
}

/// For each function, the owned parameters whose uniqueness it can use (it
/// resets them unchecked, or passes them still unique to such parameters),
/// if it is a loop carrying their uniqueness (it calls itself with a unique
/// value for them) or does not call itself. A variant of a recursive
/// function that only knows its first argument unique (a traversal of a
/// unique list: the rest of the list is not known unique) would save one
/// check, but be a copy of the function, which costs more (functions with
/// two callers are inlined less). Computed to a fixpoint, with call
/// results never unique (an underestimate, which only means fewer
/// variants).
fn useful_params(context: &Context<'_>) -> Vec<Mask> {
    let mut useful = vec![0; context.functions.len()];
    loop {
        let mut changed = false;
        for (i, function) in context.functions.iter().enumerate() {
            let mut plain = None;
            for index in owned_params(context, function) {
                let bit = 1 << index;
                if useful.get(i).is_some_and(|useful| useful & bit != 0) {
                    continue;
                }
                let plain =
                    plain.get_or_insert_with(|| Analysis::run(context, function, 0, &useful, None));
                let decisions = Analysis::run(context, function, bit, &useful, None);
                let uses = decisions.resets != plain.resets || decisions.calls != plain.calls;
                if uses
                    && (!decisions.recursive || decisions.carried & bit != 0)
                    && let Some(useful) = useful.get_mut(i)
                {
                    *useful |= bit;
                    changed = true;
                }
            }
        }
        if !changed {
            return useful;
        }
    }
}

/// The indices of the parameters of `function` it owns (among the first
/// 64), counted.
fn owned_params(context: &Context<'_>, function: &Function) -> Vec<u32> {
    let signature = context.signatures.get(&function.symbol);
    function
        .params
        .iter()
        .enumerate()
        .take(64)
        .filter(|(index, param)| {
            function.repr(**param).is_counted()
                && !signature.is_some_and(|signature| signature.borrows(*index))
        })
        .map(|(index, _)| index as u32)
        .collect()
}

/// The variants (function index, mask) reachable from the functions (mask
/// 0), with their decisions, to a fixpoint: a variant first assumes its
/// callees' variants return unique values, until analysed.
fn variants(context: &Context<'_>, useful: &[Mask]) -> BTreeMap<(usize, Mask), Decisions> {
    let mut variants: BTreeMap<(usize, Mask), Decisions> = (0..context.functions.len())
        .map(|i| ((i, 0), Decisions::default()))
        .collect();
    loop {
        let mut changed = false;
        let keys: Vec<(usize, Mask)> = variants.keys().copied().collect();
        for (i, mask) in keys {
            let (Some(function), Some(old)) = (context.functions.get(i), variants.get(&(i, mask)))
            else {
                continue;
            };
            let returns: Returns = variants
                .iter()
                .map(|(key, decisions)| (*key, decisions.returns_unique))
                .collect();
            let mut decisions = Analysis::run(context, function, mask, useful, Some(&returns));
            // Only ever from unique to not, so that this terminates.
            decisions.returns_unique &= old.returns_unique;
            if *old != decisions {
                changed |=
                    old.returns_unique != decisions.returns_unique || old.calls != decisions.calls;
                for callee in decisions.callees(context) {
                    if let std::collections::btree_map::Entry::Vacant(entry) =
                        variants.entry(callee)
                    {
                        let _ = entry.insert(Decisions::default());
                        changed = true;
                    }
                }
                let _ = variants.insert((i, mask), decisions);
            }
        }
        if !changed {
            return variants;
        }
    }
}

/// Whether each variant returns unique values.
type Returns = BTreeMap<(usize, Mask), bool>;

/// What a variant does with the uniqueness it knows.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Decisions {
    /// For each reset (by the variable it binds), whether it is unique.
    resets: HashMap<Var, bool>,
    /// For each call to a function of the module (by the variable it
    /// binds), the variant it calls (0: the function itself).
    calls: HashMap<Var, (Symbol, Mask)>,
    /// Whether every return returns a unique value.
    returns_unique: bool,
    /// Whether the function calls itself.
    recursive: bool,
    /// The parameters it passes unique values to when it calls itself.
    carried: Mask,
}

impl Default for Decisions {
    /// Before its analysis: a variant is assumed to return unique values.
    fn default() -> Self {
        Decisions {
            resets: HashMap::new(),
            calls: HashMap::new(),
            returns_unique: true,
            recursive: false,
            carried: 0,
        }
    }
}

impl Decisions {
    /// The variants called (not the functions themselves).
    fn callees(&self, context: &Context<'_>) -> Vec<(usize, Mask)> {
        let mut callees: Vec<(usize, Mask)> = self
            .calls
            .values()
            .filter(|(_, mask)| *mask != 0)
            .filter_map(|(symbol, mask)| context.index.get(symbol).map(|i| (*i, *mask)))
            .collect();
        callees.sort();
        callees.dedup();
        callees
    }
}

/// The unique variables on one path.
type Unique = HashSet<Var>;

struct Analysis<'a> {
    context: &'a Context<'a>,
    function: &'a Function,
    useful: &'a [Mask],
    /// Whether each variant returns unique values; `None` while finding
    /// the useful parameters (call results are never unique then).
    returns: Option<&'a Returns>,
    /// What the jumps to each join point know to be unique (its parameters
    /// and the variables in scope), intersected.
    joins: HashMap<JoinId, Unique>,
    decisions: Decisions,
}

impl<'a> Analysis<'a> {
    fn run(
        context: &'a Context<'a>,
        function: &'a Function,
        mask: Mask,
        useful: &'a [Mask],
        returns: Option<&'a Returns>,
    ) -> Decisions {
        let mut analysis = Analysis {
            context,
            function,
            useful,
            returns,
            joins: HashMap::new(),
            decisions: Decisions::default(),
        };
        let unique = function
            .params
            .iter()
            .enumerate()
            .filter(|(index, _)| *index < 64 && mask & (1 << index) != 0)
            .map(|(_, param)| *param)
            .collect();
        analysis.stmt(&function.body, unique);
        analysis.decisions
    }

    /// Whether `var` is unique: in `unique`, or not counted.
    fn is_unique(&self, unique: &Unique, var: Var) -> bool {
        unique.contains(&var) || !self.function.repr(var).is_counted()
    }

    fn stmt(&mut self, stmt: &Stmt, unique: Unique) {
        with_stack(|| self.stmt_unguarded(stmt, unique))
    }

    fn stmt_unguarded(&mut self, mut stmt: &Stmt, mut unique: Unique) {
        loop {
            match stmt {
                Stmt::Let { var, expr, body } => {
                    self.let_(*var, expr, &mut unique);
                    stmt = body;
                }
                Stmt::Dup { var, body } | Stmt::Drop { var, body } => {
                    let _ = unique.remove(var);
                    stmt = body;
                }
                Stmt::Return(var) => {
                    if !self.is_unique(&unique, *var) {
                        self.decisions.returns_unique = false;
                    }
                    return;
                }
                Stmt::Switch { cases, default, .. } => {
                    for (_, case) in cases {
                        self.stmt(case, unique.clone());
                    }
                    stmt = default;
                }
                Stmt::If {
                    then, otherwise, ..
                } => {
                    self.stmt(then, unique.clone());
                    stmt = otherwise;
                }
                Stmt::Join {
                    id,
                    params: _,
                    body,
                    rest,
                } => {
                    let _ = self.joins.remove(id);
                    self.stmt(rest, unique.clone());
                    // Until the jumps from the body itself (a loop) agree.
                    loop {
                        let entry = self.joins.get(id).cloned().unwrap_or_default();
                        self.stmt(body, entry.clone());
                        if self.joins.get(id).is_none_or(|after| *after == entry) {
                            break;
                        }
                    }
                    return;
                }
                Stmt::Jump { id, args } => {
                    let params = self.join_params(*id);
                    let mut entry: Unique = unique
                        .iter()
                        .copied()
                        .filter(|var| !args.contains(var))
                        .collect();
                    for (param, arg) in params.iter().zip(args) {
                        if self.is_unique(&unique, *arg)
                            && args.iter().filter(|a| *a == arg).count() == 1
                        {
                            let _ = entry.insert(*param);
                        }
                    }
                    let _ = match self.joins.get_mut(id) {
                        Some(known) => {
                            known.retain(|var| entry.contains(var));
                            None
                        }
                        None => self.joins.insert(*id, entry),
                    };
                    return;
                }
                Stmt::Panic { .. } => return,
            }
        }
    }

    /// The parameters of join point `id`.
    fn join_params(&self, id: JoinId) -> Vec<Var> {
        fn find(stmt: &Stmt, id: JoinId) -> Option<Vec<Var>> {
            with_stack(|| find_unguarded(stmt, id))
        }
        fn find_unguarded(mut stmt: &Stmt, id: JoinId) -> Option<Vec<Var>> {
            loop {
                match stmt {
                    Stmt::Let { body, .. } | Stmt::Dup { body, .. } | Stmt::Drop { body, .. } => {
                        stmt = body
                    }
                    Stmt::Switch { cases, default, .. } => {
                        if let Some(params) = cases.iter().find_map(|(_, case)| find(case, id)) {
                            return Some(params);
                        }
                        stmt = default;
                    }
                    Stmt::If {
                        then, otherwise, ..
                    } => {
                        if let Some(params) = find(then, id) {
                            return Some(params);
                        }
                        stmt = otherwise;
                    }
                    Stmt::Join {
                        id: found,
                        params,
                        body,
                        rest,
                    } => {
                        if *found == id {
                            return Some(params.clone());
                        }
                        if let Some(params) = find(body, id) {
                            return Some(params);
                        }
                        stmt = rest;
                    }
                    Stmt::Return(_) | Stmt::Jump { .. } | Stmt::Panic { .. } => return None,
                }
            }
        }
        find(&self.function.body, id).unwrap_or_default()
    }

    fn let_(&mut self, var: Var, expr: &Expr, unique: &mut Unique) {
        let owned = self.function.repr(var).is_counted();
        let (consumed, borrowed) = let_operands(expr, owned, self.context.signatures);
        let mut result_unique = false;
        match expr {
            Expr::Construct { .. } | Expr::Reuse { .. } | Expr::MakeClosure { .. } => {
                result_unique = true
            }
            Expr::Var(other) => result_unique = unique.contains(other),
            Expr::Reset { object, .. } => {
                let _ = self.decisions.resets.insert(var, unique.contains(object));
            }
            Expr::Call { symbol, args } => {
                if *symbol == self.function.symbol {
                    self.decisions.recursive = true;
                    for (index, arg) in args.iter().enumerate().take(64) {
                        if self.is_unique(unique, *arg)
                            && args.iter().filter(|other| *other == arg).count() == 1
                        {
                            self.decisions.carried |= 1 << index;
                        }
                    }
                }
                if let Some(callee) = self.context.index.get(symbol).copied() {
                    let mut mask = self.callee_mask(callee, args, unique);
                    if let Some(returns) = self.returns
                        && mask != 0
                        && !returns.contains_key(&(callee, mask))
                        && returns.range((callee, 1)..=(callee, Mask::MAX)).count() >= MAX_VARIANTS
                    {
                        // Too many variants: the function itself.
                        mask = 0;
                    }
                    let _ = self.decisions.calls.insert(var, (symbol.clone(), mask));
                    result_unique = self.returns.is_some_and(|returns| {
                        returns.get(&(callee, mask)).copied().unwrap_or(true)
                    });
                }
            }
            _ => {}
        }
        // Reads that cannot add a reference keep their operands unique.
        let reads_only = matches!(expr, Expr::Field { .. } | Expr::Inspect { .. });
        if !reads_only {
            for operand in borrowed.iter().chain(&consumed) {
                let _ = unique.remove(operand);
            }
        }
        if result_unique && owned {
            let _ = unique.insert(var);
        }
    }

    /// The parameters of function `callee` that a call passing `args` gets
    /// unique and can use: owned, passed a unique argument (once), useful.
    fn callee_mask(&self, callee: usize, args: &[Var], unique: &Unique) -> Mask {
        let Some(function) = self.context.functions.get(callee) else {
            return 0;
        };
        let signature = self.context.signatures.get(&function.symbol);
        let useful = self.useful.get(callee).copied().unwrap_or(0);
        let mut mask = 0;
        for (index, arg) in args.iter().enumerate().take(64) {
            let bit = 1 << index;
            if useful & bit != 0
                && self.is_unique(unique, *arg)
                && !signature.is_some_and(|signature| signature.borrows(index))
                && args.iter().filter(|other| *other == arg).count() == 1
            {
                mask |= bit;
            }
        }
        mask
    }
}

/// `stmt` with the resets `decisions` found unique marked so, and calls to
/// variants pointed at them.
fn apply(stmt: Stmt, decisions: &Decisions) -> Stmt {
    with_stack(|| apply_unguarded(stmt, decisions))
}

fn apply_unguarded(stmt: Stmt, decisions: &Decisions) -> Stmt {
    let boxed = |stmt: Stmt| Box::new(apply(stmt, decisions));
    match stmt {
        Stmt::Let { var, expr, body } => {
            let expr = match expr {
                Expr::Reset { object, kept, .. } => Expr::Reset {
                    object,
                    kept,
                    unique: decisions.resets.get(&var) == Some(&true),
                },
                Expr::Call { symbol, args } => match decisions.calls.get(&var) {
                    Some((_, mask)) if *mask != 0 => Expr::Call {
                        symbol: variant_symbol(&symbol, *mask),
                        args,
                    },
                    _ => Expr::Call { symbol, args },
                },
                expr => expr,
            };
            Stmt::Let {
                var,
                expr,
                body: boxed(*body),
            }
        }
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
                .map(|(key, case)| (key, apply(case, decisions)))
                .collect(),
            default: boxed(*default),
        },
        Stmt::If {
            condition,
            then,
            otherwise,
        } => Stmt::If {
            condition,
            then: boxed(*then),
            otherwise: boxed(*otherwise),
        },
        Stmt::Join {
            id,
            params,
            body,
            rest,
        } => Stmt::Join {
            id,
            params,
            body: boxed(*body),
            rest: boxed(*rest),
        },
        Stmt::Dup { var, body } => Stmt::Dup {
            var,
            body: boxed(*body),
        },
        Stmt::Drop { var, body } => Stmt::Drop {
            var,
            body: boxed(*body),
        },
        Stmt::Return(_) | Stmt::Jump { .. } | Stmt::Panic { .. } => stmt,
    }
}
