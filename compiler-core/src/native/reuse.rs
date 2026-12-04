//! Reuse analysis: Perceus "reuse" (Reinking et al., PLDI 2021; Lean's
//! `ResetReuse`, Ullrich and de Moura, IFL 2019) on NIR before `rc`.
//!
//! When a `FIELDS` object dies on a path that then constructs an object with
//! as many fields, the new object can take the dead one's memory if the dead
//! one was unique. Typically:
//!
//! ```text
//! case list { [x, ..rest] -> [f(x), ..g(rest)] }
//! ```
//!
//! where, when `list` is unique, the new cell is written over the old one
//! instead of freeing one and allocating the other.
//!
//! For every object `x` read with [`Expr::Field`] (so it is a `FIELDS` object
//! of at least that many fields on this path), the pass finds the point after
//! which `x` is no longer used on each path following the first read. If a
//! `Construct` with the same number of fields can follow there, it inserts
//! `let w = reset x` at that point and turns the first such `Construct` on
//! each path after it into a `Reuse` of `w`. `rc` then treats `reset` as
//! consuming `x` and `w` as an ordinary counted value (dropped where unused,
//! which frees the memory). The field count in a `Field`'s layout can be a
//! lower bound (records of other modules), so `Reuse` checks the token's
//! actual field count at run time.
//!
//! A reset only follows a use that reads `x` (a field read, a switch, an
//! operation borrowing it): after `x` is moved into a call, a constructor or
//! a jump, the object is not dead. Nor is it reset before a join point whose
//! body uses it.

use super::nir::{
    Expr, Function, JoinId, Module, ObjectLayout, Repr, Stmt, Var, VarInfo, with_stack,
};
use super::rc::{Operands, VarSet, join_free_vars};
use std::collections::{HashMap, HashSet};

pub fn module(mut module: Module) -> Module {
    for function in &mut module.functions {
        function_reuse(function);
    }
    module
}

fn function_reuse(function: &mut Function) {
    let joins = join_free_vars(function);
    let body = std::mem::replace(&mut function.body, Stmt::Return(Var(0)));
    let mut pass = Reuse {
        vars: &mut function.vars,
        joins,
        handled: HashSet::new(),
    };
    function.body = pass.stmt(body);
}

struct Reuse<'a> {
    vars: &'a mut Vec<VarInfo>,
    /// The counted free variables of each join point's body (a jump uses
    /// them).
    joins: HashMap<JoinId, VarSet>,
    /// Objects already considered on the current path.
    handled: HashSet<Var>,
}

