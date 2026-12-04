//! Typed AST to NIR: A-normal form, closure conversion, decision trees to
//! switches and join points. Produces NIR without `Dup`/`Drop`.
//!
//! - `builder`: the frames a function's statements are built from.
//! - `expr`: expressions, statements, calls and anonymous functions.
//! - `case`: `case`, `let` and `let assert` decision trees, and guards.
//! - `constant`: module constants and constant expressions.
//! - `bit_array`: bit array expressions, constants and patterns.
//! - `descriptor`: type descriptors, for `echo` and `string.inspect`.

mod bit_array;
mod builder;
mod case;
mod constant;
mod descriptor;
mod expr;

use super::{Error, ModuleConfig, nir};
use crate::ast::{Publicity, SrcSpan, TypedFunction};
use crate::build::Target;
use crate::type_::{Type, collapse_links, prelude::PRELUDE_MODULE_NAME};
use builder::FnCtx;
use ecow::{EcoString, eco_format};
use nir::{Expr, Linkage, Repr, Stmt, Symbol, Var};
use num_bigint::BigInt;
use std::collections::HashSet;
use std::sync::Arc;

type Result<T> = std::result::Result<T, Error>;

/// Objects have at most this many fields (the header's `count` is a byte).
const MAX_FIELDS: usize = 255;

pub fn module(config: &ModuleConfig<'_>) -> Result<nir::Module> {
    let mut lowerer = Lowerer {
        config,
        name: config.module.name.clone(),
        functions: vec![],
        constants: vec![],
        externals: vec![],
        wrappers: HashSet::new(),
        current_function: EcoString::new(),
        closure_counter: 0,
        fns: vec![],
    };
    let definitions = &config.module.definitions;
    for constant in &definitions.constants {
        lowerer.module_constant(constant)?;
    }
    for function in &definitions.functions {
        lowerer.function(function)?;
    }
    export_constant_functions(&mut lowerer);
    let custom_types = lowerer.custom_type_descs();
    Ok(nir::Module {
        name: lowerer.name,
        functions: lowerer.functions,
        constants: lowerer.constants,
        externals: lowerer.externals,
        custom_types,
    })
}

/// Gives public linkage to this module's functions that its constants refer
/// to: other modules copy the values of this module's constants (see
/// `constant`), including references to private functions.
fn export_constant_functions(lowerer: &mut Lowerer<'_>) {
    fn collect(value: &nir::ConstantValue, symbols: &mut HashSet<Symbol>) {
        match value {
            nir::ConstantValue::FunctionRef { symbol, .. } => {
                let _ = symbols.insert(symbol.clone());
            }
            nir::ConstantValue::Object { fields, .. } => {
                for field in fields {
                    collect(field, symbols);
                }
            }
            nir::ConstantValue::Int(_)
            | nir::ConstantValue::Float(_)
            | nir::ConstantValue::String(_)
            | nir::ConstantValue::Nullary { .. }
            | nir::ConstantValue::BitArray { .. }
            | nir::ConstantValue::BigInt(_)
            | nir::ConstantValue::ConstantRef(_) => {}
        }
    }
    let mut symbols = HashSet::new();
    for constant in &lowerer.constants {
        collect(&constant.value, &mut symbols);
    }
    for function in &mut lowerer.functions {
        // Other modules make their own constructor wrappers.
        if symbols.contains(&function.symbol) && !lowerer.wrappers.contains(&function.symbol) {
            function.linkage = Linkage::Public;
        }
    }
}

/// The C file and symbol of a function's `@external(native, file, symbol)`.
///
/// The `@external(native, file, symbol)` of a function, if any.
fn external_native(function: &TypedFunction) -> Option<(EcoString, EcoString)> {
    function
        .external_native
        .as_ref()
        .map(|(file, symbol, _)| (file.clone(), symbol.clone()))
}

pub(super) struct Lowerer<'a> {
    config: &'a ModuleConfig<'a>,
    /// The Gleam module name.
    name: EcoString,
    functions: Vec<nir::Function>,
    constants: Vec<nir::Constant>,
    externals: Vec<nir::External>,
    /// Constructor wrapper functions already emitted.
    wrappers: HashSet<Symbol>,
    /// The top-level Gleam function being lowered, for panics and the names
    /// of anonymous functions.
    current_function: EcoString,
    /// Anonymous functions lowered so far in `current_function`.
    closure_counter: u32,
    /// The functions being lowered: the top-level one, then the anonymous
    /// functions nested in it.
    fns: Vec<FnCtx>,
}

