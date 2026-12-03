// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 The Gleam contributors

//! Effect rows: construction, inspection, and scoped-label unification.
//!
//! See `EFFECTS.md` at the root of the repository for the design.

use std::{
    cell::RefCell,
    collections::HashSet,
    ops::Deref,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use super::{EffectLabel, Type, TypeVar, UnifyError, unify};

/// `unify` has no access to the environment's id generator, but unifying two
/// open rows with different labels needs a fresh tail variable. These ids are
/// taken from a range the regular generator never reaches.
static FRESH_ROW_VARIABLE_IDS: AtomicU64 = AtomicU64::new(1 << 62);

fn fresh_row_variable() -> Arc<Type> {
    let id = FRESH_ROW_VARIABLE_IDS.fetch_add(1, Ordering::Relaxed);
    Arc::new(Type::Var {
        type_: Arc::new(RefCell::new(TypeVar::Unbound { id })),
    })
}

/// The closed, empty row: a function with these effects is total.
pub fn total() -> Arc<Type> {
    Arc::new(Type::EffectRow {
        labels: vec![],
        tail: None,
    })
}

pub fn row(labels: Vec<EffectLabel>, tail: Option<Arc<Type>>) -> Arc<Type> {
    match (labels.is_empty(), tail) {
        (true, Some(tail)) => tail,
        (_, tail) => Arc::new(Type::EffectRow { labels, tail }),
    }
}

/// A row in normal form: every label it contains, in order, and the type
/// variable at its end, if it is open. The tail is either an unbound or a
/// generic type variable.
#[derive(Debug, Clone)]
pub struct FlatRow {
    pub labels: Vec<EffectLabel>,
    pub tail: Option<Arc<Type>>,
}

impl FlatRow {
    pub fn is_total(&self) -> bool {
        self.labels.is_empty() && self.tail.is_none()
    }

    /// The row without its ambient effects, which never yield to a handler
    /// and so don't affect how code is compiled.
    pub fn without_ambient(mut self) -> Self {
        self.labels.retain(|label| !label.ambient);
        self
    }

    pub fn is_closed(&self) -> bool {
        self.tail.is_none()
    }

    pub fn tail_id(&self) -> Option<u64> {
        self.tail.as_ref().and_then(|tail| variable_id(tail))
    }
}

pub fn flatten(row: &Arc<Type>) -> FlatRow {
    let mut labels = vec![];
    let mut current = row.clone();
    loop {
        let next = match current.deref() {
            Type::EffectRow { labels: more, tail } => {
                labels.extend(more.iter().cloned());
                match tail {
                    Some(tail) => tail.clone(),
                    None => return FlatRow { labels, tail: None },
                }
            }
            Type::Var { type_ } => match type_.borrow().deref() {
                TypeVar::Link { type_ } => type_.clone(),
                TypeVar::Unbound { .. } | TypeVar::Generic { .. } => {
                    return FlatRow {
                        labels,
                        tail: Some(current.clone()),
                    };
                }
            },
            // Rows only ever contain rows and variables. Anything else is a
            // compiler bug, but we treat it as a closed row rather than crash
            // while reporting some other error.
            Type::Named { .. } | Type::Fn { .. } | Type::Tuple { .. } => {
                return FlatRow { labels, tail: None };
            }
        };
        current = next;
    }
}

/// Whether a row is known to be closed and empty, meaning code with these
/// effects can never yield to a handler.
pub fn is_total(row: &Arc<Type>) -> bool {
    flatten(row).is_total()
}

/// Whether a row is a bare variable: code with these effects performs only
/// what its callers let it, and is total when they are.
pub fn is_polymorphic(row: &Arc<Type>) -> bool {
    let row = flatten(row).without_ambient();
    row.labels.is_empty() && row.tail.is_some()
}

/// Whether a row is total once the variables in `total_variables` are taken
/// to be the empty row.
pub fn is_total_given(row: &Arc<Type>, total_variables: &HashSet<u64>) -> bool {
    let row = flatten(row).without_ambient();
    row.labels.is_empty()
        && row.tail_id().is_none_or(|id| total_variables.contains(&id))
        && (row.tail.is_none() || row.tail_id().is_some())
}

fn variable_id(type_: &Arc<Type>) -> Option<u64> {
    match type_.deref() {
        Type::Var { type_ } => match type_.borrow().deref() {
            TypeVar::Unbound { id } | TypeVar::Generic { id } => Some(*id),
            TypeVar::Link { type_ } => variable_id(type_),
        },
        Type::Named { .. } | Type::Fn { .. } | Type::Tuple { .. } | Type::EffectRow { .. } => None,
    }
}

fn is_unbound(type_: &Arc<Type>) -> bool {
    match type_.deref() {
        Type::Var { type_ } => match type_.borrow().deref() {
            TypeVar::Unbound { .. } => true,
            TypeVar::Link { type_ } => is_unbound(type_),
            TypeVar::Generic { .. } => false,
        },
        Type::Named { .. } | Type::Fn { .. } | Type::Tuple { .. } | Type::EffectRow { .. } => false,
    }
}

fn bind(variable: &Arc<Type>, to: Arc<Type>) {
    if let Type::Var { type_ } = variable.deref() {
        *type_.borrow_mut() = TypeVar::Link { type_: to };
    }
}

/// Unify two effect rows using Leijen's scoped-label rewriting: each label in
/// one row is matched with the first label for the same effect in the other.
/// Labels left over on either side must fit into the other side's tail.
pub fn unify_rows(one: Arc<Type>, other: Arc<Type>) -> Result<(), UnifyError> {
    let one_row = flatten(&one);
    let other_row = flatten(&other);

    let mut other_labels: Vec<Option<EffectLabel>> =
        other_row.labels.iter().cloned().map(Some).collect();
    // Labels in `one` that `other` doesn't have: they must go into other's tail.
    let mut missing_from_other = vec![];

    for label in &one_row.labels {
        let matching = other_labels
            .iter_mut()
            .find(|candidate| candidate.as_ref().is_some_and(|c| c.same_effect(label)));
        match matching {
            Some(matching) => {
                let matching = matching.take().expect("matched label is present");
                unify_label_arguments(&one, &other, label, &matching)?;
            }
            None => missing_from_other.push(label.clone()),
        }
    }
    // Labels in `other` that `one` doesn't have: they must go into one's tail.
    let missing_from_one: Vec<EffectLabel> = other_labels.into_iter().flatten().collect();

    let mismatch = || UnifyError::CouldNotUnify {
        expected: one.clone(),
        given: other.clone(),
        situation: None,
    };

    // A tail can only be extended if it is an unbound variable.
    let one_extensible = one_row.tail.as_ref().is_some_and(is_unbound);
    let other_extensible = other_row.tail.as_ref().is_some_and(is_unbound);

    // Ambient effects never need handling, so a row that can't be extended
    // with one simply doesn't mention it: code that prints may be used where
    // total code is expected.
    let mut missing_from_one = missing_from_one;
    if !one_extensible {
        missing_from_one.retain(|label| !label.ambient);
    }
    if !other_extensible {
        missing_from_other.retain(|label| !label.ambient);
    }

    if !missing_from_one.is_empty() && !one_extensible {
        return Err(mismatch());
    }
    if !missing_from_other.is_empty() && !other_extensible {
        return Err(mismatch());
    }

    match (&one_row.tail, &other_row.tail) {
        (None, None) => Ok(()),

        // Only one side is open: its tail must be exactly the labels the other
        // side has that it doesn't.
        (Some(tail), None) => {
            // A generic tail is rigid: `{A, ..e} ~ {A}` doesn't hold for all `e`.
            if !one_extensible {
                return Err(mismatch());
            }
            bind(tail, row(missing_from_one, None));
            Ok(())
        }
        (None, Some(tail)) => {
            if !other_extensible {
                return Err(mismatch());
            }
            bind(tail, row(missing_from_other, None));
            Ok(())
        }

        (Some(one_tail), Some(other_tail)) => {
            let same_tail = variable_id(one_tail) == variable_id(other_tail);
            if same_tail {
                // `{A, ..e} ~ {B, ..e}` has no solution.
                return if missing_from_one.is_empty() && missing_from_other.is_empty() {
                    Ok(())
                } else {
                    Err(UnifyError::RecursiveType)
                };
            }

            match (missing_from_one.is_empty(), missing_from_other.is_empty()) {
                (true, true) => unify(one_tail.clone(), other_tail.clone()),
                (true, false) => {
                    occurs_check(one_tail, &missing_from_other)?;
                    bind(other_tail, row(missing_from_other, Some(one_tail.clone())));
                    Ok(())
                }
                (false, true) => {
                    occurs_check(other_tail, &missing_from_one)?;
                    bind(one_tail, row(missing_from_one, Some(other_tail.clone())));
                    Ok(())
                }
                (false, false) => {
                    let fresh = fresh_row_variable();
                    occurs_check(one_tail, &missing_from_one)?;
                    occurs_check(other_tail, &missing_from_other)?;
                    bind(one_tail, row(missing_from_one, Some(fresh.clone())));
                    bind(other_tail, row(missing_from_other, Some(fresh)));
                    Ok(())
                }
            }
        }
    }
}

fn unify_label_arguments(
    one: &Arc<Type>,
    other: &Arc<Type>,
    label: &EffectLabel,
    matching: &EffectLabel,
) -> Result<(), UnifyError> {
    if label.arguments.len() != matching.arguments.len() {
        return Err(UnifyError::CouldNotUnify {
            expected: one.clone(),
            given: other.clone(),
            situation: None,
        });
    }
    for (a, b) in label.arguments.iter().zip(&matching.arguments) {
        unify(a.clone(), b.clone())?;
    }
    Ok(())
}

/// Binding `tail` to a row containing `labels` must not make a type refer to
/// itself, as in `e := {State(fn() -> Nil ! e)}`.
fn occurs_check(tail: &Arc<Type>, labels: &[EffectLabel]) -> Result<(), UnifyError> {
    let Some(id) = variable_id(tail) else {
        return Ok(());
    };
    let mut variables = HashSet::new();
    for label in labels {
        for argument in &label.arguments {
            collect_variable_ids(argument, &mut variables);
        }
    }
    if variables.contains(&id) {
        Err(UnifyError::RecursiveType)
    } else {
        Ok(())
    }
}

/// Every unbound or generic type variable id in a type, effect rows included.
pub fn collect_variable_ids(type_: &Arc<Type>, ids: &mut HashSet<u64>) {
    match type_.deref() {
        Type::Var { type_ } => match type_.borrow().deref() {
            TypeVar::Link { type_ } => collect_variable_ids(type_, ids),
            TypeVar::Unbound { id } | TypeVar::Generic { id } => {
                let _ = ids.insert(*id);
            }
        },
        Type::Named { arguments, .. } => {
            for argument in arguments {
                collect_variable_ids(argument, ids);
            }
        }
        Type::Fn {
            arguments,
            return_,
            effects,
        } => {
            for argument in arguments {
                collect_variable_ids(argument, ids);
            }
            collect_variable_ids(return_, ids);
            collect_variable_ids(effects, ids);
        }
        Type::Tuple { elements } => {
            for element in elements {
                collect_variable_ids(element, ids);
            }
        }
        Type::EffectRow { labels, tail } => {
            for label in labels {
                for argument in &label.arguments {
                    collect_variable_ids(argument, ids);
                }
            }
            if let Some(tail) = tail {
                collect_variable_ids(tail, ids);
            }
        }
    }
}

/// If `type_` is a function type with a closed effect row, return the same
/// function type with the row opened by a fresh tail variable.
///
/// A function that only performs effects `{A}` can be called anywhere `{A}`
/// is handled, even if other effects are handled too. Opening the row at each
/// reference lets plain unification express that.
pub fn open_function_type(type_: Arc<Type>, fresh: impl FnOnce() -> Arc<Type>) -> Arc<Type> {
    let resolved = super::collapse_links(type_.clone());
    let Type::Fn {
        arguments,
        return_,
        effects,
    } = resolved.deref()
    else {
        return type_;
    };
    let effects = flatten(effects);
    if !effects.is_closed() {
        return type_;
    }
    Arc::new(Type::Fn {
        arguments: arguments.clone(),
        return_: return_.clone(),
        effects: row(effects.labels, Some(fresh())),
    })
}

/// Open a closed row with a fresh tail variable, leaving open rows as they are.
pub fn open_row(effects: Arc<Type>, fresh: impl FnOnce() -> Arc<Type>) -> Arc<Type> {
    let row_ = flatten(&effects);
    if row_.is_closed() {
        row(row_.labels, Some(fresh()))
    } else {
        effects
    }
}

/// Close the effect row of a function type that is about to be generalised:
/// if the row's tail variable is not mentioned anywhere else in the type it
/// can never be instantiated to anything observable, so it is bound to the
/// empty row. `fn(Int) -> Int uses e` becomes `fn(Int) -> Int uses {}`.
///
/// Functions that call each other are typed together and share type
/// variables, so `mentioned_in_group` holds the variables mentioned outside
/// their own effect rows by the other functions in the group.
pub fn close_function_effects(type_: &Arc<Type>, mentioned_in_group: &HashSet<u64>) {
    let resolved = super::collapse_links(type_.clone());
    let Type::Fn { effects, .. } = resolved.deref() else {
        return;
    };
    let row = flatten(effects);
    let Some(tail) = row.tail.as_ref().filter(|tail| is_unbound(tail)) else {
        return;
    };
    let Some(tail_id) = variable_id(tail) else {
        return;
    };

    let elsewhere = variables_outside_effects(type_);
    if !elsewhere.contains(&tail_id) && !mentioned_in_group.contains(&tail_id) {
        bind(tail, total());
    }
}

/// The variables a function type mentions other than as the tail of its own
/// effect row.
pub fn variables_outside_effects(type_: &Arc<Type>) -> HashSet<u64> {
    let mut ids = HashSet::new();
    let resolved = super::collapse_links(type_.clone());
    let Type::Fn {
        arguments,
        return_,
        effects,
    } = resolved.deref()
    else {
        return ids;
    };
    for argument in arguments {
        collect_variable_ids(argument, &mut ids);
    }
    collect_variable_ids(return_, &mut ids);
    for label in &flatten(effects).labels {
        for argument in &label.arguments {
            collect_variable_ids(argument, &mut ids);
        }
    }
    ids
}