impl Reuse<'_> {
    fn new_token(&mut self) -> Var {
        self.vars.push(VarInfo {
            name: None,
            repr: Repr::Any,
        });
        Var(self.vars.len() as u32 - 1)
    }

    /// Looks for reuse opportunities everywhere in `stmt`.
    fn stmt(&mut self, stmt: Stmt) -> Stmt {
        with_stack(|| self.stmt_unguarded(stmt))
    }

    fn stmt_unguarded(&mut self, stmt: Stmt) -> Stmt {
        match stmt {
            Stmt::Let { var, expr, body } => {
                let object = match &expr {
                    Expr::Field {
                        object,
                        layout: ObjectLayout::Fields(count),
                        ..
                    } if !self.handled.contains(object) => Some((*object, *count as usize)),
                    _ => None,
                };
                let body = match object {
                    Some((object, count)) => {
                        let _ = self.handled.insert(object);
                        let body = self.place(*body, object, count);
                        let body = self.stmt(body);
                        let _ = self.handled.remove(&object);
                        body
                    }
                    None => self.stmt(*body),
                };
                Stmt::Let {
                    var,
                    expr,
                    body: Box::new(body),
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
                    .map(|(key, case)| (key, self.stmt(case)))
                    .collect(),
                default: Box::new(self.stmt(*default)),
            },
            Stmt::If {
                condition,
                then,
                otherwise,
            } => Stmt::If {
                condition,
                then: Box::new(self.stmt(*then)),
                otherwise: Box::new(self.stmt(*otherwise)),
            },
            Stmt::Join {
                id,
                params,
                body,
                rest,
            } => {
                // The body is reached by jumps, each handing over the
                // variables it uses: objects read in it are considered there
                // afresh. (Resetting one defined outside is correct, as `rc`
                // makes every jump hand over a reference, but only reuses
                // memory when that reference is the last.)
                let handled = std::mem::take(&mut self.handled);
                let body = self.stmt(*body);
                self.handled = handled;
                Stmt::Join {
                    id,
                    params,
                    body: Box::new(body),
                    rest: Box::new(self.stmt(*rest)),
                }
            }
            Stmt::Dup { var, body } => Stmt::Dup {
                var,
                body: Box::new(self.stmt(*body)),
            },
            Stmt::Drop { var, body } => Stmt::Drop {
                var,
                body: Box::new(self.stmt(*body)),
            },
            Stmt::Return(_) | Stmt::Jump { .. } | Stmt::Panic { .. } => stmt,
        }
    }

    /// Inserts `reset object` where `object` dies on each path through
    /// `stmt` (right after its last use), if a construct of `count` fields
    /// can follow.
    fn place(&mut self, stmt: Stmt, object: Var, count: usize) -> Stmt {
        let (stmt, used) = self.place_used(stmt, object, count);
        if used {
            stmt
        } else {
            self.reset_here(stmt, object, count)
        }
    }

    /// Bottom up: the statement with resets inserted after the last use of
    /// `object` on its paths, and whether it uses `object` at all. A
    /// statement that does not use it is returned unchanged: the reset goes
    /// before it, which the caller decides.
    fn place_used(&mut self, stmt: Stmt, object: Var, count: usize) -> (Stmt, bool) {
        with_stack(|| self.place_used_unguarded(stmt, object, count))
    }

    fn place_used_unguarded(&mut self, stmt: Stmt, object: Var, count: usize) -> (Stmt, bool) {
        match stmt {
            Stmt::Let { var, expr, body } => {
                let (body, body_uses) = self.place_used(*body, object, count);
                let operands = Operands::of(&expr);
                let expr_uses = operands.vars().contains(&object);
                let consumes = matches!(operands, Operands::Consumed(_));
                let body = if expr_uses && !body_uses && !consumes {
                    // Its last use on this path only reads it.
                    self.reset_here(body, object, count)
                } else {
                    body
                };
                let stmt = Stmt::Let {
                    var,
                    expr,
                    body: Box::new(body),
                };
                (stmt, expr_uses || body_uses)
            }
            Stmt::Switch {
                value,
                on,
                cases,
                default,
            } => {
                let cases: Vec<_> = cases
                    .into_iter()
                    .map(|(key, case)| (key, self.place_used(case, object, count)))
                    .collect();
                let default = self.place_used(*default, object, count);
                let used = value == object || default.1 || cases.iter().any(|(_, (_, used))| *used);
                let mut finish = |(branch, branch_uses): (Stmt, bool)| {
                    if used && !branch_uses {
                        self.reset_here(branch, object, count)
                    } else {
                        branch
                    }
                };
                let cases = cases
                    .into_iter()
                    .map(|(key, case)| (key, finish(case)))
                    .collect();
                let default = Box::new(finish(default));
                let stmt = Stmt::Switch {
                    value,
                    on,
                    cases,
                    default,
                };
                (stmt, used)
            }
            Stmt::If {
                condition,
                then,
                otherwise,
            } => {
                let then = self.place_used(*then, object, count);
                let otherwise = self.place_used(*otherwise, object, count);
                let used = condition == object || then.1 || otherwise.1;
                let mut finish = |(branch, branch_uses): (Stmt, bool)| {
                    if used && !branch_uses {
                        self.reset_here(branch, object, count)
                    } else {
                        branch
                    }
                };
                let then = Box::new(finish(then));
                let otherwise = Box::new(finish(otherwise));
                let stmt = Stmt::If {
                    condition,
                    then,
                    otherwise,
                };
                (stmt, used)
            }
            Stmt::Join {
                id,
                params,
                body,
                rest,
            } => {
                if self.uses(&body, object) {
                    // The join point's body needs it: no reset here.
                    let stmt = Stmt::Join {
                        id,
                        params,
                        body,
                        rest,
                    };
                    return (stmt, true);
                }
                let (rest, used) = self.place_used(*rest, object, count);
                let stmt = Stmt::Join {
                    id,
                    params,
                    body,
                    rest: Box::new(rest),
                };
                (stmt, used)
            }
            Stmt::Return(var) => (Stmt::Return(var), var == object),
            Stmt::Jump { id, args } => {
                let used = args.contains(&object)
                    || self
                        .joins
                        .get(&id)
                        .is_some_and(|free| free.contains(&object));
                (Stmt::Jump { id, args }, used)
            }
            Stmt::Panic {
                kind,
                message,
                function,
                line,
            } => {
                let used = message == Some(object);
                let stmt = Stmt::Panic {
                    kind,
                    message,
                    function,
                    line,
                };
                (stmt, used)
            }
            Stmt::Dup { .. } | Stmt::Drop { .. } => panic!("reuse runs before rc"),
        }
    }

    /// `let w = reset object` before `stmt`, with the first construct of
    /// `count` fields on each path through `stmt` reusing `w`, if there is
    /// one.
    fn reset_here(&mut self, stmt: Stmt, object: Var, count: usize) -> Stmt {
        if !constructs(&stmt, count) {
            return stmt;
        }
        let token = self.new_token();
        let body = reuse_in(stmt, token, count);
        Stmt::Let {
            var: token,
            expr: Expr::Reset {
                object,
                kept: vec![],
            },
            body: Box::new(body),
        }
    }

    /// Whether `stmt` uses `var`, counting a jump as using its join point's
    /// free variables.
    fn uses(&self, stmt: &Stmt, var: Var) -> bool {
        with_stack(|| self.uses_unguarded(stmt, var))
    }

    fn uses_unguarded(&self, mut stmt: &Stmt, var: Var) -> bool {
        loop {
            match stmt {
                Stmt::Let { expr, body, .. } => {
                    if Operands::of(expr).vars().contains(&var) {
                        return true;
                    }
                    stmt = body;
                }
                Stmt::Return(returned) => return *returned == var,
                Stmt::Switch {
                    value,
                    cases,
                    default,
                    ..
                } => {
                    return *value == var
                        || cases.iter().any(|(_, case)| self.uses(case, var))
                        || self.uses(default, var);
                }
                Stmt::If {
                    condition,
                    then,
                    otherwise,
                } => {
                    return *condition == var || self.uses(then, var) || self.uses(otherwise, var);
                }
                Stmt::Join { body, rest, .. } => {
                    if self.uses(body, var) {
                        return true;
                    }
                    stmt = rest;
                }
                Stmt::Jump { id, args } => {
                    return args.contains(&var)
                        || self.joins.get(id).is_some_and(|free| free.contains(&var));
                }
                Stmt::Dup { var: used, body } | Stmt::Drop { var: used, body } => {
                    if *used == var {
                        return true;
                    }
                    stmt = body;
                }
                Stmt::Panic { message, .. } => return *message == Some(var),
            }
        }
    }
}