impl Lowerer<'_> {
    fn line(&self, location: SrcSpan) -> u32 {
        self.config.line_numbers.line_number(location.start)
    }

    fn symbol(&self, module: &str, name: &str) -> Symbol {
        super::function_symbol(module, name)
    }

    fn function(&mut self, function: &TypedFunction) -> Result<()> {
        let (_, name) = function.name.as_ref().expect("module function has a name");
        let symbol = self.symbol(&self.name, name);
        let linkage = linkage(function.publicity);
        let line = self.line(function.location);

        if let Some((file, c_symbol)) = external_native(function) {
            self.external_wrapper(symbol, linkage, line, function, file, c_symbol);
            return Ok(());
        }
        // Like the JavaScript target, functions that cannot run on this
        // target are left out: the type checker only allows them to be
        // private and used by code that cannot run on it either, such as the
        // Gleam body of a function with a native external.
        if function.body.is_empty() || !function.implementations.supports(Target::Native) {
            return Ok(());
        }

        self.current_function = name.clone();
        self.closure_counter = 0;
        self.fns.push(FnCtx::new());
        for argument in &function.arguments {
            let repr = self.repr(&argument.type_);
            let var = self.ctx().new_var(None, repr);
            self.ctx().params.push(var);
            if let Some(name) = argument.get_variable_name() {
                self.ctx().bind(name, var);
            }
        }
        let body = self.body(&function.body, expr::Cont::Return)?;
        let ctx = self.fns.pop().expect("function context");
        self.functions.push(nir::Function {
            symbol,
            linkage,
            params: ctx.params,
            vars: ctx.vars,
            body,
            line,
            borrowed: vec![],
        });
        Ok(())
    }

    /// The Gleam-ABI wrapper of a C external: it calls the C function, which
    /// borrows its arguments, and returns the result.
    fn external_wrapper(
        &mut self,
        symbol: Symbol,
        linkage: Linkage,
        line: u32,
        function: &TypedFunction,
        file: EcoString,
        c_symbol: EcoString,
    ) {
        let reprs = function
            .arguments
            .iter()
            .map(|argument| self.repr(&argument.type_))
            .collect();
        let return_repr = self.repr(&function.return_type);
        self.functions.push(external_wrapper_function(
            symbol,
            linkage,
            line,
            reprs,
            return_repr,
            c_symbol.clone(),
        ));
        if !self.externals.iter().any(|e| e.symbol == c_symbol) {
            self.externals.push(nir::External {
                symbol: c_symbol,
                arity: function.arguments.len() as u32,
                file,
            });
        }
    }

    /// The function being lowered.
    fn ctx(&mut self) -> &mut FnCtx {
        self.fns.last_mut().expect("inside a function")
    }

    fn new_var(&mut self, repr: Repr) -> Var {
        self.ctx().new_var(None, repr)
    }

    /// `let v = expr`, returning `v`.
    fn let_(&mut self, expr: Expr, repr: Repr) -> Var {
        let var = self.new_var(repr);
        self.ctx().frames.push(builder::Frame::Let { var, expr });
        var
    }

    /// An `Int` literal: a fixnum (`Immediate`), or a static `BIGINT` when it
    /// is outside the fixnum range.
    fn int_literal(&mut self, value: &BigInt) -> Var {
        match nir::fixnum_value(value) {
            Some(n) => self.let_(Expr::Int(n), Repr::Immediate),
            None => self.let_(Expr::BigInt(value.clone()), Repr::Any),
        }
    }

    fn finish(&mut self, tail: Stmt) -> Stmt {
        self.ctx().finish(tail)
    }

    /// Lower a branch of the current function: `lower` starts with no frames
    /// and must return a finished statement. The scope is restored afterwards.
    fn branch(&mut self, lower: impl FnOnce(&mut Self) -> Result<Stmt>) -> Result<Stmt> {
        let frames = std::mem::take(&mut self.ctx().frames);
        let scope = self.ctx().scope.clone();
        let result = lower(self);
        let ctx = self.ctx();
        debug_assert!(result.is_err() || ctx.frames.is_empty());
        ctx.frames = frames;
        ctx.scope = scope;
        result
    }

    /// The variable a Gleam local variable is bound to, capturing it from the
    /// enclosing functions if needed.
    fn lookup(&mut self, name: &EcoString) -> Var {
        let depth = self.fns.len() - 1;
        self.lookup_at(depth, name)
            .unwrap_or_else(|| panic!("unbound variable {name}"))
    }

    fn lookup_at(&mut self, depth: usize, name: &EcoString) -> Option<Var> {
        let ctx = self.fns.get(depth).expect("function context");
        if let Some(var) = ctx.scope.get(name) {
            return Some(*var);
        }
        if let Some(capture) = ctx.captures.iter().find(|c| &c.name == name) {
            return Some(capture.inner);
        }
        if depth == 0 || ctx.closure.is_none() {
            return None;
        }
        let outer = self.lookup_at(depth - 1, name)?;
        let repr = self
            .fns
            .get(depth - 1)
            .expect("function context")
            .repr(outer);
        let ctx = self.fns.get_mut(depth).expect("function context");
        let inner = ctx.new_var(Some(name.clone()), repr);
        ctx.captures.push(builder::Capture {
            name: name.clone(),
            outer,
            inner,
        });
        Some(inner)
    }

    /// The representation of values of a type, see "Reference counting" in
    /// the design document. `Any` whenever we cannot be sure.
    fn repr(&self, type_: &Arc<Type>) -> Repr {
        match collapse_links(type_.clone()).as_ref() {
            Type::Fn { .. } => Repr::Boxed,
            Type::Tuple { elements } if elements.is_empty() => Repr::Immediate,
            Type::Tuple { .. } => Repr::Boxed,
            Type::Var { .. } => Repr::Any,
            Type::Named { module, name, .. } if module == PRELUDE_MODULE_NAME => {
                match name.as_str() {
                    // An `Int` is a fixnum or a pointer to a `BIGINT`.
                    "Int" => Repr::Any,
                    "UtfCodepoint" | "Bool" | "Nil" => Repr::Immediate,
                    "Float" | "String" | "BitArray" => Repr::Boxed,
                    // `Ok` and `Error` both have a field.
                    "Result" => Repr::Boxed,
                    _ => Repr::Any,
                }
            }
            Type::Named { module, name, .. } if *module == self.name => {
                let Some(constructors) = self.local_constructors(name) else {
                    return Repr::Any;
                };
                if constructors.is_empty() {
                    // An external type.
                    Repr::Any
                } else if constructors.iter().all(|c| c.parameters.is_empty()) {
                    Repr::Immediate
                } else if constructors.iter().all(|c| !c.parameters.is_empty()) {
                    Repr::Boxed
                } else {
                    Repr::Any
                }
            }
            Type::Named { .. } => Repr::Any,
        }
    }

    /// The constructors of a type defined in this module.
    fn local_constructors(
        &self,
        name: &EcoString,
    ) -> Option<&[crate::type_::TypeValueConstructor]> {
        self.config
            .module
            .type_info
            .types_value_constructors
            .get(name)
            .map(|c| c.variants.as_slice())
    }

    /// The number of fields of the record of type `type_` whose field `index`
    /// is read. Exact when the variant is known or all variants have the same
    /// number of fields; for types of other modules it is not known here and
    /// `index + 1` is used: the count does not change a field's offset.
    fn record_field_count(&self, type_: &Arc<Type>, index: u64) -> u32 {
        let minimum = index as u32 + 1;
        let type_ = collapse_links(type_.clone());
        let Type::Named {
            module,
            name,
            inferred_variant,
            ..
        } = type_.as_ref()
        else {
            return minimum;
        };
        if *module != self.name {
            return minimum;
        }
        let Some(constructors) = self.local_constructors(name) else {
            return minimum;
        };
        let count = match inferred_variant {
            Some(variant) => constructors
                .get(*variant as usize)
                .map(|c| c.parameters.len()),
            None => match constructors.split_first() {
                Some((first, rest))
                    if rest
                        .iter()
                        .all(|c| c.parameters.len() == first.parameters.len()) =>
                {
                    Some(first.parameters.len())
                }
                _ => None,
            },
        };
        count.map_or(minimum, |count| (count as u32).max(minimum))
    }

    /// The symbol of this module's wrapper of a record constructor used as a
    /// function value, emitting the wrapper the first time.
    fn constructor_wrapper(
        &mut self,
        module: &EcoString,
        name: &EcoString,
        arity: usize,
        tag: u32,
        location: SrcSpan,
    ) -> Result<Symbol> {
        check_field_count(arity, "a constructor", location)?;
        let symbol = eco_format!("{}.${module}.{name}", self.name);
        if self.wrappers.insert(symbol.clone()) {
            let mut ctx = FnCtx::new();
            // The wrapper is shared by all instantiations of the constructor's
            // type, so its parameters are `Any`.
            for _ in 0..arity {
                let var = ctx.new_var(None, Repr::Any);
                ctx.params.push(var);
            }
            let result = ctx.new_var(None, Repr::Boxed);
            let body = Stmt::Let {
                var: result,
                expr: Expr::Construct {
                    tag,
                    fields: ctx.params.clone(),
                },
                body: Box::new(Stmt::Return(result)),
            };
            let line = self.line(location);
            self.functions.push(nir::Function {
                symbol: symbol.clone(),
                linkage: Linkage::Private,
                params: ctx.params,
                vars: ctx.vars,
                body,
                line,
                borrowed: vec![],
            });
        }
        Ok(symbol)
    }
}

