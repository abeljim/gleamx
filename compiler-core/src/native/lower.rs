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
use builder::{FloatWord, FnCtx};
use ecow::{EcoString, eco_format};
use nir::{Expr, Linkage, ObjectLayout, Repr, Stmt, Symbol, Var};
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
        boxed_needed: HashSet::new(),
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
    lowerer.boxed_wrappers();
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
    /// This module's private functions used as values whose `$boxed` wrapper
    /// is needed (public ones always get one, see [`Lowerer::boxed_wrappers`]).
    boxed_needed: HashSet<Symbol>,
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

    /// The line and (byte) column where `span` starts.
    fn location(&self, span: SrcSpan) -> nir::Location {
        let line_numbers = self.config.line_numbers;
        let line = line_numbers.line_number(span.start);
        let line_start = line_numbers
            .line_starts
            .get(line as usize - 1)
            .copied()
            .unwrap_or_default();
        nir::Location {
            line,
            column: span.start.saturating_sub(line_start) + 1,
        }
    }

    /// Runs `lower` with the variables it defines located at `span`.
    fn at<T>(&mut self, span: SrcSpan, lower: impl FnOnce(&mut Self) -> T) -> T {
        let location = self.location(span);
        let outer = std::mem::replace(&mut self.ctx().location, location);
        let result = lower(self);
        self.ctx().location = outer;
        result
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
        self.ctx().location = self.location(function.location);
        self.ctx().returns_float = is_float(&function.return_type);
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
            borrowed_return: None,
            lent: vec![],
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

    /// `let v = expr`, returning `v`. Unboxed `Float` operands of `expr`
    /// that must be words (fields, captures, closure and external arguments,
    /// inspected values) are boxed first, and an unboxed `Float` result of an
    /// expression giving a word (a closure or external call, a constant) is
    /// unboxed (see "Float boxing" in the design document).
    fn let_(&mut self, mut expr: Expr, repr: Repr) -> Var {
        match &mut expr {
            // Raw fields are unboxed `Float`s.
            Expr::Construct {
                fields: vars, raw, ..
            } => {
                let raw = *raw;
                for (index, var) in vars.iter_mut().enumerate() {
                    *var = self.coerce(*var, nir::is_raw(raw, index as u32));
                }
            }
            Expr::MakeClosure { captures: vars, .. }
            | Expr::CallClosure { args: vars, .. }
            | Expr::CallExternal { args: vars, .. } => {
                for var in vars.iter_mut() {
                    *var = self.coerce(*var, false);
                }
            }
            Expr::Inspect { value, .. } => *value = self.coerce(*value, false),
            _ => {}
        }
        if repr != Repr::Float {
            return self.let_word(expr, repr);
        }
        let word = match &expr {
            Expr::CallClosure { .. } | Expr::CallExternal { .. } | Expr::Constant(_) => {
                let boxed = self.let_word(expr, Repr::Boxed);
                return self.coerce(boxed, true);
            }
            Expr::Float(value) => Some(FloatWord::Literal(*value)),
            // A raw field holds no word.
            Expr::Field { index, layout, .. } if layout.is_raw(*index) => None,
            Expr::Field {
                object,
                index,
                layout,
            } => Some(FloatWord::Field {
                object: *object,
                index: *index,
                layout: *layout,
            }),
            _ => None,
        };
        let var = self.let_word(expr, repr);
        if let Some(word) = word {
            let _ = self.ctx().float_words.insert(var, word);
        }
        var
    }

    /// `let v = expr` as it is.
    fn let_word(&mut self, expr: Expr, repr: Repr) -> Var {
        let var = self.new_var(repr);
        self.ctx().frames.push(builder::Frame::Let { var, expr });
        var
    }

    /// An unboxed `Float` literal.
    fn float_literal(&mut self, value: f64) -> Var {
        self.let_(Expr::Float(value), Repr::Float)
    }

    /// `var` as an unboxed `Float` if `float`, else as a word: unboxes a
    /// boxed `Float`, and boxes an unboxed one. Boxing only allocates when no
    /// word holding the `Float` is known (see [`FloatWord`]): a literal is a
    /// static object, a `Float` unboxed from a variable or a field is boxed
    /// in it, and one boxed before is boxed in that box.
    fn coerce(&mut self, var: Var, float: bool) -> Var {
        let is_float = self.ctx().repr(var) == Repr::Float;
        if is_float == float {
            return var;
        }
        if float {
            let unboxed = self.let_word(float_unbox(var), Repr::Float);
            let _ = self.ctx().float_words.insert(unboxed, FloatWord::Var(var));
            return unboxed;
        }
        if let Some(boxed) = self.ctx().float_boxes.get(&var) {
            return *boxed;
        }
        let boxed = match self.ctx().float_words.get(&var).copied() {
            Some(FloatWord::Var(boxed)) => return boxed,
            Some(FloatWord::Literal(value)) => {
                return self.let_word(Expr::Float(value), Repr::Boxed);
            }
            Some(FloatWord::Field {
                object,
                index,
                layout,
            }) => self.let_word(
                Expr::Field {
                    object,
                    index,
                    layout,
                },
                Repr::Boxed,
            ),
            None => self.let_word(float_box(var), Repr::Boxed),
        };
        let _ = self.ctx().float_boxes.insert(var, boxed);
        boxed
    }

    /// The [`FloatSignature`] of the Gleam function `module.name`, from its
    /// declared (generalised) type: a generic function takes and returns
    /// words whatever it is instantiated with. `None` if the function is not
    /// in the module interfaces.
    fn float_signature(&self, module: &str, name: &str) -> Option<FloatSignature> {
        let interface = if module == self.name {
            &self.config.module.type_info
        } else {
            self.config.modules.get(module)?
        };
        FloatSignature::of(&interface.values.get(name)?.type_)
    }

    /// The symbol of the Gleam function `module.name` used as a value.
    /// Closures take and return words, so a function with unboxed `Float`
    /// parameters or result is referred to through its `$boxed` wrapper.
    fn function_value(&mut self, module: &EcoString, name: &EcoString) -> Symbol {
        let symbol = self.symbol(module, name);
        if !self
            .float_signature(module, name)
            .is_some_and(|signature| signature.has_floats())
        {
            return symbol;
        }
        if *module == self.name {
            let _ = self.boxed_needed.insert(symbol.clone());
        }
        super::boxed_symbol(&symbol)
    }

    /// The `$boxed` wrappers of this module's functions with unboxed `Float`
    /// parameters or result: the same function taking and returning words,
    /// for closures (see [`Lowerer::function_value`]). Every public such
    /// function gets one, as other modules may use it as a value, and the
    /// private ones used as values. The wrapper of an external calls the C
    /// function directly.
    fn boxed_wrappers(&mut self) {
        let config = self.config;
        let defined: HashSet<Symbol> = self.functions.iter().map(|f| f.symbol.clone()).collect();
        for function in &config.module.definitions.functions {
            let Some((_, name)) = &function.name else {
                continue;
            };
            let symbol = self.symbol(&self.name, name);
            let params: Vec<Repr> = function
                .arguments
                .iter()
                .map(|argument| self.repr(&argument.type_))
                .collect();
            let result = self.repr(&function.return_type);
            let has_floats = result == Repr::Float || params.contains(&Repr::Float);
            if !has_floats
                || !defined.contains(&symbol)
                || (function.publicity.is_private() && !self.boxed_needed.contains(&symbol))
            {
                continue;
            }
            let linkage = linkage(function.publicity);
            let line = self.line(function.location);
            let boxed = super::boxed_symbol(&symbol);
            let wrapper = match external_native(function) {
                Some((_, c_symbol)) => external_wrapper_function(
                    boxed,
                    linkage,
                    line,
                    params.into_iter().map(uniform).collect(),
                    uniform(result),
                    c_symbol,
                ),
                None => boxed_wrapper_function(boxed, linkage, line, symbol, params, result),
            };
            self.functions.push(wrapper);
        }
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
        let float_boxes = self.ctx().float_boxes.clone();
        let result = lower(self);
        let ctx = self.ctx();
        debug_assert!(result.is_err() || ctx.frames.is_empty());
        ctx.frames = frames;
        ctx.scope = scope;
        ctx.float_boxes = float_boxes;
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
                    "Float" => Repr::Float,
                    "String" | "BitArray" => Repr::Boxed,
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

    /// The constructors of the custom type `module.name`, of this module or
    /// from the interfaces of the build (which have every type's
    /// constructors, also private and opaque ones). `None` for the prelude's
    /// types, none of which has a field declared `Float`.
    fn type_variants(
        &self,
        module: &EcoString,
        name: &EcoString,
    ) -> Option<&[crate::type_::TypeValueConstructor]> {
        if *module == self.name {
            return self.local_constructors(name);
        }
        if module == PRELUDE_MODULE_NAME {
            return None;
        }
        // Every module whose types this one can use is in the build: a
        // missing one would make this module disagree with the type's own
        // about which fields are raw.
        let interface =
            self.config.modules.get(module).unwrap_or_else(|| {
                panic!("module {module} is not among the interfaces of the build")
            });
        interface
            .types_value_constructors
            .get(name)
            .map(|c| c.variants.as_slice())
    }

    /// The raw field mask of the constructor `variant_index` of the custom
    /// type `type_` (or of the type a constructor function returns): see
    /// [`variant_raw`].
    fn constructor_raw(&self, type_: &Arc<Type>, variant_index: u16) -> u64 {
        let type_ = match collapse_links(type_.clone()).as_ref() {
            Type::Fn { return_, .. } => collapse_links(return_.clone()),
            _ => collapse_links(type_.clone()),
        };
        let Type::Named { module, name, .. } = type_.as_ref() else {
            return 0;
        };
        self.type_variants(module, name)
            .and_then(|variants| variants.get(variant_index as usize))
            .map_or(0, variant_raw)
    }

    /// The layout of the record of type `type_` whose field `index` is read.
    /// Exact when the variant is known or all variants have the same layout;
    /// otherwise `index + 1` fields (the count does not change a field's
    /// offset) of which only `index` can be raw: a field shared by the
    /// variants has the same declared type in each.
    fn record_layout(&self, type_: &Arc<Type>, index: u64) -> ObjectLayout {
        let minimum = ObjectLayout::fields(index as u32 + 1);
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
        let Some(variants) = self.type_variants(module, name) else {
            return minimum;
        };
        let layout = |variant: &crate::type_::TypeValueConstructor| ObjectLayout::Fields {
            count: variant.parameters.len() as u32,
            raw: variant_raw(variant),
        };
        let exact = match inferred_variant {
            Some(variant) => variants.get(*variant as usize).map(layout),
            None => match variants.split_first() {
                Some((first, rest)) if rest.iter().all(|c| layout(c) == layout(first)) => {
                    Some(layout(first))
                }
                _ => None,
            },
        };
        match exact {
            Some(layout @ ObjectLayout::Fields { count, .. }) if u64::from(count) > index => layout,
            _ => {
                let index = index as u32;
                let is_raw = variants
                    .iter()
                    .find(|variant| variant.parameters.len() > index as usize)
                    .is_some_and(|variant| nir::is_raw(variant_raw(variant), index));
                ObjectLayout::Fields {
                    count: index + 1,
                    raw: if is_raw { 1 << index } else { 0 },
                }
            }
        }
    }

    /// The symbol of this module's wrapper of a record constructor used as a
    /// function value, emitting the wrapper the first time. `raw` is the
    /// constructor's raw field mask.
    fn constructor_wrapper(
        &mut self,
        module: &EcoString,
        name: &EcoString,
        arity: usize,
        tag: u32,
        raw: u64,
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
            // Closures take words: raw fields are unboxed.
            let mut fields = ctx.params.clone();
            for (index, field) in fields.iter_mut().enumerate() {
                if nir::is_raw(raw, index as u32) {
                    *field = let_in(&mut ctx, float_unbox(*field), Repr::Float);
                }
            }
            let result = ctx.new_var(None, Repr::Boxed);
            let body = ctx.finish(Stmt::Let {
                var: result,
                expr: Expr::Construct { tag, fields, raw },
                body: Box::new(Stmt::Return(result)),
            });
            let line = self.line(location);
            self.functions.push(nir::Function {
                symbol: symbol.clone(),
                linkage: Linkage::Private,
                params: ctx.params,
                vars: ctx.vars,
                body,
                line,
                borrowed: vec![],
                borrowed_return: None,
                lent: vec![],
            });
        }
        Ok(symbol)
    }
}

