//! Compiling bitcode in process through LLVM (cargo feature `llvm-compile`).
//!
//! The pipeline is a port of Roc's `src/llvm_compile/compile.zig`
//! (`emitMergedBitcodeModulesToObject`; roc-lang/roc @
//! 4962c6b3f15027bb55c52c438d46b2333b9cbcea): parse each bitcode module in
//! one context, link them, set the target triple and data layout, verify,
//! run global dead code elimination, create the target machine, and emit an
//! object file to memory or to files. [`bindings`] holds the LLVM C API and
//! shim declarations and the safe RAII types the pipeline is built from; use
//! them directly for anything the pipeline does not do.
//!
//! What the Roc driver does and this port does not: selecting, merging and
//! pruning Roc's builtin bitcode (`selectBuiltinBitcode`,
//! `linkBuiltinPayload`, `pruneBuiltinModule`, `cleanMergedBuiltinDefinitions`),
//! the in-process loader's needs (`markDefinitionsDsoLocal`, the PIC and
//! libcall overrides of `compileBitcodeModulesToObject`), the platform `i128`
//! ABI helpers, and its developer diagnostics and keep-file build options.
//! Their generic parts are here: [`GlobalDce::InternalizeExcept`] is
//! `pruneBuiltinModule`'s internalisation followed by `runGlobalDCE`, and the
//! [`bindings`] types expose every call those functions make (visibility,
//! alias replacement, attribute removal, global deletion).
//!
//! Differences from `compile.zig`: the module is verified before any pass
//! runs (and again after internalisation), so invalid input never reaches
//! LLVM's passes; the triple defaults to the module's own; and the data
//! layout is taken from the target machine, so a module can be compiled for
//! another target than the one it was built for.

pub mod bindings;

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use self::bindings::{
    CodeGenOptLevel, Context, EmitOptions, EmitReport, FloatAbi, GlobalMut, Linkage, Module,
    TargetMachine, TargetMachineOptions,
};
use super::{CodeModel, OptLevel, RelocModel};

/// Errors from the in-process compile step.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no bitcode modules to compile")]
    NoBitcodeModules,
    #[error("the {what} contains a nul byte")]
    InteriorNul { what: &'static str },
    #[error("path is not valid UTF-8: {}", .0.display())]
    NonUtf8Path(PathBuf),
    #[error("could not parse bitcode module {name}: {message}")]
    BitcodeParse { name: String, message: String },
    #[error("cannot link modules that belong to different LLVM contexts")]
    ContextMismatch,
    #[error("could not link modules: {message}")]
    Link { message: String },
    #[error("LLVM does not support target {triple}: {message}")]
    UnsupportedTriple { triple: String, message: String },
    #[error("LLVM could not create a target machine for {triple}")]
    CreateTargetMachine { triple: String },
    #[error("the module failed LLVM's verifier:\n{message}")]
    Verify { message: String },
    #[error("LLVM could not emit the object: {message}")]
    Emit { message: String },
}

/// Where the target triple comes from (`use_module_target_triple` in Roc's
/// `CompileOptions`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum TripleSource {
    /// The first module's triple, or the host's when it has none.
    #[default]
    Module,
    /// The host's default triple (`LLVMGetDefaultTargetTriple`).
    Host,
    /// This triple.
    Explicit(String),
}

/// Where the data layout comes from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum DataLayoutSource {
    /// The target machine's layout, replacing the module's.
    #[default]
    TargetMachine,
    /// Keep the linked module's layout.
    Module,
    /// This layout string.
    Explicit(String),
}

/// Global dead code elimination before code generation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum GlobalDce {
    /// No elimination.
    #[default]
    Off,
    /// Run `GlobalDCE` as is: only unused globals with local linkage go.
    Run,
    /// Give every function, global variable and alias definition not named
    /// here internal linkage, then run `GlobalDCE`, so whatever these roots
    /// do not reach is removed (Roc's `pruneBuiltinModule` + `runGlobalDCE`).
    InternalizeExcept(Vec<String>),
}

/// Options for [`compile_to_object`] and [`compile_to_files`] (Roc's
/// `CompileOptions` plus every target machine option the bindings expose).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompileOptions {
    pub triple: TripleSource,
    pub data_layout: DataLayoutSource,
    /// Target CPU; `None` is the target's default.
    pub cpu: Option<String>,
    /// LLVM feature string (`+avx2,-sse4a`); `None` is the CPU's.
    pub features: Option<String>,
    pub reloc_model: RelocModel,
    pub code_model: CodeModel,
    /// Place each function in its own section.
    pub function_sections: bool,
    /// Place each global variable in its own section.
    pub data_sections: bool,
    pub float_abi: FloatAbi,
    pub abi_name: Option<String>,
    pub emulated_tls: bool,
    pub global_dce: GlobalDce,
    /// Optimisation level, debug mode, sanitizers, extra outputs, ... The code
    /// generator level follows `emit.opt_level` as in clang.
    pub emit: EmitOptions,
}

impl Default for CompileOptions {
    fn default() -> Self {
        CompileOptions {
            triple: TripleSource::default(),
            data_layout: DataLayoutSource::default(),
            cpu: None,
            features: None,
            reloc_model: RelocModel::Default,
            code_model: CodeModel::Default,
            function_sections: true,
            data_sections: true,
            float_abi: FloatAbi::Default,
            abi_name: None,
            emulated_tls: false,
            global_dce: GlobalDce::Off,
            emit: EmitOptions::default(),
        }
    }
}