/// The wrapper of a C external: `let r = call_external "<symbol>"(params);
/// return r`.
pub(crate) fn external_wrapper_function(
    symbol: Symbol,
    linkage: Linkage,
    line: u32,
    params: Vec<Repr>,
    result: Repr,
    c_symbol: Symbol,
) -> nir::Function {
    let mut ctx = FnCtx::new();
    for repr in params {
        let var = ctx.new_var(None, repr);
        ctx.params.push(var);
    }
    let var = ctx.new_var(None, result);
    let body = Stmt::Let {
        var,
        expr: Expr::CallExternal {
            symbol: c_symbol,
            args: ctx.params.clone(),
        },
        body: Box::new(Stmt::Return(var)),
    };
    nir::Function {
        symbol,
        linkage,
        params: ctx.params,
        vars: ctx.vars,
        body,
        line,
        borrowed: vec![],
    }
}

fn linkage(publicity: Publicity) -> Linkage {
    if publicity.is_private() {
        Linkage::Private
    } else {
        Linkage::Public
    }
}

fn check_field_count(count: usize, what: &str, location: SrcSpan) -> Result<()> {
    if count > MAX_FIELDS {
        Err(Error::Unsupported {
            feature: eco_format!("{what} with more than {MAX_FIELDS} fields"),
            location,
        })
    } else {
        Ok(())
    }
}

