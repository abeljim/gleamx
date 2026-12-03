//! LLVM C API bindings for compiling bitcode to object code, and safe RAII
//! wrappers over them.
//!
//! Ported from Roc's `vendor/llvm_compile_bindings.zig` (roc-lang/roc @
//! 4962c6b3f15027bb55c52c438d46b2333b9cbcea), which is adapted from the Zig
//! compiler (https://codeberg.org/ziglang/zig) and MIT licensed. The `ZigLLVM*`
//! functions are implemented by the vendored C++ shim in `llvm-shim/`, which
//! `build.rs` compiles when the `llvm-compile` feature is on.
//!
//! This is the only module of the crate that uses `unsafe`. The `extern "C"`
//! declarations are written by hand against the LLVM 22 C API headers
//! (`llvm-c/Core.h`, `BitReader.h`, `Linker.h`, `Analysis.h`, `Target.h`,
//! `TargetMachine.h`) and `llvm-shim/zig_llvm.h`; they are private. The public
//! types own their LLVM objects and free them in `Drop`:
//!
//! - [`Context`] (`LLVMContextRef`) also captures the context's diagnostics,
//!   so a bitcode or link error becomes an [`Error`] instead of LLVM's default
//!   handler printing it and exiting the process.
//! - [`Module`] (`LLVMModuleRef`) borrows its context. [`Module::link`] takes
//!   the source module by value, because `LLVMLinkModules2` destroys it: a
//!   module cannot be used after it has been linked into another one.
//! - [`MemoryBuffer`] (`LLVMMemoryBufferRef`) borrows the bytes it wraps.
//! - [`TargetMachine`] (`LLVMTargetMachineRef`).
//! - [`ObjectBuffer`] (an object emitted to memory by the shim).
//!
//! Differences from the Zig bindings:
//!
//! - Every message LLVM allocates is freed: `LLVMVerifyModule` allocates one
//!   even on success, and the Zig pipeline leaked the memory buffer after a
//!   successful `LLVMParseBitcodeInContext2` (which does not take ownership of
//!   it).
//! - `ZigLLVMSetMemoryIntrinsicStoreLimit` is not exposed on its own: it sets
//!   a process-wide LLVM option, so emission takes a global lock and applies
//!   [`EmitOptions::memory_intrinsic_store_limit`] inside it (the shim also
//!   writes the process-wide `TimePassesIsEnabled` while emitting).
//! - Added C API calls the Zig file does not declare:
//!   `LLVMContextSetDiagnosticHandler`, `LLVMGetDiagInfoDescription`,
//!   `LLVMGetDiagInfoSeverity`, `LLVMGetNamedFunction`, `LLVMGetVisibility`,
//!   `LLVMGetFirstUse`, `LLVMPrintModuleToString`,
//!   `LLVMCreateTargetDataLayout`, `LLVMCopyStringRepOfTargetData` and
//!   `LLVMDisposeTargetData`.
//! - `Value` is split into [`GlobalRef`] (shared, read-only, `Copy`) and
//!   [`GlobalMut`] (a cursor holding the module's exclusive borrow), so a
//!   global cannot be modified, or used after `LLVMDeleteGlobal`, while
//!   another handle to it is alive. `LLVMDeleteGlobal` is only called on
//!   variables without uses.
//! - `IrOptimizationLevel` (Oz, O3, O0) is the crate's [`OptLevel`]; the shim's
//!   enum gained O1, O2 and Os for it. `CodeGenOptLevel` follows clang's
//!   pairing with each `-O` level, which matches Zig's `toCodeGenOptLevel`.
//! - `compileBitcodeToObject` lives in the pipeline (`super`) as
//!   `compile_bitcode_to_object`.

#![allow(unsafe_code)]

use std::cell::RefCell;
use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_void};
use std::marker::PhantomData;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::ptr::{self, NonNull};
use std::sync::{Mutex, Once};

use super::Error;
use crate::compile::{CodeModel, OptLevel, RelocModel};

/// The raw C declarations. Nothing outside this file sees them.
mod ffi {
    use std::ffi::{c_char, c_int, c_uint, c_void};
    use std::marker::{PhantomData, PhantomPinned};

    macro_rules! opaque {
        ($($name:ident),* $(,)?) => {$(
            #[repr(C)]
            pub struct $name {
                _data: [u8; 0],
                _marker: PhantomData<(*mut u8, PhantomPinned)>,
            }
        )*};
    }

    opaque!(
        LLVMOpaqueContext,
        LLVMOpaqueModule,
        LLVMOpaqueMemoryBuffer,
        LLVMOpaqueValue,
        LLVMOpaqueUse,
        LLVMOpaqueDiagnosticInfo,
        LLVMTarget,
        LLVMOpaqueTargetMachine,
        LLVMOpaqueTargetData,
    );

    /// `LLVMBool`: zero is false. Compare with 0, never with 1.
    pub type LLVMBool = c_int;

    /// `LLVMDiagnosticHandler`.
    pub type LLVMDiagnosticHandler =
        Option<unsafe extern "C" fn(info: *mut LLVMOpaqueDiagnosticInfo, context: *mut c_void)>;

    /// `LLVMVerifierFailureAction::LLVMReturnStatusAction`.
    pub const LLVM_RETURN_STATUS_ACTION: c_int = 2;

    /// `struct ZigLLVMCoverageOptions` (`llvm-shim/zig_llvm.h`).
    #[repr(C)]
    pub struct ZigLLVMCoverageOptions {
        pub coverage_type: c_int,
        pub indirect_calls: bool,
        pub trace_bb: bool,
        pub trace_cmp: bool,
        pub trace_div: bool,
        pub trace_gep: bool,
        pub use_8bit_counters: bool,
        pub trace_pc: bool,
        pub trace_pc_guard: bool,
        pub inline_8bit_counters: bool,
        pub inline_bool_flag: bool,
        pub pc_table: bool,
        pub no_prune: bool,
        pub stack_depth: bool,
        pub trace_loads: bool,
        pub trace_stores: bool,
        pub collect_control_flow: bool,
    }

    /// `struct ZigLLVMEmitOptions` (`llvm-shim/zig_llvm.h`).
    #[repr(C)]
    pub struct ZigLLVMEmitOptions {
        pub is_debug: bool,
        pub ir_opt_level: c_int,
        pub time_report_out: *mut *mut c_char,
        pub tsan: bool,
        pub sancov: bool,
        pub lto: c_int,
        pub allow_fast_isel: bool,
        pub allow_machine_outliner: bool,
        pub asm_filename: *const c_char,
        pub bin_filename: *const c_char,
        pub llvm_ir_filename: *const c_char,
        pub bitcode_filename: *const c_char,
        pub coverage: ZigLLVMCoverageOptions,
        pub no_target_libcalls: bool,
        pub lower_memory_intrinsics_to_loops: bool,
    }

