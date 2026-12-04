//! The native target: Gleam to LLVM bitcode, linked by clang.
//!
//! See `docs/native-backend.md`. `lower` turns a typed module into NIR,
//! `rc` inserts reference counting, `llvm` writes bitcode, and `runtime`
//! holds the C runtime the program is linked with.

pub mod interp;
pub mod llvm;
pub mod lower;
pub mod nir;
pub mod rc;
pub mod runtime;
pub mod validate;

#[cfg(test)]
mod tests;

use crate::ast::{SrcSpan, TypedModule};
use crate::line_numbers::LineNumbers;
use camino::Utf8Path;
use ecow::EcoString;

#[derive(Debug)]
pub struct ModuleConfig<'a> {
    pub module: &'a TypedModule,
    pub line_numbers: &'a LineNumbers,
    /// The module's source file.
    pub path: &'a Utf8Path,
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
    let module = rc::module(module);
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
    Ok(llvm::module(&module_nir(config)?))
}

/// The bitcode of the entry module: a C `main` calls `gleam_main`, which this
/// defines to call the Gleam function `main` of `module` (it takes no
/// arguments).
pub fn entry_bitcode(module: &str) -> Vec<u8> {
    llvm::entry(&function_symbol(module, "main"))
}

/// The symbol of the Gleam function `name` in `module`.
pub fn function_symbol(module: &str, name: &str) -> nir::Symbol {
    ecow::eco_format!("{module}.{name}")
}