/// The constant of an `Int` literal.
fn int_constant(value: &BigInt) -> nir::ConstantValue {
    match nir::fixnum_value(value) {
        Some(n) => nir::ConstantValue::Int(n),
        None => nir::ConstantValue::BigInt(value.clone()),
    }
}

/// The contents of a string literal: the typed AST keeps escape sequences as
/// written.
fn string_literal(value: &EcoString) -> EcoString {
    crate::strings::convert_string_escape_chars(value)
}

/// The tag of a record constructor: its index, except for `Bool` whose
/// `False` is 0 and `True` is 1.
fn constructor_tag(module: &str, name: &str, variant_index: u16) -> u32 {
    if module == PRELUDE_MODULE_NAME && name == "True" {
        1
    } else if module == PRELUDE_MODULE_NAME && name == "False" {
        0
    } else {
        variant_index as u32
    }
}

fn is_bool(type_: &Arc<Type>) -> bool {
    matches!(
        collapse_links(type_.clone()).as_ref(),
        Type::Named { module, name, .. } if module == PRELUDE_MODULE_NAME && name == "Bool"
    )
}

fn tuple_arity(type_: &Arc<Type>) -> u32 {
    match collapse_links(type_.clone()).as_ref() {
        Type::Tuple { elements } => elements.len() as u32,
        _ => panic!("tuple index on a non-tuple type"),
    }
}