    unsafe extern "C" {
        // llvm-c/Core.h: memory buffers
        pub fn LLVMCreateMemoryBufferWithMemoryRange(
            input_data: *const c_char,
            input_data_length: usize,
            buffer_name: *const c_char,
            requires_null_terminator: LLVMBool,
        ) -> *mut LLVMOpaqueMemoryBuffer;
        pub fn LLVMDisposeMemoryBuffer(buffer: *mut LLVMOpaqueMemoryBuffer);

        // llvm-c/Core.h: contexts and diagnostics
        pub fn LLVMContextCreate() -> *mut LLVMOpaqueContext;
        pub fn LLVMContextDispose(context: *mut LLVMOpaqueContext);
        pub fn LLVMContextSetDiagnosticHandler(
            context: *mut LLVMOpaqueContext,
            handler: LLVMDiagnosticHandler,
            diagnostic_context: *mut c_void,
        );
        pub fn LLVMGetDiagInfoDescription(info: *mut LLVMOpaqueDiagnosticInfo) -> *mut c_char;
        pub fn LLVMGetDiagInfoSeverity(info: *mut LLVMOpaqueDiagnosticInfo) -> c_int;
        pub fn LLVMDisposeMessage(message: *mut c_char);

        // llvm-c/BitReader.h
        pub fn LLVMParseBitcodeInContext2(
            context: *mut LLVMOpaqueContext,
            buffer: *mut LLVMOpaqueMemoryBuffer,
            out_module: *mut *mut LLVMOpaqueModule,
        ) -> LLVMBool;

        // llvm-c/Core.h: modules
        pub fn LLVMDisposeModule(module: *mut LLVMOpaqueModule);
        pub fn LLVMSetTarget(module: *mut LLVMOpaqueModule, triple: *const c_char);
        pub fn LLVMGetTarget(module: *mut LLVMOpaqueModule) -> *const c_char;
        pub fn LLVMSetDataLayout(module: *mut LLVMOpaqueModule, data_layout: *const c_char);
        pub fn LLVMGetDataLayoutStr(module: *mut LLVMOpaqueModule) -> *const c_char;
        pub fn LLVMPrintModuleToString(module: *mut LLVMOpaqueModule) -> *mut c_char;
        pub fn LLVMGetFirstFunction(module: *mut LLVMOpaqueModule) -> *mut LLVMOpaqueValue;
        pub fn LLVMGetNextFunction(function: *mut LLVMOpaqueValue) -> *mut LLVMOpaqueValue;
        pub fn LLVMGetFirstGlobal(module: *mut LLVMOpaqueModule) -> *mut LLVMOpaqueValue;
        pub fn LLVMGetNextGlobal(global: *mut LLVMOpaqueValue) -> *mut LLVMOpaqueValue;
        pub fn LLVMGetFirstGlobalAlias(module: *mut LLVMOpaqueModule) -> *mut LLVMOpaqueValue;
        pub fn LLVMGetNextGlobalAlias(alias: *mut LLVMOpaqueValue) -> *mut LLVMOpaqueValue;
        pub fn LLVMGetNamedGlobal(
            module: *mut LLVMOpaqueModule,
            name: *const c_char,
        ) -> *mut LLVMOpaqueValue;
        pub fn LLVMGetNamedFunction(
            module: *mut LLVMOpaqueModule,
            name: *const c_char,
        ) -> *mut LLVMOpaqueValue;

        // llvm-c/Linker.h
        pub fn LLVMLinkModules2(
            dest: *mut LLVMOpaqueModule,
            src: *mut LLVMOpaqueModule,
        ) -> LLVMBool;

        // llvm-c/Analysis.h
        pub fn LLVMVerifyModule(
            module: *mut LLVMOpaqueModule,
            action: c_int,
            out_message: *mut *mut c_char,
        ) -> LLVMBool;

        // llvm-c/Core.h: values
        pub fn LLVMGetValueName2(value: *mut LLVMOpaqueValue, length: *mut usize) -> *const c_char;
        pub fn LLVMIsDeclaration(global: *mut LLVMOpaqueValue) -> LLVMBool;
        pub fn LLVMSetLinkage(global: *mut LLVMOpaqueValue, linkage: c_int);
        pub fn LLVMGetLinkage(global: *mut LLVMOpaqueValue) -> c_int;
        pub fn LLVMSetVisibility(global: *mut LLVMOpaqueValue, visibility: c_int);
        pub fn LLVMGetVisibility(global: *mut LLVMOpaqueValue) -> c_int;
        pub fn LLVMAliasGetAliasee(alias: *mut LLVMOpaqueValue) -> *mut LLVMOpaqueValue;
        pub fn LLVMReplaceAllUsesWith(old: *mut LLVMOpaqueValue, new: *mut LLVMOpaqueValue);
        pub fn LLVMRemoveStringAttributeAtIndex(
            function: *mut LLVMOpaqueValue,
            index: c_uint,
            key: *const c_char,
            key_length: c_uint,
        );
        pub fn LLVMDeleteGlobal(global: *mut LLVMOpaqueValue);
        pub fn LLVMGetFirstUse(value: *mut LLVMOpaqueValue) -> *mut LLVMOpaqueUse;

        // llvm-c/TargetMachine.h and llvm-c/Target.h
        pub fn LLVMGetTargetFromTriple(
            triple: *const c_char,
            target: *mut *mut LLVMTarget,
            error_message: *mut *mut c_char,
        ) -> LLVMBool;
        pub fn LLVMDisposeTargetMachine(machine: *mut LLVMOpaqueTargetMachine);
        pub fn LLVMGetDefaultTargetTriple() -> *mut c_char;
        pub fn LLVMCreateTargetDataLayout(
            machine: *mut LLVMOpaqueTargetMachine,
        ) -> *mut LLVMOpaqueTargetData;
        pub fn LLVMCopyStringRepOfTargetData(data: *mut LLVMOpaqueTargetData) -> *mut c_char;
        pub fn LLVMDisposeTargetData(data: *mut LLVMOpaqueTargetData);

        // llvm-shim/zig_llvm.h
        pub fn ZigLLVMRunGlobalDCE(module: *mut LLVMOpaqueModule);
        pub fn ZigLLVMCreateTargetMachine(
            target: *mut LLVMTarget,
            triple: *const c_char,
            cpu: *const c_char,
            features: *const c_char,
            level: c_int,
            reloc: c_int,
            code_model: c_int,
            function_sections: bool,
            data_sections: bool,
            float_abi: c_int,
            abi_name: *const c_char,
            emulated_tls: bool,
        ) -> *mut LLVMOpaqueTargetMachine;
        pub fn ZigLLVMTargetMachineEmitToFile(
            machine: *mut LLVMOpaqueTargetMachine,
            module: *mut LLVMOpaqueModule,
            error_message: *mut *mut c_char,
            options: *const ZigLLVMEmitOptions,
        ) -> bool;
        pub fn ZigLLVMTargetMachineEmitObjectToMemory(
            machine: *mut LLVMOpaqueTargetMachine,
            module: *mut LLVMOpaqueModule,
            error_message: *mut *mut c_char,
            options: *const ZigLLVMEmitOptions,
            out_bytes: *mut *mut c_char,
            out_len: *mut usize,
        ) -> bool;
        pub fn ZigLLVMFreeEmittedObject(bytes: *mut c_char);
        pub fn ZigLLVMInitializeAllTargets();
        pub fn ZigLLVMSetMemoryIntrinsicStoreLimit(limit: c_uint);
    }
}

/// LLVM-C attribute index for function-level attributes (`~0U`).
const ATTRIBUTE_FUNCTION_INDEX: c_uint = 0xFFFF_FFFF;

