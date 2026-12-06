//! The native target: Gleam to LLVM bitcode, linked by clang.
//!
//! See `docs/native-backend.md`. `lower` turns a typed module into NIR,
//! `reuse` lets dying objects' memory be reused, `borrow` infers borrowed
//! parameters, `rc` inserts reference counting, `unique` skips the checks of
//! resets of unique objects, `llvm` writes bitcode, and `runtime` holds the C
//! runtime the program is linked with.

pub mod bits;
pub mod borrow;
pub mod interp;
pub mod llvm;
pub mod lower;
pub mod nir;
pub mod rc;
pub mod reuse;
pub mod runtime;
pub mod unique;
pub mod validate;

#[cfg(test)]
mod tests;

use crate::ast::{SrcSpan, TypedModule};
use crate::line_numbers::LineNumbers;
use crate::type_::ModuleInterface;
use camino::Utf8Path;
use ecow::EcoString;

#[derive(Debug)]
pub struct ModuleConfig<'a> {
    pub module: &'a TypedModule,
    pub line_numbers: &'a LineNumbers,
    /// The module's source file, relative to its package's root (`echo`
    /// prints it, like the Erlang target).
    pub path: &'a Utf8Path,
    /// The interfaces of the modules of the build, for the constructors of
    /// imported types. Values copied from other modules' constants (read from
    /// the build cache) name their constructors only by name.
    pub modules: &'a im::HashMap<EcoString, ModuleInterface>,
    /// The directory `path` is relative to (the package's root), for debug
    /// info: the bitcode has none without it.
    pub root: Option<&'a Utf8Path>,
}

/// Why a module cannot be compiled for the native target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// A language feature the native target does not support yet.
    Unsupported {
        feature: EcoString,
        location: SrcSpan,
    },
}

/// The NIR of a module, with reference counting.
pub fn module_nir(config: &ModuleConfig<'_>) -> Result<nir::Module, Error> {
    let module = lower::module(config)?;
    check(&module, validate::Phase::BeforeRc);
    let module = reuse::module(module);
    check(&module, validate::Phase::BeforeRc);
    let module = borrow::module(module);
    check(&module, validate::Phase::BeforeRc);
    let module = rc::module(module);
    check(&module, validate::Phase::AfterRc);
    let module = unique::module(module);
    check(&module, validate::Phase::AfterRc);
    Ok(module)
}

/// In debug builds, panics if `module` is not valid NIR for `phase`.
fn check(module: &nir::Module, phase: validate::Phase) {
    if cfg!(debug_assertions)
        && let Err(errors) = validate::module(module, phase)
    {
        panic!(
            "invalid NIR ({phase:?}):\n{}\n\n{module}",
            errors.join("\n")
        );
    }
}

/// The bitcode of a module.
pub fn module_bitcode(config: &ModuleConfig<'_>) -> Result<Vec<u8>, Error> {
    let source = config.root.map(|root| llvm::SourceFile {
        path: config.path.to_string(),
        directory: root.to_string(),
    });
    Ok(llvm::module(&module_nir(config)?, source.as_ref()))
}

/// The bitcode of the entry module: a C `main` calls `gleam_main`, which this
/// defines to call the Gleam function `main` of `module` (it takes no
/// arguments). It also lets C call closures (`gleam_rt_call<n>`) and lists
/// `tests`, functions taking no arguments given as (module, function), in
/// `gleam_rt_tests` for test runners.
///
/// The entry needs a word: a function returning a `Float` (`main` when
/// `main_returns_float`, a test when its flag says so) is called through its
/// `$boxed` wrapper.
pub fn entry_bitcode(
    module: &str,
    main_returns_float: bool,
    tests: &[(EcoString, EcoString, bool)],
) -> Vec<u8> {
    let symbol = |module: &str, name: &str, returns_float: bool| {
        let symbol = function_symbol(module, name);
        if returns_float {
            boxed_symbol(&symbol)
        } else {
            symbol
        }
    };
    let tests: Vec<_> = tests
        .iter()
        .map(|(module, name, returns_float)| {
            let target = symbol(module, name, *returns_float);
            (module.clone(), name.clone(), target)
        })
        .collect();
    llvm::entry(&symbol(module, "main", main_returns_float), &tests)
}

/// The name of a module's bitcode file in the package's `_gleam_artefacts`
/// directory: module `a/b` is `a@b.bc`, like the Erlang target's `a@b.erl`.
pub fn bitcode_file_name(module: &str) -> String {
    format!("{}.bc", module.replace('/', "@"))
}

/// The file in a package's `_gleam_artefacts` directory holding its
/// `gleam.toml`'s `[native]` section, which linking reads (as a dependency's
/// `gleam.toml` is not at hand then).
pub const LINK_CONFIG_FILE_NAME: &str = "native.toml";

/// The file the build writes `runtime::GLEAM_RT_C` to, in the target's build
/// directory (`build/<mode>/native/`).
pub const RUNTIME_C_FILE_NAME: &str = "gleam_rt.c";

/// The file the build writes `runtime::GLEAM_RT_H` to, next to
/// [`RUNTIME_C_FILE_NAME`].
pub const RUNTIME_H_FILE_NAME: &str = "gleam_rt.h";

/// The symbol of the Gleam function `name` in `module`.
pub fn function_symbol(module: &str, name: &str) -> nir::Symbol {
    ecow::eco_format!("{module}.{name}")
}

/// The symbol of the wrapper of the Gleam function `symbol` taking and
/// returning words, for a function with unboxed `Float` parameters or result
/// (see "Float boxing" in the design document). Its module defines it when
/// the function is public or used as a value.
pub fn boxed_symbol(symbol: &str) -> nir::Symbol {
    ecow::eco_format!("{symbol}$boxed")
}

/// The symbol of the [`nir::CustomTypeDesc`] of the custom type `name`
/// defined in `module`.
pub fn custom_type_symbol(module: &str, name: &str) -> nir::Symbol {
    ecow::eco_format!("{module}.{name}$type")
}
