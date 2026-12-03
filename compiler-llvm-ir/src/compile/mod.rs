//! The compile step: turning the bitcode (or textual IR) this crate emits into
//! object files, assembly, executables and shared libraries.
//!
//! Two paths, with the same options where they overlap:
//!
//! - [`driver`] (always available): writes the module to disk and runs an
//!   external `clang` or `llc`. Links nothing, uses no `unsafe`, and compiles
//!   for `wasm32-unknown-unknown`, where every call returns an error.
//! - `llvm` (cargo feature `llvm-compile`, off by default): runs LLVM in
//!   process through its C API and a vendored C++ shim, porting Roc's
//!   `vendor/llvm_compile_bindings.zig` and `src/llvm_compile/compile.zig`.
//!
//! The emitted bitcode targets LLVM 22 ([`MIN_LLVM_MAJOR`]); both paths refuse
//! older LLVM releases.

// The only `unsafe` in this module tree is the FFI boundary in
// `llvm::bindings`, which opts out of this lint explicitly.
#![deny(unsafe_code)]

pub mod driver;
#[cfg(feature = "llvm-compile")]
pub mod llvm;

use std::fmt;

/// The oldest LLVM major version that reads the bitcode this crate writes.
pub const MIN_LLVM_MAJOR: u32 = 22;

/// Optimisation level, as clang's `-O` flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum OptLevel {
    O0,
    O1,
    #[default]
    O2,
    O3,
    /// Optimise for size.
    Os,
    /// Optimise aggressively for size.
    Oz,
}

impl OptLevel {
    pub const ALL: &'static [OptLevel] = &[
        OptLevel::O0,
        OptLevel::O1,
        OptLevel::O2,
        OptLevel::O3,
        OptLevel::Os,
        OptLevel::Oz,
    ];

    /// The clang flag (`-O2`, `-Os`, ...).
    pub fn clang_flag(self) -> &'static str {
        match self {
            OptLevel::O0 => "-O0",
            OptLevel::O1 => "-O1",
            OptLevel::O2 => "-O2",
            OptLevel::O3 => "-O3",
            OptLevel::Os => "-Os",
            OptLevel::Oz => "-Oz",
        }
    }

    /// The code generator level clang uses for this level. `llc` only has
    /// these four (`-O0` to `-O3`), and `Os`/`Oz` generate code at the default
    /// level, as in clang.
    pub fn codegen_level(self) -> u8 {
        match self {
            OptLevel::O0 => 0,
            OptLevel::O1 => 1,
            OptLevel::O2 | OptLevel::Os | OptLevel::Oz => 2,
            OptLevel::O3 => 3,
        }
    }
}

impl fmt::Display for OptLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.clang_flag()[1..])
    }
}

/// Relocation model (`LLVMRelocMode`; the variants are in its order, which
/// `llvm::bindings` relies on).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum RelocModel {
    /// The target's default.
    #[default]
    Default,
    Static,
    Pic,
    DynamicNoPic,
    Ropi,
    Rwpi,
    RopiRwpi,
}

impl RelocModel {
    /// The `llc --relocation-model` value; `None` for the default.
    pub fn llc_name(self) -> Option<&'static str> {
        match self {
            RelocModel::Default => None,
            RelocModel::Static => Some("static"),
            RelocModel::Pic => Some("pic"),
            RelocModel::DynamicNoPic => Some("dynamic-no-pic"),
            RelocModel::Ropi => Some("ropi"),
            RelocModel::Rwpi => Some("rwpi"),
            RelocModel::RopiRwpi => Some("ropi-rwpi"),
        }
    }

    /// The clang flags selecting this model.
    pub fn clang_flags(self) -> &'static [&'static str] {
        match self {
            RelocModel::Default => &[],
            RelocModel::Static => &["-fno-pic"],
            RelocModel::Pic => &["-fPIC"],
            RelocModel::DynamicNoPic => &["-mdynamic-no-pic"],
            RelocModel::Ropi => &["-fropi"],
            RelocModel::Rwpi => &["-frwpi"],
            RelocModel::RopiRwpi => &["-fropi", "-frwpi"],
        }
    }
}

/// Code model (`LLVMCodeModel`; the variants are in its order, which
/// `llvm::bindings` relies on).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum CodeModel {
    /// The target's default.
    #[default]
    Default,
    /// The default for JIT compilation. The driver treats it as `Default`.
    JitDefault,
    Tiny,
    Small,
    Kernel,
    Medium,
    Large,
}

impl CodeModel {
    /// The `llc --code-model` / clang `-mcmodel=` value; `None` for the
    /// defaults.
    pub fn name(self) -> Option<&'static str> {
        match self {
            CodeModel::Default | CodeModel::JitDefault => None,
            CodeModel::Tiny => Some("tiny"),
            CodeModel::Small => Some("small"),
            CodeModel::Kernel => Some("kernel"),
            CodeModel::Medium => Some("medium"),
            CodeModel::Large => Some("large"),
        }
    }
}

/// Little-endian bytes of the bitcode words `Builder::to_bitcode` returns.
pub fn bitcode_bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}