/// Copies and frees a message LLVM allocated (`LLVMDisposeMessage`). Null
/// gives the empty string.
///
/// # Safety
///
/// `message` is null or a nul-terminated string LLVM allocated for the caller
/// to free with `LLVMDisposeMessage`, and nothing uses it afterwards.
unsafe fn take_message(message: *mut c_char) -> String {
    if message.is_null() {
        return String::new();
    }
    // SAFETY: the caller guarantees `message` is a live, nul-terminated
    // string owned by the caller.
    let text = unsafe { CStr::from_ptr(message) }
        .to_string_lossy()
        .into_owned();
    // SAFETY: as above; this is its only release.
    unsafe { ffi::LLVMDisposeMessage(message) };
    text
}

/// Copies a nul-terminated string LLVM keeps ownership of.
///
/// # Safety
///
/// `text` is null or a live nul-terminated string.
unsafe fn borrowed_string(text: *const c_char) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: the caller guarantees `text` is live and nul-terminated.
    unsafe { CStr::from_ptr(text) }
        .to_string_lossy()
        .into_owned()
}

fn c_string(text: &str, what: &'static str) -> Result<CString, Error> {
    CString::new(text).map_err(|_| Error::InteriorNul { what })
}

fn c_path(path: &Path) -> Result<CString, Error> {
    #[cfg(unix)]
    let bytes = {
        use std::os::unix::ffi::OsStrExt;
        path.as_os_str().as_bytes().to_vec()
    };
    #[cfg(not(unix))]
    let bytes = path
        .to_str()
        .ok_or_else(|| Error::NonUtf8Path(path.to_path_buf()))?
        .as_bytes()
        .to_vec();
    CString::new(bytes).map_err(|_| Error::InteriorNul { what: "path" })
}

/// Initializes every target LLVM was built with (`ZigLLVMInitializeAllTargets`).
/// Runs once per process; every entry point that needs a target calls it.
pub fn initialize_all_targets() {
    static INIT: Once = Once::new();
    // SAFETY: the shim only calls LLVM's `LLVMInitializeAll*` registration
    // functions; `Once` keeps them from running concurrently or twice.
    INIT.call_once(|| unsafe { ffi::ZigLLVMInitializeAllTargets() });
}

/// The host's default target triple (`LLVMGetDefaultTargetTriple`).
pub fn default_target_triple() -> String {
    // SAFETY: returns a string the caller frees with `LLVMDisposeMessage`,
    // which `take_message` does.
    unsafe { take_message(ffi::LLVMGetDefaultTargetTriple()) }
}

/// Severity of a [`Diagnostic`] (`LLVMDiagnosticSeverity`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
    Remark,
    Note,
}

/// A diagnostic LLVM reported through a context.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub message: String,
}

/// Where a [`Context`]'s diagnostic handler stores what it receives. Boxed so
/// its address, which LLVM holds, is stable.
struct DiagnosticSink {
    diagnostics: RefCell<Vec<Diagnostic>>,
}

/// The `LLVMDiagnosticHandler` installed on every [`Context`]. Installing one
/// keeps LLVM from printing errors and exiting the process.
unsafe extern "C" fn diagnostic_handler(
    info: *mut ffi::LLVMOpaqueDiagnosticInfo,
    sink: *mut c_void,
) {
    // SAFETY: `sink` is the `DiagnosticSink` the owning `Context` boxed and
    // registered; the context, and so the box, outlives every call LLVM makes
    // through it. Only shared access is needed.
    let sink = unsafe { &*(sink as *const DiagnosticSink) };
    // SAFETY: `info` is the live diagnostic LLVM passes for this call; the
    // description is allocated for the caller to dispose.
    let message = unsafe { take_message(ffi::LLVMGetDiagInfoDescription(info)) };
    // SAFETY: as above.
    let severity = match unsafe { ffi::LLVMGetDiagInfoSeverity(info) } {
        0 => Severity::Error,
        1 => Severity::Warning,
        2 => Severity::Remark,
        _ => Severity::Note,
    };
    // No borrow is held across a call into LLVM, so this succeeds; never
    // panic across the C boundary if it somehow does not.
    if let Ok(mut diagnostics) = sink.diagnostics.try_borrow_mut() {
        diagnostics.push(Diagnostic { severity, message });
    }
}

/// An LLVM context (`LLVMContextRef`): owns the modules parsed into it.
pub struct Context {
    raw: NonNull<ffi::LLVMOpaqueContext>,
    sink: Box<DiagnosticSink>,
}

impl Context {
    /// `LLVMContextCreate`, with a diagnostic handler that collects errors
    /// for [`Context::take_diagnostics`].
    pub fn new() -> Context {
        // SAFETY: no preconditions; returns a new context the caller owns.
        let raw = NonNull::new(unsafe { ffi::LLVMContextCreate() })
            .expect("LLVMContextCreate returned null");
        let sink = Box::new(DiagnosticSink {
            diagnostics: RefCell::new(Vec::new()),
        });
        // SAFETY: `raw` is live. The sink pointer stays valid for the
        // context's lifetime: the box is owned by this `Context` and dropped
        // only after `LLVMContextDispose` in `Drop`.
        unsafe {
            ffi::LLVMContextSetDiagnosticHandler(
                raw.as_ptr(),
                Some(diagnostic_handler),
                &*sink as *const DiagnosticSink as *mut c_void,
            )
        };
        Context { raw, sink }
    }

    /// Removes and returns the diagnostics reported so far (errors are also
    /// copied into the [`Error`] of the call that failed).
    pub fn take_diagnostics(&self) -> Vec<Diagnostic> {
        std::mem::take(&mut *self.sink.diagnostics.borrow_mut())
    }

    /// Marks the diagnostics reported so far, for [`Context::errors_since`].
    fn diagnostics_mark(&self) -> usize {
        self.sink.diagnostics.borrow().len()
    }

    /// The error diagnostics reported after `mark`, one per line, or
    /// `fallback` when there are none.
    fn errors_since(&self, mark: usize, fallback: &str) -> String {
        let diagnostics = self.sink.diagnostics.borrow();
        let errors: Vec<&str> = diagnostics
            .get(mark..)
            .unwrap_or_default()
            .iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .map(|diagnostic| diagnostic.message.trim_end())
            .collect();
        if errors.is_empty() {
            fallback.to_owned()
        } else {
            errors.join("\n")
        }
    }

    /// Parses `buffer` into a module of this context
    /// (`LLVMParseBitcodeInContext2`). The module does not borrow the buffer.
    pub fn parse_bitcode_buffer(&self, buffer: &MemoryBuffer<'_>) -> Result<Module<'_>, Error> {
        let mark = self.diagnostics_mark();
        let mut module = ptr::null_mut();
        // SAFETY: both handles are live; on success `module` receives a fully
        // materialized module this context owns, which `Module` disposes.
        // The buffer is only read during the call.
        let failed = unsafe {
            ffi::LLVMParseBitcodeInContext2(self.raw.as_ptr(), buffer.raw.as_ptr(), &mut module)
        } != 0;
        match NonNull::new(module) {
            Some(raw) if !failed => Ok(Module { raw, context: self }),
            _ => Err(Error::BitcodeParse {
                name: buffer.name.clone(),
                message: self.errors_since(mark, "invalid bitcode"),
            }),
        }
    }

    /// Parses `bitcode` into a module of this context; `name` identifies it
    /// in errors.
    pub fn parse_bitcode(&self, bitcode: &[u8], name: &str) -> Result<Module<'_>, Error> {
        let buffer = MemoryBuffer::new(bitcode, name)?;
        self.parse_bitcode_buffer(&buffer)
    }
}

impl Default for Context {
    fn default() -> Self {
        Context::new()
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        // SAFETY: the context is live and owned. Every `Module` borrows the
        // context, so all of them were disposed already.
        unsafe { ffi::LLVMContextDispose(self.raw.as_ptr()) };
    }
}

