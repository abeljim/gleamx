//! Building the statements of one NIR function.
//!
//! Lowering an expression appends [`Frame`]s to the function being built; the
//! frames are folded into a [`Stmt`] once the tail of the block is known. A
//! frame is either a `let`, or a statement with a *hole* (a jump to
//! [`HOLE`]) where the rest of the block goes. Join points for non-tail `case`
//! expressions, `assert` checks and `let assert` decision trees are all
//! statements with a hole. A statement without a hole (a panic) makes the rest
//! of the block dead: it is discarded when folding.

use crate::native::nir::{Expr, JoinId, Repr, Stmt, Var, VarInfo};
use ecow::EcoString;

/// The join point standing for "the rest of the block" inside a
/// [`Frame::Splice`].
pub const HOLE: JoinId = JoinId(u32::MAX);

pub fn hole() -> Stmt {
    Stmt::Jump {
        id: HOLE,
        args: vec![],
    }
}

#[derive(Debug)]
pub enum Frame {
    Let {
        var: Var,
        expr: Expr,
    },
    /// A statement with at most one [`HOLE`], filled with the rest of the
    /// block.
    Splice(Stmt),
}

/// A variable of an enclosing function used by an anonymous function.
#[derive(Debug)]
pub struct Capture {
    pub name: EcoString,
    /// The variable in the enclosing function.
    pub outer: Var,
    /// The variable in the anonymous function, read from the closure.
    pub inner: Var,
}

/// The state of one NIR function being lowered.
#[derive(Debug)]
pub struct FnCtx {
    pub vars: Vec<VarInfo>,
    pub params: Vec<Var>,
    /// The closure parameter, for the code of an anonymous function.
    pub closure: Option<Var>,
    pub captures: Vec<Capture>,
    /// Gleam variables in scope.
    pub scope: im::HashMap<EcoString, Var>,
    pub frames: Vec<Frame>,
    next_join: u32,
}

impl FnCtx {
    pub fn new() -> Self {
        Self {
            vars: vec![],
            params: vec![],
            closure: None,
            captures: vec![],
            scope: im::HashMap::new(),
            frames: vec![],
            next_join: 0,
        }
    }

    pub fn new_var(&mut self, name: Option<EcoString>, repr: Repr) -> Var {
        let var = Var(self.vars.len() as u32);
        self.vars.push(VarInfo { name, repr });
        var
    }

    pub fn repr(&self, var: Var) -> Repr {
        self.vars.get(var.0 as usize).expect("variable").repr
    }

    pub fn new_join(&mut self) -> JoinId {
        let id = JoinId(self.next_join);
        self.next_join += 1;
        id
    }

    /// Bind a Gleam name, naming the variable after it if it has no name yet.
    pub fn bind(&mut self, name: &EcoString, var: Var) {
        let info = self.vars.get_mut(var.0 as usize).expect("variable");
        if info.name.is_none() {
            info.name = Some(name.clone());
        }
        let _ = self.scope.insert(name.clone(), var);
    }

    /// Fold the frames into a statement ending with `tail`.
    pub fn finish(&mut self, tail: Stmt) -> Stmt {
        let frames = std::mem::take(&mut self.frames);
        let mut statement = tail;
        for frame in frames.into_iter().rev() {
            statement = match frame {
                Frame::Let { var, expr } => Stmt::Let {
                    var,
                    expr,
                    body: Box::new(statement),
                },
                Frame::Splice(mut splice) => {
                    let mut rest = Some(statement);
                    fill(&mut splice, &mut rest);
                    splice
                }
            };
        }
        statement
    }
}

/// Replace the hole in `statement` with `rest`. Without a hole, `rest` is
/// dropped: it is unreachable.
fn fill(statement: &mut Stmt, rest: &mut Option<Stmt>) {
    if rest.is_none() {
        return;
    }
    match statement {
        Stmt::Jump { id, .. } if *id == HOLE => {
            *statement = rest.take().expect("rest of the block");
        }
        Stmt::Let { body, .. } | Stmt::Dup { body, .. } | Stmt::Drop { body, .. } => {
            fill(body, rest)
        }
        Stmt::Switch { cases, default, .. } => {
            for (_, case) in cases {
                fill(case, rest);
            }
            fill(default, rest);
        }
        Stmt::If {
            then, otherwise, ..
        } => {
            fill(then, rest);
            fill(otherwise, rest);
        }
        Stmt::Join { body, rest: r, .. } => {
            fill(body, rest);
            fill(r, rest);
        }
        Stmt::Return(_) | Stmt::Jump { .. } | Stmt::Panic { .. } => {}
    }
}
