//! Borrow inference (Ullrich and de Moura, "Counting Immutable Beans", IFL
//! 2019): which parameters a function can borrow instead of owning, so that
//! read-only traversals such as `list.fold` or `list.contains` neither dup
//! nor drop the cells they walk.
//!
//! Runs on NIR before `rc`, after `reuse`. Every counted parameter of a
//! function called directly in the module starts borrowed; a parameter
//! becomes owned when the function
//!
//! - consumes it: returns it, moves it into a constructor, a closure or a
//!   variable, passes it to a closure, a join point, or an owned parameter;
//! - resets it or an object read from it (reuse needs ownership);
//!
//! and a function's parameter becomes owned when a tail call passes it an
//! owned variable (else the caller would have to drop the variable after
//! the call, which would no longer be a tail call). This is iterated to a
//! fixpoint over the module.
//!
//! Callers in other modules, closures and function values use the owned
//! calling convention, so a function `f` that borrows any parameter becomes
//! a private worker `f$borrow` with the inferred parameters, and `f` itself
//! a wrapper calling it (and dropping the borrowed arguments afterwards).
//! Direct calls in the module call the worker.

use super::nir::{Expr, Function, Linkage, Module, Stmt, Symbol, Var, VarInfo, with_stack};
use super::rc::Operands;
use std::collections::{HashMap, HashSet};

pub fn module(mut module: Module) -> Module {
    let signatures = infer(&module);
    if signatures.is_empty() {
        return module;
    }
    let workers: HashMap<Symbol, Symbol> = signatures
        .keys()
        .map(|symbol| (symbol.clone(), worker_symbol(symbol)))
        .collect();

    let mut functions = Vec::with_capacity(module.functions.len() + workers.len());
    for mut function in std::mem::take(&mut module.functions) {
        let body = std::mem::replace(&mut function.body, Stmt::Return(Var(0)));
        function.body = rename_calls(body, &workers);
        match signatures
            .get(&function.symbol)
            .zip(workers.get(&function.symbol))
        {
            Some((signature, worker)) => {
                let wrapper = wrapper(&function, worker);
                function.symbol = worker.clone();
                function.linkage = Linkage::Private;
                function.borrowed = function
                    .params
                    .iter()
                    .zip(signature)
                    .filter(|(_, borrowed)| **borrowed)
                    .map(|(param, _)| *param)
                    .collect();
                functions.push(wrapper);
                functions.push(function);
            }
            None => functions.push(function),
        }
    }
    module.functions = functions;
    module
}

fn worker_symbol(symbol: &Symbol) -> Symbol {
    ecow::eco_format!("{symbol}$borrow")
}

/// `f`, owning its parameters, calling the worker.
fn wrapper(function: &Function, worker: &Symbol) -> Function {
    let mut vars: Vec<VarInfo> = function
        .params
        .iter()
        .map(|param| {
            function
                .vars
                .get(param.0 as usize)
                .cloned()
                .unwrap_or(VarInfo {
                    name: None,
                    repr: super::nir::Repr::Any,
                })
        })
        .collect();
    let params: Vec<Var> = (0..vars.len() as u32).map(Var).collect();
    vars.push(VarInfo {
        name: None,
        repr: return_repr(function),
    });
    let result = Var(params.len() as u32);
    Function {
        symbol: function.symbol.clone(),
        linkage: function.linkage,
        params: params.clone(),
        vars,
        body: Stmt::Let {
            var: result,
            expr: Expr::Call {
                symbol: worker.clone(),
                args: params,
            },
            body: Box::new(Stmt::Return(result)),
        },
        line: function.line,
        borrowed: vec![],
    }
}