/// An LLVM memory buffer (`LLVMMemoryBufferRef`) over borrowed bytes.
pub struct MemoryBuffer<'a> {
    raw: NonNull<ffi::LLVMOpaqueMemoryBuffer>,
    name: String,
    _bytes: PhantomData<&'a [u8]>,
}

impl<'a> MemoryBuffer<'a> {
    /// `LLVMCreateMemoryBufferWithMemoryRange` without a nul terminator
    /// requirement. The buffer reads `bytes` in place.
    pub fn new(bytes: &'a [u8], name: &str) -> Result<MemoryBuffer<'a>, Error> {
        let c_name = c_string(name, "memory buffer name")?;
        // SAFETY: `bytes` stays borrowed for `'a`, the buffer's lifetime, so
        // the range stays valid; the name is copied by LLVM.
        let raw = unsafe {
            ffi::LLVMCreateMemoryBufferWithMemoryRange(
                bytes.as_ptr().cast(),
                bytes.len(),
                c_name.as_ptr(),
                0,
            )
        };
        Ok(MemoryBuffer {
            raw: NonNull::new(raw).expect("LLVMCreateMemoryBufferWithMemoryRange returned null"),
            name: name.to_owned(),
            _bytes: PhantomData,
        })
    }
}

impl Drop for MemoryBuffer<'_> {
    fn drop(&mut self) {
        // SAFETY: the buffer is live and owned; parsing never takes it over.
        unsafe { ffi::LLVMDisposeMemoryBuffer(self.raw.as_ptr()) };
    }
}

/// An LLVM module (`LLVMModuleRef`) owned by a [`Context`].
pub struct Module<'c> {
    raw: NonNull<ffi::LLVMOpaqueModule>,
    context: &'c Context,
}

impl<'c> Module<'c> {
    pub fn context(&self) -> &'c Context {
        self.context
    }

    /// Links `source` into this module (`LLVMLinkModules2`). `source` is
    /// consumed: LLVM destroys it whether or not linking succeeds. Both
    /// modules must belong to the same context.
    ///
    /// A linked module cannot be used again:
    ///
    /// ```compile_fail,E0382
    /// # use gleam_llvm_ir::compile::llvm::bindings::Context;
    /// let context = Context::new();
    /// let mut a = context.parse_bitcode(b"", "a").unwrap();
    /// let b = context.parse_bitcode(b"", "b").unwrap();
    /// a.link(b).unwrap();
    /// b.target_triple(); // error: `b` was moved into `link`
    /// ```
    pub fn link(&mut self, source: Module<'c>) -> Result<(), Error> {
        if !ptr::eq(self.context, source.context) {
            return Err(Error::ContextMismatch);
        }
        let source = std::mem::ManuallyDrop::new(source);
        let mark = self.context.diagnostics_mark();
        // SAFETY: both modules are live and in the same context. LLVM takes
        // ownership of `source` and destroys it; `ManuallyDrop` keeps it from
        // being disposed again, and it was moved in, so nothing else can
        // reach it.
        let failed = unsafe { ffi::LLVMLinkModules2(self.raw.as_ptr(), source.raw.as_ptr()) } != 0;
        if failed {
            return Err(Error::Link {
                message: self.context.errors_since(mark, "linking failed"),
            });
        }
        Ok(())
    }

    /// The target triple (`LLVMGetTarget`), empty when unset.
    pub fn target_triple(&self) -> String {
        // SAFETY: the module is live; the string is owned by the module and
        // copied before anything can change it.
        unsafe { borrowed_string(ffi::LLVMGetTarget(self.raw.as_ptr())) }
    }

    /// `LLVMSetTarget`.
    pub fn set_target_triple(&mut self, triple: &str) -> Result<(), Error> {
        let triple = c_string(triple, "target triple")?;
        // SAFETY: the module is live; LLVM copies the string.
        unsafe { ffi::LLVMSetTarget(self.raw.as_ptr(), triple.as_ptr()) };
        Ok(())
    }

    /// The data layout string (`LLVMGetDataLayoutStr`), empty when unset.
    pub fn data_layout(&self) -> String {
        // SAFETY: the module is live; the string is owned by the module and
        // copied immediately.
        unsafe { borrowed_string(ffi::LLVMGetDataLayoutStr(self.raw.as_ptr())) }
    }

    /// `LLVMSetDataLayout`.
    pub fn set_data_layout(&mut self, data_layout: &str) -> Result<(), Error> {
        let data_layout = c_string(data_layout, "data layout")?;
        // SAFETY: the module is live; LLVM parses and copies the string.
        unsafe { ffi::LLVMSetDataLayout(self.raw.as_ptr(), data_layout.as_ptr()) };
        Ok(())
    }

    /// Runs LLVM's verifier (`LLVMVerifyModule` with
    /// `LLVMReturnStatusAction`). The error holds the verifier's report.
    pub fn verify(&self) -> Result<(), Error> {
        let mut message = ptr::null_mut();
        // SAFETY: the module is live. With `LLVMReturnStatusAction` the
        // verifier only reports; it always allocates `message`, which
        // `take_message` frees.
        let failed = unsafe {
            ffi::LLVMVerifyModule(
                self.raw.as_ptr(),
                ffi::LLVM_RETURN_STATUS_ACTION,
                &mut message,
            )
        } != 0;
        // SAFETY: `message` is null or allocated for us by `LLVMVerifyModule`.
        let message = unsafe { take_message(message) };
        if failed {
            Err(Error::Verify { message })
        } else {
            Ok(())
        }
    }

    /// Runs LLVM's global dead code elimination (`ZigLLVMRunGlobalDCE`). Only
    /// globals with local linkage can be removed, so make the definitions
    /// nothing outside the module needs internal first.
    pub fn run_global_dce(&mut self) {
        // SAFETY: the module is live and exclusively borrowed.
        unsafe { ffi::ZigLLVMRunGlobalDCE(self.raw.as_ptr()) };
    }

    /// The module as textual IR (`LLVMPrintModuleToString`).
    pub fn print_to_string(&self) -> String {
        // SAFETY: the module is live; the result is ours to dispose.
        unsafe { take_message(ffi::LLVMPrintModuleToString(self.raw.as_ptr())) }
    }

    /// Iterates over the functions, declarations included.
    pub fn functions(&self) -> Globals<'_> {
        // SAFETY: the module is live.
        let first = unsafe { ffi::LLVMGetFirstFunction(self.raw.as_ptr()) };
        Globals::new(first, GlobalKind::Function)
    }

    /// Iterates over the global variables, declarations included.
    pub fn global_variables(&self) -> Globals<'_> {
        // SAFETY: the module is live.
        let first = unsafe { ffi::LLVMGetFirstGlobal(self.raw.as_ptr()) };
        Globals::new(first, GlobalKind::Variable)
    }

    /// Iterates over the aliases.
    pub fn aliases(&self) -> Globals<'_> {
        // SAFETY: the module is live.
        let first = unsafe { ffi::LLVMGetFirstGlobalAlias(self.raw.as_ptr()) };
        Globals::new(first, GlobalKind::Alias)
    }

    /// The function called `name` (`LLVMGetNamedFunction`).
    pub fn named_function(&self, name: &str) -> Option<GlobalRef<'_>> {
        let name = CString::new(name).ok()?;
        // SAFETY: the module is live and `name` is nul-terminated.
        let raw = unsafe { ffi::LLVMGetNamedFunction(self.raw.as_ptr(), name.as_ptr()) };
        GlobalRef::new(raw, GlobalKind::Function)
    }

    /// The global variable called `name` (`LLVMGetNamedGlobal`).
    pub fn named_global(&self, name: &str) -> Option<GlobalRef<'_>> {
        let name = CString::new(name).ok()?;
        // SAFETY: the module is live and `name` is nul-terminated.
        let raw = unsafe { ffi::LLVMGetNamedGlobal(self.raw.as_ptr(), name.as_ptr()) };
        GlobalRef::new(raw, GlobalKind::Variable)
    }

    /// Deletes the global variable called `name` if nothing uses it
    /// (`LLVMDeleteGlobal`), as Roc's `removeBuiltinUsedRoots` does with
    /// `llvm.used`. Returns whether it was deleted.
    pub fn delete_unused_global(&mut self, name: &str) -> bool {
        match self.first_global_mut() {
            None => false,
            Some(first) => {
                let mut cursor = Some(first);
                while let Some(global) = cursor {
                    if global.as_ref().name() == name.as_bytes() {
                        return global.delete_if_unused();
                    }
                    cursor = global.next();
                }
                false
            }
        }
    }

    /// A mutable cursor at the first function.
    pub fn first_function_mut(&mut self) -> Option<GlobalMut<'_>> {
        // SAFETY: the module is live.
        let raw = unsafe { ffi::LLVMGetFirstFunction(self.raw.as_ptr()) };
        GlobalMut::new(raw, GlobalKind::Function)
    }

    /// A mutable cursor at the first global variable.
    pub fn first_global_mut(&mut self) -> Option<GlobalMut<'_>> {
        // SAFETY: the module is live.
        let raw = unsafe { ffi::LLVMGetFirstGlobal(self.raw.as_ptr()) };
        GlobalMut::new(raw, GlobalKind::Variable)
    }

    /// A mutable cursor at the first alias.
    pub fn first_alias_mut(&mut self) -> Option<GlobalMut<'_>> {
        // SAFETY: the module is live.
        let raw = unsafe { ffi::LLVMGetFirstGlobalAlias(self.raw.as_ptr()) };
        GlobalMut::new(raw, GlobalKind::Alias)
    }
}

