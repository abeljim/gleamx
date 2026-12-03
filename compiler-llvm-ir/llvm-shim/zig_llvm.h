/*
 * Copyright (c) 2015 Andrew Kelley
 *
 * This file is part of zig, which is MIT licensed.
 * See http://opensource.org/licenses/MIT
 */

// Vendored into compiler-llvm-ir from roc-lang/roc @ 4962c6b3f15027bb55c52c438d46b2333b9cbcea,
// `src/build/zig_llvm.h`, which is adapted from the Zig compiler at https://codeberg.org/ziglang/zig
// (MIT licensed, see LICENSE in this directory). Only the declarations the Rust bindings in
// `src/compile/llvm/bindings.rs` use are kept. `zig_llvm.cpp` lists every difference from
// Roc's copy.

#ifndef ZIG_ZIG_LLVM_HPP
#define ZIG_ZIG_LLVM_HPP

#include <stdbool.h>
#include <stddef.h>
#include <llvm-c/Core.h>
#include <llvm-c/Analysis.h>
#include <llvm-c/Target.h>
#include <llvm-c/TargetMachine.h>

#ifdef __cplusplus
#define ZIG_EXTERN_C extern "C"
#else
#define ZIG_EXTERN_C
#endif

// ATTENTION: If you modify this file, be sure to update the corresponding
// extern declarations in `src/compile/llvm/bindings.rs`.

// synchronize with llvm/include/Transforms/Instrumentation.h::SanitizerCoverageOptions::Type
// synchronize with bindings.rs::CoverageType
enum ZigLLVMCoverageType {
    ZigLLVMCoverageType_None = 0,
    ZigLLVMCoverageType_Function,
    ZigLLVMCoverageType_BB,
    ZigLLVMCoverageType_Edge
};

struct ZigLLVMCoverageOptions {
    ZigLLVMCoverageType CoverageType;
    bool IndirectCalls;
    bool TraceBB;
    bool TraceCmp;
    bool TraceDiv;
    bool TraceGep;
    bool Use8bitCounters;
    bool TracePC;
    bool TracePCGuard;
    bool Inline8bitCounters;
    bool InlineBoolFlag;
    bool PCTable;
    bool NoPrune;
    bool StackDepth;
    bool TraceLoads;
    bool TraceStores;
    bool CollectControlFlow;
};

// synchronize with llvm/include/Pass.h::ThinOrFullLTOPhase
// synchronize with bindings.rs::LtoPhase
enum ZigLLVMThinOrFullLTOPhase {
    ZigLLVMThinOrFullLTOPhase_None,
    ZigLLVMThinOrFullLTOPhase_ThinPreLink,
    ZigLLVMThinOrFullLTOPhase_ThinkPostLink,
    ZigLLVMThinOrFullLTOPhase_FullPreLink,
    ZigLLVMThinOrFullLTOPhase_FullPostLink,
};

// compiler-llvm-ir: O1, O2 and Os are additions (Zig and Roc only use Oz, O3
// and O0). They are appended so the original values keep their numbers.
enum ZigLLVMIROptimizationLevel {
    ZigLLVMIROptimizationLevel_Oz = 0,
    ZigLLVMIROptimizationLevel_O3,
    ZigLLVMIROptimizationLevel_O0,
    ZigLLVMIROptimizationLevel_O1,
    ZigLLVMIROptimizationLevel_O2,
    ZigLLVMIROptimizationLevel_Os,
};

struct ZigLLVMEmitOptions {
    bool is_debug;
    ZigLLVMIROptimizationLevel ir_opt_level;
    // If not null, and `ZigLLVMTargetMachineEmitToFile` returns `false` indicating success, this
    // `char *` will be populated with a `malloc`-allocated string containing the serialized (as
    // JSON) time report data. The caller is responsible for freeing that memory.
    char **time_report_out;
    bool tsan;
    bool sancov;
    ZigLLVMThinOrFullLTOPhase lto;
    bool allow_fast_isel;
    bool allow_machine_outliner;
    const char *asm_filename;
    const char *bin_filename;
    const char *llvm_ir_filename;
    const char *bitcode_filename;
    ZigLLVMCoverageOptions coverage;
    bool no_target_libcalls;
    bool lower_memory_intrinsics_to_loops;
};

// synchronize with llvm/include/Target/TargetOptions.h::FloatABI::ABIType
// synchronize with bindings.rs::FloatAbi
enum ZigLLVMFloatABI {
    ZigLLVMFloatABI_Default, // Target-specific (either soft or hard depending on triple, etc).
    ZigLLVMFloatABI_Soft,    // Soft float.
    ZigLLVMFloatABI_Hard     // Hard float.
};

ZIG_EXTERN_C bool ZigLLVMTargetMachineEmitToFile(LLVMTargetMachineRef targ_machine_ref, LLVMModuleRef module_ref,
    char **error_message, const ZigLLVMEmitOptions *options);

// Like `ZigLLVMTargetMachineEmitToFile`, but writes the object file into a buffer stored in
// `*out_bytes` (length in `*out_len`) instead of `options->bin_filename`, which is ignored. On
// success the caller owns the buffer and releases it with `ZigLLVMFreeEmittedObject`.
ZIG_EXTERN_C bool ZigLLVMTargetMachineEmitObjectToMemory(LLVMTargetMachineRef targ_machine_ref, LLVMModuleRef module_ref,
    char **error_message, const ZigLLVMEmitOptions *options, char **out_bytes, size_t *out_len);

ZIG_EXTERN_C void ZigLLVMFreeEmittedObject(char *bytes);

ZIG_EXTERN_C void ZigLLVMRunGlobalDCE(LLVMModuleRef module_ref);

ZIG_EXTERN_C LLVMTargetMachineRef ZigLLVMCreateTargetMachine(LLVMTargetRef T, const char *Triple,
    const char *CPU, const char *Features, LLVMCodeGenOptLevel Level, LLVMRelocMode Reloc,
    LLVMCodeModel CodeModel, bool function_sections, bool data_sections, ZigLLVMFloatABI float_abi,
    const char *abi_name, bool emulated_tls);

ZIG_EXTERN_C void ZigLLVMInitializeAllTargets();

/// Set the most stores LLVM's code generator expands an llvm.memcpy,
/// llvm.memmove or llvm.memset into, for both size and speed; 0 restores the
/// target's own limits. The setting is process-wide and read during code
/// generation, so a compile sets it before it emits.
ZIG_EXTERN_C void ZigLLVMSetMemoryIntrinsicStoreLimit(unsigned limit);

#endif