/// Whether a construct of `count` fields comes first on some path through
/// `stmt` (not entering join point bodies).
fn constructs(stmt: &Stmt, count: usize) -> bool {
    with_stack(|| constructs_unguarded(stmt, count))
}

fn constructs_unguarded(mut stmt: &Stmt, count: usize) -> bool {
    loop {
        match stmt {
            Stmt::Let { expr, body, .. } => {
                if let Expr::Construct { fields, .. } = expr
                    && fields.len() == count
                {
                    return true;
                }
                stmt = body;
            }
            Stmt::Switch { cases, default, .. } => {
                return cases.iter().any(|(_, case)| constructs(case, count))
                    || constructs(default, count);
            }
            Stmt::If {
                then, otherwise, ..
            } => return constructs(then, count) || constructs(otherwise, count),
            Stmt::Join { rest, .. } => stmt = rest,
            Stmt::Dup { body, .. } | Stmt::Drop { body, .. } => stmt = body,
            Stmt::Return(_) | Stmt::Jump { .. } | Stmt::Panic { .. } => return false,
        }
    }
}

/// Turns the first construct of `count` fields on each path through `stmt`
/// (not entering join point bodies) into a reuse of `token`.
fn reuse_in(stmt: Stmt, token: Var, count: usize) -> Stmt {
    with_stack(|| reuse_in_unguarded(stmt, token, count))
}

fn reuse_in_unguarded(stmt: Stmt, token: Var, count: usize) -> Stmt {
    match stmt {
        Stmt::Let {
            var,
            expr: Expr::Construct { tag, fields },
            body,
        } if fields.len() == count => Stmt::Let {
            var,
            expr: Expr::Reuse { token, tag, fields },
            body,
        },
        Stmt::Let { var, expr, body } => Stmt::Let {
            var,
            expr,
            body: Box::new(reuse_in(*body, token, count)),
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
                .map(|(key, case)| (key, reuse_in(case, token, count)))
                .collect(),
            default: Box::new(reuse_in(*default, token, count)),
        },
        Stmt::If {
            condition,
            then,
            otherwise,
        } => Stmt::If {
            condition,
            then: Box::new(reuse_in(*then, token, count)),
            otherwise: Box::new(reuse_in(*otherwise, token, count)),
        },
        Stmt::Join {
            id,
            params,
            body,
            rest,
        } => Stmt::Join {
            id,
            params,
            body,
            rest: Box::new(reuse_in(*rest, token, count)),
        },
        Stmt::Dup { var, body } => Stmt::Dup {
            var,
            body: Box::new(reuse_in(*body, token, count)),
        },
        Stmt::Drop { var, body } => Stmt::Drop {
            var,
            body: Box::new(reuse_in(*body, token, count)),
        },
        Stmt::Return(_) | Stmt::Jump { .. } | Stmt::Panic { .. } => stmt,
    }
}