impl Drop for Module<'_> {
    fn drop(&mut self) {
        // SAFETY: the module is live and owned (a linked-away module is never
        // dropped), and its context outlives it.
        unsafe { ffi::LLVMDisposeModule(self.raw.as_ptr()) };
    }
}

/// What kind of global a [`GlobalRef`] or [`GlobalMut`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlobalKind {
    Function,
    Variable,
    Alias,
}

/// Linkage (`LLVMLinkage`), without the values LLVM marks obsolete.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Linkage {
    External,
    AvailableExternally,
    LinkOnceAny,
    LinkOnceOdr,
    WeakAny,
    WeakOdr,
    Appending,
    /// A local definition, never an exported symbol, and discarded by global
    /// DCE when unused.
    Internal,
    /// A local definition whose name is not visible to the linker.
    Private,
    ExternalWeak,
    Common,
}

impl Linkage {
    fn to_raw(self) -> c_int {
        match self {
            Linkage::External => 0,
            Linkage::AvailableExternally => 1,
            Linkage::LinkOnceAny => 2,
            Linkage::LinkOnceOdr => 3,
            Linkage::WeakAny => 5,
            Linkage::WeakOdr => 6,
            Linkage::Appending => 7,
            Linkage::Internal => 8,
            Linkage::Private => 9,
            Linkage::ExternalWeak => 12,
            Linkage::Common => 14,
        }
    }

    fn from_raw(raw: c_int) -> Linkage {
        match raw {
            1 => Linkage::AvailableExternally,
            2 => Linkage::LinkOnceAny,
            3 => Linkage::LinkOnceOdr,
            5 => Linkage::WeakAny,
            6 => Linkage::WeakOdr,
            7 => Linkage::Appending,
            8 => Linkage::Internal,
            9 => Linkage::Private,
            12 => Linkage::ExternalWeak,
            14 => Linkage::Common,
            // `LLVMGetLinkage` never returns the obsolete values.
            _ => Linkage::External,
        }
    }

    /// `internal` or `private`.
    pub fn is_local(self) -> bool {
        matches!(self, Linkage::Internal | Linkage::Private)
    }
}

/// Visibility (`LLVMVisibility`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    Default,
    Hidden,
    /// Exported, but not preemptible.
    Protected,
}

impl Visibility {
    fn to_raw(self) -> c_int {
        match self {
            Visibility::Default => 0,
            Visibility::Hidden => 1,
            Visibility::Protected => 2,
        }
    }

    fn from_raw(raw: c_int) -> Visibility {
        match raw {
            1 => Visibility::Hidden,
            2 => Visibility::Protected,
            _ => Visibility::Default,
        }
    }
}

/// A function, global variable or alias of a module, borrowed shared: the
/// module cannot change while it exists.
#[derive(Clone, Copy)]
pub struct GlobalRef<'m> {
    raw: NonNull<ffi::LLVMOpaqueValue>,
    kind: GlobalKind,
    _module: PhantomData<&'m ()>,
}

impl<'m> GlobalRef<'m> {
    fn new(raw: *mut ffi::LLVMOpaqueValue, kind: GlobalKind) -> Option<GlobalRef<'m>> {
        Some(GlobalRef {
            raw: NonNull::new(raw)?,
            kind,
            _module: PhantomData,
        })
    }

    pub fn kind(self) -> GlobalKind {
        self.kind
    }

    /// The name (`LLVMGetValueName2`), empty for unnamed globals.
    pub fn name(self) -> &'m [u8] {
        let mut len = 0;
        // SAFETY: the value is live; its name is owned by the module, which
        // is borrowed shared for `'m`, so it cannot be renamed or deleted.
        let ptr = unsafe { ffi::LLVMGetValueName2(self.raw.as_ptr(), &mut len) };
        if ptr.is_null() || len == 0 {
            return &[];
        }
        // SAFETY: LLVM returns `len` readable bytes at `ptr`, valid for `'m`
        // as above.
        unsafe { std::slice::from_raw_parts(ptr.cast(), len) }
    }

    /// The name as UTF-8 (lossy).
    pub fn name_lossy(self) -> String {
        String::from_utf8_lossy(self.name()).into_owned()
    }

    /// `LLVMIsDeclaration`.
    pub fn is_declaration(self) -> bool {
        // SAFETY: the value is a live global.
        unsafe { ffi::LLVMIsDeclaration(self.raw.as_ptr()) != 0 }
    }

    /// `LLVMGetLinkage`.
    pub fn linkage(self) -> Linkage {
        // SAFETY: the value is a live global.
        Linkage::from_raw(unsafe { ffi::LLVMGetLinkage(self.raw.as_ptr()) })
    }

    /// `LLVMGetVisibility`.
    pub fn visibility(self) -> Visibility {
        // SAFETY: the value is a live global.
        Visibility::from_raw(unsafe { ffi::LLVMGetVisibility(self.raw.as_ptr()) })
    }
}

/// Iterator over one kind of global of a module.
pub struct Globals<'m> {
    next: Option<GlobalRef<'m>>,
}

impl Globals<'_> {
    fn new(first: *mut ffi::LLVMOpaqueValue, kind: GlobalKind) -> Self {
        Globals {
            next: GlobalRef::new(first, kind),
        }
    }
}