/// The repr of what `function` returns (an unboxed `Float` or a word; its
/// returns all agree), `Any` if it never returns.
fn return_repr(function: &Function) -> super::nir::Repr {
    fn find(stmt: &Stmt, returns: &mut Option<Var>) {
        with_stack(|| find_unguarded(stmt, returns))
    }
    fn find_unguarded(mut stmt: &Stmt, returns: &mut Option<Var>) {
        loop {
            if returns.is_some() {
                return;
            }
            match stmt {
                Stmt::Let { body, .. } | Stmt::Dup { body, .. } | Stmt::Drop { body, .. } => {
                    stmt = body
                }
                Stmt::Return(var) => {
                    *returns = Some(*var);
                    return;
                }
                Stmt::Switch { cases, default, .. } => {
                    for (_, case) in cases {
                        find(case, returns);
                    }
                    stmt = default;
                }
                Stmt::If {
                    then, otherwise, ..
                } => {
                    find(then, returns);
                    stmt = otherwise;
                }
                Stmt::Join { body, rest, .. } => {
                    find(body, returns);
                    stmt = rest;
                }
                Stmt::Jump { .. } | Stmt::Panic { .. } => return,
            }
        }
    }
    let mut returns = None;
    find(&function.body, &mut returns);
    returns.map_or(super::nir::Repr::Any, |var| function.repr(var))
}

/// For each function borrowing at least one parameter, which ones.
fn infer(module: &Module) -> HashMap<Symbol, Vec<bool>> {
    let mut called = HashSet::new();
    for function in &module.functions {
        calls(&function.body, &mut called);
    }
    let mut signatures: HashMap<Symbol, Vec<bool>> = module
        .functions
        .iter()
        .filter(|function| called.contains(&function.symbol))
        .map(|function| {
            let borrowed = function
                .params
                .iter()
                .map(|param| function.repr(*param).is_counted())
                .collect();
            (function.symbol.clone(), borrowed)
        })
        .collect();
    loop {
        let mut changed = false;
        // Every function, as any can make a callee's parameter owned (a
        // closure's code tail calling it, for example).
        for function in &module.functions {
            Inference::new(function, &mut signatures, &mut changed).stmt(&function.body);
        }
        if !changed {
            break;
        }
    }
    signatures.retain(|_, borrowed| borrowed.iter().any(|borrowed| *borrowed));
    signatures
}

/// The symbols of the functions `stmt` calls directly.
fn calls(stmt: &Stmt, called: &mut HashSet<Symbol>) {
    with_stack(|| calls_unguarded(stmt, called))
}

fn calls_unguarded(mut stmt: &Stmt, called: &mut HashSet<Symbol>) {
    loop {
        match stmt {
            Stmt::Let { expr, body, .. } => {
                if let Expr::Call { symbol, .. } = expr {
                    let _ = called.insert(symbol.clone());
                }
                stmt = body;
            }
            Stmt::Switch { cases, default, .. } => {
                for (_, case) in cases {
                    calls(case, called);
                }
                stmt = default;
            }
            Stmt::If {
                then, otherwise, ..
            } => {
                calls(then, called);
                stmt = otherwise;
            }
            Stmt::Join { body, rest, .. } => {
                calls(body, called);
                stmt = rest;
            }
            Stmt::Dup { body, .. } | Stmt::Drop { body, .. } => stmt = body,
            Stmt::Return(_) | Stmt::Jump { .. } | Stmt::Panic { .. } => return,
        }
    }
}

struct Inference<'a> {
    function: &'a Function,
    signatures: &'a mut HashMap<Symbol, Vec<bool>>,
    changed: &'a mut bool,
    /// The borrowed parameter each borrowed variable (a borrowed parameter,
    /// or a field read from one) comes from.
    roots: HashMap<Var, usize>,
}

impl<'a> Inference<'a> {
    fn new(
        function: &'a Function,
        signatures: &'a mut HashMap<Symbol, Vec<bool>>,
        changed: &'a mut bool,
    ) -> Self {
        let roots = match signatures.get(&function.symbol) {
            Some(signature) => function
                .params
                .iter()
                .enumerate()
                .filter(|(index, _)| signature.get(*index) == Some(&true))
                .map(|(index, param)| (*param, index))
                .collect(),
            None => HashMap::new(),
        };
        Inference {
            function,
            signatures,
            changed,
            roots,
        }
    }