/// The wrapper of a C external: `let r = call_external "<symbol>"(params);
/// return r`. C takes and returns words: unboxed `Float` parameters are
/// boxed for the call, and an unboxed `Float` result is unboxed.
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
    let mut args = ctx.params.clone();
    for arg in &mut args {
        if ctx.repr(*arg) == Repr::Float {
            *arg = let_in(&mut ctx, float_box(*arg), Repr::Boxed);
        }
    }
    let mut var = let_in(
        &mut ctx,
        Expr::CallExternal {
            symbol: c_symbol,
            args,
        },
        uniform(result),
    );
    if result == Repr::Float {
        var = let_in(&mut ctx, float_unbox(var), Repr::Float);
    }
    let body = ctx.finish(Stmt::Return(var));
    nir::Function {
        symbol,
        linkage,
        params: ctx.params,
        vars: ctx.vars,
        body,
        line,
        borrowed: vec![],
        borrowed_return: None,
        lent: vec![],
    }
}

/// The `$boxed` wrapper of the Gleam function `target`, whose parameters
/// and result have the representations `params` and `result`: it takes and
/// returns words, unboxing the `Float` arguments and boxing a `Float` result.
fn boxed_wrapper_function(
    symbol: Symbol,
    linkage: Linkage,
    line: u32,
    target: Symbol,
    params: Vec<Repr>,
    result: Repr,
) -> nir::Function {
    let mut ctx = FnCtx::new();
    for repr in &params {
        let var = ctx.new_var(None, uniform(*repr));
        ctx.params.push(var);
    }
    let mut args = ctx.params.clone();
    for (arg, repr) in args.iter_mut().zip(&params) {
        if *repr == Repr::Float {
            *arg = let_in(&mut ctx, float_unbox(*arg), Repr::Float);
        }
    }
    let call = Expr::Call {
        symbol: target,
        args,
    };
    let mut var = let_in(&mut ctx, call, result);
    if result == Repr::Float {
        var = let_in(&mut ctx, float_box(var), Repr::Boxed);
    }
    let body = ctx.finish(Stmt::Return(var));
    nir::Function {
        symbol,
        linkage,
        params: ctx.params,
        vars: ctx.vars,
        body,
        line,
        borrowed: vec![],
        borrowed_return: None,
        lent: vec![],
    }
}