impl<'m> Iterator for Globals<'m> {
    type Item = GlobalRef<'m>;

    fn next(&mut self) -> Option<GlobalRef<'m>> {
        let current = self.next?;
        self.next = GlobalRef::new(next_global(current.raw, current.kind), current.kind);
        Some(current)
    }
}

/// The global after `raw` in its module's list of `kind`.
fn next_global(raw: NonNull<ffi::LLVMOpaqueValue>, kind: GlobalKind) -> *mut ffi::LLVMOpaqueValue {
    // SAFETY: `raw` is a live global of the given kind, which is what each
    // `LLVMGetNext*` function expects.
    unsafe {
        match kind {
            GlobalKind::Function => ffi::LLVMGetNextFunction(raw.as_ptr()),
            GlobalKind::Variable => ffi::LLVMGetNextGlobal(raw.as_ptr()),
            GlobalKind::Alias => ffi::LLVMGetNextGlobalAlias(raw.as_ptr()),
        }
    }
}

/// A cursor over one kind of global that may modify the module. It holds the
/// module's exclusive borrow, so no other handle to any global exists while
/// it does; [`GlobalMut::next`] moves it on and [`GlobalMut::delete_if_unused`]
/// consumes it.
pub struct GlobalMut<'m> {
    raw: NonNull<ffi::LLVMOpaqueValue>,
    kind: GlobalKind,
    _module: PhantomData<&'m mut ()>,
}

impl<'m> GlobalMut<'m> {
    fn new(raw: *mut ffi::LLVMOpaqueValue, kind: GlobalKind) -> Option<GlobalMut<'m>> {
        Some(GlobalMut {
            raw: NonNull::new(raw)?,
            kind,
            _module: PhantomData,
        })
    }

    /// Read access to the current global.
    pub fn as_ref(&self) -> GlobalRef<'_> {
        GlobalRef {
            raw: self.raw,
            kind: self.kind,
            _module: PhantomData,
        }
    }

    /// Moves to the next global of the same kind.
    pub fn next(self) -> Option<GlobalMut<'m>> {
        GlobalMut::new(next_global(self.raw, self.kind), self.kind)
    }

    /// `LLVMSetLinkage`. Giving a declaration a local linkage makes the module
    /// invalid (the verifier reports it).
    pub fn set_linkage(&mut self, linkage: Linkage) {
        // SAFETY: the value is a live global and the module is exclusively
        // borrowed.
        unsafe { ffi::LLVMSetLinkage(self.raw.as_ptr(), linkage.to_raw()) };
    }

    /// `LLVMSetVisibility`.
    pub fn set_visibility(&mut self, visibility: Visibility) {
        // SAFETY: the value is a live global and the module is exclusively
        // borrowed.
        unsafe { ffi::LLVMSetVisibility(self.raw.as_ptr(), visibility.to_raw()) };
    }

    /// Removes the function-level string attribute `key` (such as
    /// `target-cpu`) from a function (`LLVMRemoveStringAttributeAtIndex`).
    /// Returns false, changing nothing, when this is not a function.
    pub fn remove_function_string_attribute(&mut self, key: &str) -> bool {
        if self.kind != GlobalKind::Function {
            return false;
        }
        let Ok(len) = c_uint::try_from(key.len()) else {
            return false;
        };
        // SAFETY: the value is a live function, the module is exclusively
        // borrowed, and LLVM reads exactly `len` bytes of `key`.
        unsafe {
            ffi::LLVMRemoveStringAttributeAtIndex(
                self.raw.as_ptr(),
                ATTRIBUTE_FUNCTION_INDEX,
                key.as_ptr().cast(),
                len,
            )
        };
        true
    }

    /// Replaces every use of an alias with its aliasee
    /// (`LLVMAliasGetAliasee` and `LLVMReplaceAllUsesWith`). Returns false,
    /// changing nothing, when this is not an alias or has no aliasee.
    pub fn replace_uses_with_aliasee(&mut self) -> bool {
        if self.kind != GlobalKind::Alias {
            return false;
        }
        // SAFETY: the value is a live alias.
        let aliasee = unsafe { ffi::LLVMAliasGetAliasee(self.raw.as_ptr()) };
        if aliasee.is_null() {
            return false;
        }
        // SAFETY: both values are live and of the same (pointer) type, and the
        // module is exclusively borrowed.
        unsafe { ffi::LLVMReplaceAllUsesWith(self.raw.as_ptr(), aliasee) };
        true
    }

    /// Deletes a global variable (`LLVMDeleteGlobal`) if it has no uses
    /// (`LLVMGetFirstUse`), and returns whether it did. Functions and aliases
    /// are never deleted (`LLVMDeleteGlobal` only takes variables). A use
    /// left behind would dangle, and LLVM only checks for them in builds with
    /// assertions, hence the check here.
    pub fn delete_if_unused(self) -> bool {
        if self.kind != GlobalKind::Variable {
            return false;
        }
        // SAFETY: the value is live.
        if !unsafe { ffi::LLVMGetFirstUse(self.raw.as_ptr()) }.is_null() {
            return false;
        }
        // SAFETY: the value is a live global variable without uses; consuming
        // `self` (the only handle, since it holds the module's exclusive
        // borrow) ensures it is not used afterwards.
        unsafe { ffi::LLVMDeleteGlobal(self.raw.as_ptr()) };
        true
    }
}

/// Code generator optimisation level (`LLVMCodeGenOptLevel`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CodeGenOptLevel {
    None,
    Less,
    #[default]
    Default,
    Aggressive,
}

impl From<OptLevel> for CodeGenOptLevel {
    /// The level clang pairs with each `-O` level (Zig's
    /// `IrOptimizationLevel.toCodeGenOptLevel` for `O0`, `O3` and `Oz`).
    fn from(level: OptLevel) -> CodeGenOptLevel {
        match level.codegen_level() {
            0 => CodeGenOptLevel::None,
            1 => CodeGenOptLevel::Less,
            3 => CodeGenOptLevel::Aggressive,
            _ => CodeGenOptLevel::Default,
        }
    }
}

/// Float ABI (`ZigLLVMFloatABI`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FloatAbi {
    /// Target-specific (either soft or hard depending on triple, etc).
    #[default]
    Default,
    /// Soft float.
    Soft,
    /// Hard float.
    Hard,
}

/// Everything `ZigLLVMCreateTargetMachine` takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetMachineOptions {
    pub triple: String,
    /// `None`: the target's default CPU.
    pub cpu: Option<String>,
    /// LLVM feature string (`+avx2,-sse4a`); `None`: the CPU's features.
    pub features: Option<String>,
    pub opt_level: CodeGenOptLevel,
    pub reloc_model: RelocModel,
    pub code_model: CodeModel,
    pub function_sections: bool,
    pub data_sections: bool,
    pub float_abi: FloatAbi,
    /// `MCOptions.ABIName` (for example `lp64d` on RISC-V).
    pub abi_name: Option<String>,
    pub emulated_tls: bool,
}

impl TargetMachineOptions {
    /// Defaults for `triple`: the target's CPU, features, code and reloc
    /// models, the default code generator level, function and data sections
    /// on (as in Roc's pipeline).
    pub fn new(triple: impl Into<String>) -> TargetMachineOptions {
        TargetMachineOptions {
            triple: triple.into(),
            cpu: None,
            features: None,
            opt_level: CodeGenOptLevel::Default,
            reloc_model: RelocModel::Default,
            code_model: CodeModel::Default,
            function_sections: true,
            data_sections: true,
            float_abi: FloatAbi::Default,
            abi_name: None,
            emulated_tls: false,
        }
    }
}