    /// Marks parameter `index` of `symbol` owned.
    fn own(&mut self, symbol: &Symbol, index: usize) {
        if let Some(borrowed) = self
            .signatures
            .get_mut(symbol)
            .and_then(|signature| signature.get_mut(index))
            && *borrowed
        {
            *borrowed = false;
            *self.changed = true;
        }
    }

    /// `var` is consumed: if it is a borrowed parameter, it is owned.
    fn consume(&mut self, var: Var) {
        if let Some(index) = self.function.params.iter().position(|param| *param == var)
            && self.roots.contains_key(&var)
        {
            let symbol = self.function.symbol.clone();
            self.own(&symbol, index);
        }
    }

    /// Whether `var` is an owned, counted variable.
    fn owned(&self, var: Var) -> bool {
        self.function.repr(var).is_counted() && !self.roots.contains_key(&var)
    }

    fn stmt(&mut self, stmt: &Stmt) {
        with_stack(|| self.stmt_unguarded(stmt))
    }

    fn stmt_unguarded(&mut self, mut stmt: &Stmt) {
        loop {
            match stmt {
                Stmt::Let { var, expr, body } => {
                    self.let_(*var, expr, body);
                    stmt = body;
                }
                Stmt::Return(var) => return self.consume(*var),
                Stmt::Jump { args, .. } => {
                    for arg in args {
                        self.consume(*arg);
                    }
                    return;
                }
                Stmt::Switch { cases, default, .. } => {
                    for (_, case) in cases {
                        self.stmt(case);
                    }
                    stmt = default;
                }
                Stmt::If {
                    then, otherwise, ..
                } => {
                    self.stmt(then);
                    stmt = otherwise;
                }
                Stmt::Join { body, rest, .. } => {
                    self.stmt(body);
                    stmt = rest;
                }
                Stmt::Dup { body, .. } | Stmt::Drop { body, .. } => stmt = body,
                Stmt::Panic { .. } => return,
            }
        }
    }

    fn let_(&mut self, var: Var, expr: &Expr, body: &Stmt) {
        match expr {
            Expr::Field { object, .. } => {
                if let Some(root) = self.roots.get(object).copied()
                    && self.function.repr(var).is_counted()
                {
                    let _ = self.roots.insert(var, root);
                }
            }
            Expr::Reset { object, .. } => {
                if let Some(root) = self.roots.get(object).copied() {
                    let symbol = self.function.symbol.clone();
                    self.own(&symbol, root);
                }
            }
            Expr::Call { symbol, args } => {
                let callee = self.signatures.get(symbol).cloned();
                let borrowed = |index: usize| {
                    callee
                        .as_ref()
                        .is_some_and(|signature| signature.get(index) == Some(&true))
                };
                let tail = matches!(body, Stmt::Return(returned) if *returned == var);
                for (index, arg) in args.iter().enumerate() {
                    if !borrowed(index) {
                        self.consume(*arg);
                    } else if tail && self.owned(*arg) {
                        // Keep the tail call: the callee takes it owned.
                        self.own(symbol, index);
                    }
                }
            }
            _ => {
                if let Operands::Consumed(vars) = Operands::of_let(expr, self.owned(var)) {
                    for operand in vars {
                        self.consume(operand);
                    }
                }
            }
        }
    }
}

/// Points the direct calls of renamed functions at their workers.
fn rename_calls(stmt: Stmt, workers: &HashMap<Symbol, Symbol>) -> Stmt {
    with_stack(|| rename_calls_unguarded(stmt, workers))
}

fn rename_calls_unguarded(stmt: Stmt, workers: &HashMap<Symbol, Symbol>) -> Stmt {
    let boxed = |stmt: Stmt| Box::new(rename_calls(stmt, workers));
    match stmt {
        Stmt::Let { var, expr, body } => {
            let expr = match expr {
                Expr::Call { symbol, args } => Expr::Call {
                    symbol: workers.get(&symbol).cloned().unwrap_or(symbol),
                    args,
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
                .map(|(key, case)| (key, rename_calls(case, workers)))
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