/// `let v = expr` in the function `ctx` builds, returning `v`.
fn let_in(ctx: &mut FnCtx, expr: Expr, repr: Repr) -> Var {
    let var = ctx.new_var(None, repr);
    ctx.frames.push(builder::Frame::Let { var, expr });
    var
}

fn float_box(var: Var) -> Expr {
    Expr::Prim {
        op: nir::PrimOp::FloatBox,
        args: vec![var],
    }
}

fn float_unbox(var: Var) -> Expr {
    Expr::Prim {
        op: nir::PrimOp::FloatUnbox,
        args: vec![var],
    }
}

/// The representation of a value of representation `repr` where a word is
/// required: a `Float` is boxed.
fn uniform(repr: Repr) -> Repr {
    match repr {
        Repr::Float => Repr::Boxed,
        repr => repr,
    }
}

/// Which parameters of a function, and whether its result, are `Float`s:
/// those are unboxed in direct calls.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct FloatSignature {
    pub params: Vec<bool>,
    pub result: bool,
}

impl FloatSignature {
    /// The signature of a function type.
    fn of(type_: &Arc<Type>) -> Option<Self> {
        match collapse_links(type_.clone()).as_ref() {
            Type::Fn { arguments, return_ } => Some(FloatSignature {
                params: arguments.iter().map(is_float).collect(),
                result: is_float(return_),
            }),
            _ => None,
        }
    }

    fn has_floats(&self) -> bool {
        self.result || self.params.contains(&true)
    }
}

/// The raw field mask of a constructor: its fields of index below
/// [`nir::MAX_RAW_FIELDS`] whose declared type is `Float` hold raw doubles
/// (see "Float boxing" in the design document). A field whose type is a type
/// parameter is a word, whatever the type is instantiated with.
fn variant_raw(variant: &crate::type_::TypeValueConstructor) -> u64 {
    variant
        .parameters
        .iter()
        .take(nir::MAX_RAW_FIELDS as usize)
        .enumerate()
        .filter(|(_, field)| is_float(&field.type_))
        .fold(0, |raw, (index, _)| raw | 1 << index)
}

fn is_float(type_: &Arc<Type>) -> bool {
    matches!(
        collapse_links(type_.clone()).as_ref(),
        Type::Named { module, name, .. } if module == PRELUDE_MODULE_NAME && name == "Float"
    )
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