/// `EmitOptions.LtoPhase` (`ZigLLVMThinOrFullLTOPhase`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LtoPhase {
    #[default]
    None,
    ThinPreLink,
    ThinPostLink,
    FullPreLink,
    FullPostLink,
}

/// `EmitOptions.Coverage.Type` (`ZigLLVMCoverageType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CoverageType {
    #[default]
    None,
    Function,
    Bb,
    Edge,
}

/// Sanitizer coverage options (`EmitOptions.Coverage`), used with
/// [`EmitOptions::sancov`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct CoverageOptions {
    pub coverage_type: CoverageType,
    pub indirect_calls: bool,
    pub trace_bb: bool,
    pub trace_cmp: bool,
    pub trace_div: bool,
    pub trace_gep: bool,
    pub use_8bit_counters: bool,
    pub trace_pc: bool,
    pub trace_pc_guard: bool,
    pub inline_8bit_counters: bool,
    pub inline_bool_flag: bool,
    pub pc_table: bool,
    pub no_prune: bool,
    pub stack_depth: bool,
    pub trace_loads: bool,
    pub trace_stores: bool,
    pub collect_control_flow: bool,
}

/// Everything `ZigLLVMTargetMachineEmitToFile` takes (`EmitOptions`), plus
/// the memory intrinsic store limit set before emitting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmitOptions {
    /// Debug build: no loop unrolling, vectorization or function merging, and
    /// sanitizers run early.
    pub is_debug: bool,
    /// The IR optimisation pipeline to run.
    pub opt_level: OptLevel,
    /// Collect LLVM's pass timing report into [`EmitReport::time_report`].
    pub time_report: bool,
    /// Thread sanitizer instrumentation.
    pub tsan: bool,
    /// Sanitizer coverage instrumentation, configured by `coverage`.
    pub sancov: bool,
    pub lto: LtoPhase,
    pub allow_fast_isel: bool,
    pub allow_machine_outliner: bool,
    /// Also write assembly here.
    pub asm_path: Option<PathBuf>,
    /// Write the object here (ignored when emitting to memory).
    pub bin_path: Option<PathBuf>,
    /// Also write the optimised IR here.
    pub llvm_ir_path: Option<PathBuf>,
    /// Also write the optimised bitcode here.
    pub bitcode_path: Option<PathBuf>,
    pub coverage: CoverageOptions,
    /// Optimisation cannot assume target library functions.
    pub no_target_libcalls: bool,
    /// Lower `llvm.memcpy`/`memmove`/`memset` to loops before code generation.
    pub lower_memory_intrinsics_to_loops: bool,
    /// The most stores the code generator expands a memory intrinsic into
    /// (`ZigLLVMSetMemoryIntrinsicStoreLimit`); 0 is the target's own limit.
    pub memory_intrinsic_store_limit: u32,
}

impl Default for EmitOptions {
    /// The values Roc's `compile.zig` passes, at `-O2`.
    fn default() -> Self {
        EmitOptions {
            is_debug: false,
            opt_level: OptLevel::default(),
            time_report: false,
            tsan: false,
            sancov: false,
            lto: LtoPhase::None,
            allow_fast_isel: false,
            allow_machine_outliner: true,
            asm_path: None,
            bin_path: None,
            llvm_ir_path: None,
            bitcode_path: None,
            coverage: CoverageOptions::default(),
            no_target_libcalls: false,
            lower_memory_intrinsics_to_loops: false,
            memory_intrinsic_store_limit: 0,
        }
    }
}

/// What a successful emission reports besides its output.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EmitReport {
    /// LLVM's timing report, when [`EmitOptions::time_report`] asked for it.
    pub time_report: Option<String>,
}

/// The C strings an `ffi::ZigLLVMEmitOptions` points into; must outlive it.
struct EmitStrings {
    asm: Option<CString>,
    bin: Option<CString>,
    llvm_ir: Option<CString>,
    bitcode: Option<CString>,
}

impl EmitStrings {
    fn new(options: &EmitOptions) -> Result<EmitStrings, Error> {
        let path = |path: &Option<PathBuf>| path.as_deref().map(c_path).transpose();
        Ok(EmitStrings {
            asm: path(&options.asm_path)?,
            bin: path(&options.bin_path)?,
            llvm_ir: path(&options.llvm_ir_path)?,
            bitcode: path(&options.bitcode_path)?,
        })
    }
}

fn opt_ptr(text: &Option<CString>) -> *const c_char {
    text.as_ref().map_or(ptr::null(), |text| text.as_ptr())
}

fn ir_opt_level(level: OptLevel) -> c_int {
    // `ZigLLVMIROptimizationLevel`: Oz, O3 and O0 are Zig's; O1, O2 and Os
    // were appended in the vendored shim.
    match level {
        OptLevel::Oz => 0,
        OptLevel::O3 => 1,
        OptLevel::O0 => 2,
        OptLevel::O1 => 3,
        OptLevel::O2 => 4,
        OptLevel::Os => 5,
    }
}

fn raw_emit_options(
    options: &EmitOptions,
    strings: &EmitStrings,
    time_report_out: *mut *mut c_char,
) -> ffi::ZigLLVMEmitOptions {
    let coverage = &options.coverage;
    ffi::ZigLLVMEmitOptions {
        is_debug: options.is_debug,
        ir_opt_level: ir_opt_level(options.opt_level),
        time_report_out,
        tsan: options.tsan,
        sancov: options.sancov,
        lto: options.lto as c_int,
        allow_fast_isel: options.allow_fast_isel,
        allow_machine_outliner: options.allow_machine_outliner,
        asm_filename: opt_ptr(&strings.asm),
        bin_filename: opt_ptr(&strings.bin),
        llvm_ir_filename: opt_ptr(&strings.llvm_ir),
        bitcode_filename: opt_ptr(&strings.bitcode),
        coverage: ffi::ZigLLVMCoverageOptions {
            coverage_type: coverage.coverage_type as c_int,
            indirect_calls: coverage.indirect_calls,
            trace_bb: coverage.trace_bb,
            trace_cmp: coverage.trace_cmp,
            trace_div: coverage.trace_div,
            trace_gep: coverage.trace_gep,
            use_8bit_counters: coverage.use_8bit_counters,
            trace_pc: coverage.trace_pc,
            trace_pc_guard: coverage.trace_pc_guard,
            inline_8bit_counters: coverage.inline_8bit_counters,
            inline_bool_flag: coverage.inline_bool_flag,
            pc_table: coverage.pc_table,
            no_prune: coverage.no_prune,
            stack_depth: coverage.stack_depth,
            trace_loads: coverage.trace_loads,
            trace_stores: coverage.trace_stores,
            collect_control_flow: coverage.collect_control_flow,
        },
        no_target_libcalls: options.no_target_libcalls,
        lower_memory_intrinsics_to_loops: options.lower_memory_intrinsics_to_loops,
    }
}

/// Serialises emission: the shim writes process-wide LLVM options
/// (`TimePassesIsEnabled`, the memory intrinsic store limits) that code
/// generation reads.
static EMIT_LOCK: Mutex<()> = Mutex::new(());