/// Compiles bitcode modules into one object file and returns its bytes
/// (`emitMergedBitcodeModulesToObject`). `emit.bin_path` is ignored; the
/// other output paths in `options.emit` are written too.
pub fn compile_to_object(bitcodes: &[&[u8]], options: &CompileOptions) -> Result<Vec<u8>, Error> {
    with_prepared_module(bitcodes, options, |module, machine| {
        let (object, _) = machine.emit_object_to_memory(module, &options.emit)?;
        Ok(object.to_vec())
    })
}

/// Compiles bitcode modules and writes the outputs `options.emit` names
/// (object, assembly, optimised IR, bitcode).
pub fn compile_to_files(bitcodes: &[&[u8]], options: &CompileOptions) -> Result<EmitReport, Error> {
    with_prepared_module(bitcodes, options, |module, machine| {
        machine.emit_to_file(module, &options.emit)
    })
}

/// `compileBitcodeToObject` from `llvm_compile_bindings.zig`: one module, an
/// explicit triple, written to `output_path` with Roc's emit defaults.
pub fn compile_bitcode_to_object(
    bitcode: &[u8],
    triple: &str,
    cpu: Option<&str>,
    features: Option<&str>,
    output_path: &Path,
    opt_level: OptLevel,
    is_debug: bool,
) -> Result<(), Error> {
    let options = CompileOptions {
        triple: TripleSource::Explicit(triple.to_owned()),
        cpu: cpu.map(str::to_owned),
        features: features.map(str::to_owned),
        emit: EmitOptions {
            is_debug,
            opt_level,
            bin_path: Some(output_path.to_path_buf()),
            ..EmitOptions::default()
        },
        ..CompileOptions::default()
    };
    compile_to_files(&[bitcode], &options).map(|_| ())
}

/// Runs the pipeline up to emission and hands the module and target machine
/// to `emit`.
fn with_prepared_module<R>(
    bitcodes: &[&[u8]],
    options: &CompileOptions,
    emit: impl FnOnce(&mut Module<'_>, &mut TargetMachine) -> Result<R, Error>,
) -> Result<R, Error> {
    let Some((first, rest)) = bitcodes.split_first() else {
        return Err(Error::NoBitcodeModules);
    };
    bindings::initialize_all_targets();

    let context = Context::new();
    let mut module = context.parse_bitcode(first, "bitcode_0")?;
    for (index, bitcode) in rest.iter().enumerate() {
        let next = context.parse_bitcode(bitcode, &format!("bitcode_{}", index + 1))?;
        module.link(next)?;
    }

    let triple = match &options.triple {
        TripleSource::Explicit(triple) => triple.clone(),
        TripleSource::Host => bindings::default_target_triple(),
        TripleSource::Module => match module.target_triple() {
            triple if triple.is_empty() => bindings::default_target_triple(),
            triple => triple,
        },
    };
    if module.target_triple() != triple {
        module.set_target_triple(&triple)?;
    }

    let mut machine = TargetMachine::new(&TargetMachineOptions {
        triple,
        cpu: options.cpu.clone(),
        features: options.features.clone(),
        opt_level: CodeGenOptLevel::from(options.emit.opt_level),
        reloc_model: options.reloc_model,
        code_model: options.code_model,
        function_sections: options.function_sections,
        data_sections: options.data_sections,
        float_abi: options.float_abi,
        abi_name: options.abi_name.clone(),
        emulated_tls: options.emulated_tls,
    })?;

    match &options.data_layout {
        DataLayoutSource::TargetMachine => module.set_data_layout(&machine.data_layout())?,
        DataLayoutSource::Module => {}
        DataLayoutSource::Explicit(layout) => module.set_data_layout(layout)?,
    }

    module.verify()?;

    match &options.global_dce {
        GlobalDce::Off => {}
        GlobalDce::Run => module.run_global_dce(),
        GlobalDce::InternalizeExcept(roots) => {
            let roots: HashSet<&[u8]> = roots.iter().map(|root| root.as_bytes()).collect();
            internalize_except(&mut module, &roots);
            module.verify()?;
            module.run_global_dce();
        }
    }

    emit(&mut module, &mut machine)
}

/// Gives every definition (and alias) whose name is not in `roots` internal
/// linkage, the linkage part of Roc's `pruneBuiltinModule`. Declarations are
/// left alone (a declaration cannot be local), as are definitions that are
/// local already and LLVM's own `llvm.*` globals (`llvm.used`,
/// `llvm.global_ctors`, ...).
pub fn internalize_except(module: &mut Module<'_>, roots: &HashSet<&[u8]>) {
    fn walk(mut cursor: Option<GlobalMut<'_>>, roots: &HashSet<&[u8]>) {
        while let Some(mut global) = cursor {
            let global_ref = global.as_ref();
            let keep = global_ref.is_declaration()
                || global_ref.linkage().is_local()
                || global_ref.name().starts_with(b"llvm.")
                || roots.contains(global_ref.name());
            if !keep {
                global.set_linkage(Linkage::Internal);
            }
            cursor = global.next();
        }
    }
    walk(module.first_alias_mut(), roots);
    walk(module.first_function_mut(), roots);
    walk(module.first_global_mut(), roots);
}