/// An LLVM target machine (`LLVMTargetMachineRef`).
pub struct TargetMachine {
    raw: NonNull<ffi::LLVMOpaqueTargetMachine>,
    triple: String,
}

impl TargetMachine {
    /// Looks the target up (`LLVMGetTargetFromTriple`) and creates the
    /// machine (`ZigLLVMCreateTargetMachine`). Initializes the targets first.
    pub fn new(options: &TargetMachineOptions) -> Result<TargetMachine, Error> {
        initialize_all_targets();
        let triple = c_string(&options.triple, "target triple")?;
        let cpu = options
            .cpu
            .as_deref()
            .map(|cpu| c_string(cpu, "CPU name"))
            .transpose()?;
        let features = options
            .features
            .as_deref()
            .map(|features| c_string(features, "feature string"))
            .transpose()?;
        let abi_name = options
            .abi_name
            .as_deref()
            .map(|name| c_string(name, "ABI name"))
            .transpose()?;

        let mut target = ptr::null_mut();
        let mut message = ptr::null_mut();
        // SAFETY: `triple` is nul-terminated; on failure LLVM allocates
        // `message`, which `take_message` frees. The target is a static
        // registry entry, never freed.
        let failed =
            unsafe { ffi::LLVMGetTargetFromTriple(triple.as_ptr(), &mut target, &mut message) }
                != 0;
        // SAFETY: `message` is null or allocated for us.
        let message = unsafe { take_message(message) };
        if failed || target.is_null() {
            return Err(Error::UnsupportedTriple {
                triple: options.triple.clone(),
                message,
            });
        }

        // SAFETY: `target` came from the registry for this triple; every
        // string is nul-terminated (or null where the shim accepts null) and
        // only read during the call; the enum values are in range.
        let raw = unsafe {
            ffi::ZigLLVMCreateTargetMachine(
                target,
                triple.as_ptr(),
                opt_ptr(&cpu),
                opt_ptr(&features),
                options.opt_level as c_int,
                options.reloc_model as c_int,
                options.code_model as c_int,
                options.function_sections,
                options.data_sections,
                options.float_abi as c_int,
                opt_ptr(&abi_name),
                options.emulated_tls,
            )
        };
        let raw = NonNull::new(raw).ok_or_else(|| Error::CreateTargetMachine {
            triple: options.triple.clone(),
        })?;
        Ok(TargetMachine {
            raw,
            triple: options.triple.clone(),
        })
    }

    /// The triple the machine was created for.
    pub fn triple(&self) -> &str {
        &self.triple
    }

    /// The machine's data layout string (`LLVMCreateTargetDataLayout`,
    /// `LLVMCopyStringRepOfTargetData`).
    pub fn data_layout(&self) -> String {
        // SAFETY: the machine is live; the target data is ours to dispose and
        // the string ours to free, and both are released here.
        unsafe {
            let data = ffi::LLVMCreateTargetDataLayout(self.raw.as_ptr());
            let text = take_message(ffi::LLVMCopyStringRepOfTargetData(data));
            ffi::LLVMDisposeTargetData(data);
            text
        }
    }

    /// Optimises `module` and writes the outputs `options` names
    /// (`ZigLLVMTargetMachineEmitToFile`).
    pub fn emit_to_file(
        &mut self,
        module: &mut Module<'_>,
        options: &EmitOptions,
    ) -> Result<EmitReport, Error> {
        self.emit(module, options, None)
    }

    /// Optimises `module` and emits the object file into memory
    /// (`ZigLLVMTargetMachineEmitObjectToMemory`); `options.bin_path` is
    /// ignored, the other outputs are written as with `emit_to_file`.
    pub fn emit_object_to_memory(
        &mut self,
        module: &mut Module<'_>,
        options: &EmitOptions,
    ) -> Result<(ObjectBuffer, EmitReport), Error> {
        let mut object = (ptr::null_mut(), 0);
        let report = self.emit(module, options, Some(&mut object))?;
        let buffer = ObjectBuffer {
            raw: NonNull::new(object.0).expect("the shim returned a null object buffer"),
            len: object.1,
        };
        Ok((buffer, report))
    }

    /// Emits to the files `options` names, or, with `object`, the object into
    /// a buffer the shim allocates and stores in `object`.
    fn emit(
        &mut self,
        module: &mut Module<'_>,
        options: &EmitOptions,
        object: Option<&mut (*mut c_char, usize)>,
    ) -> Result<EmitReport, Error> {
        let strings = EmitStrings::new(options)?;
        let mut time_report = ptr::null_mut();
        let report_out = if options.time_report {
            &mut time_report as *mut *mut c_char
        } else {
            ptr::null_mut()
        };
        let raw_options = raw_emit_options(options, &strings, report_out);
        let mark = module.context.diagnostics_mark();
        let mut message = ptr::null_mut();
        let failed = {
            let _guard = EMIT_LOCK
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            // SAFETY: the machine and module are live and exclusively
            // borrowed; `raw_options` and the strings it points to outlive
            // the call; the global lock serialises the process-wide options.
            // With `object`, the shim stores a `malloc`ed buffer and its
            // length there on success.
            unsafe {
                ffi::ZigLLVMSetMemoryIntrinsicStoreLimit(options.memory_intrinsic_store_limit);
                match object {
                    None => ffi::ZigLLVMTargetMachineEmitToFile(
                        self.raw.as_ptr(),
                        module.raw.as_ptr(),
                        &mut message,
                        &raw_options,
                    ),
                    Some((bytes, len)) => ffi::ZigLLVMTargetMachineEmitObjectToMemory(
                        self.raw.as_ptr(),
                        module.raw.as_ptr(),
                        &mut message,
                        &raw_options,
                        bytes,
                        len,
                    ),
                }
            }
        };
        // SAFETY: on failure `message` is a `strdup`ed string; otherwise null.
        let message = unsafe { take_message(message) };
        if failed {
            // Add the context's error diagnostics (inline asm errors, for
            // example).
            let errors = module.context.errors_since(mark, "");
            let message = match (message.is_empty(), errors.is_empty()) {
                (_, true) => message,
                (true, false) => errors,
                (false, false) => format!("{message}\n{errors}"),
            };
            return Err(Error::Emit { message });
        }
        Ok(EmitReport {
            // SAFETY: on success the shim stored a `malloc`ed string (or null)
            // in `time_report`, which `LLVMDisposeMessage` (`free`) releases.
            time_report: options
                .time_report
                .then(|| unsafe { take_message(time_report) }),
        })
    }
}

impl Drop for TargetMachine {
    fn drop(&mut self) {
        // SAFETY: the machine is live and owned.
        unsafe { ffi::LLVMDisposeTargetMachine(self.raw.as_ptr()) };
    }
}

/// An object file emitted into memory by
/// [`TargetMachine::emit_object_to_memory`]; freed with
/// `ZigLLVMFreeEmittedObject`.
pub struct ObjectBuffer {
    raw: NonNull<c_char>,
    len: usize,
}

impl Deref for ObjectBuffer {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        // SAFETY: the shim allocated at least `len` bytes (at least one) at
        // `raw` and filled them; they live until `Drop`.
        unsafe { std::slice::from_raw_parts(self.raw.as_ptr().cast(), self.len) }
    }
}

impl Drop for ObjectBuffer {
    fn drop(&mut self) {
        // SAFETY: the buffer came from the shim and is released only here.
        unsafe { ffi::ZigLLVMFreeEmittedObject(self.raw.as_ptr()) };
    }
}
