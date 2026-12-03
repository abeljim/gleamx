// Adapted from the Zig compiler at https://codeberg.org/ziglang/zig and licensed under the MIT license. Thanks, Zig team!
//
// Copyright (c) 2015 Andrew Kelley and Zig contributors; MIT licensed, see LICENSE in this directory.
//
// Vendored into compiler-llvm-ir from roc-lang/roc @ 4962c6b3f15027bb55c52c438d46b2333b9cbcea,
// `src/build/zig_llvm.cpp`. Only the functions the Rust bindings in `src/compile/llvm/bindings.rs`
// call are kept, with everything they depend on; the LLD drivers, archive and import library
// writers, opt-bisect and broken-debug-info hooks, and command line parsing are dropped.
//
// Differences from Roc's copy:
// - Removed: ZigLLVMSetOptBisectLimit, ZigDiagnosticHandler, ZigLLVMEnableBrokenDebugInfoCheck,
//   ZigLLVMGetBrokenDebugInfo, ZigLLVMParseCommandLineOptions, ZigLLVMWriteImportLibrary,
//   ZigLLVMWriteArchiveFlattened, ZigLLVMWriteArchive, the ZigLLDLink* drivers,
//   ZigLLDFreeDiagnostics, and the ZigLLVMArchiveKind static_asserts; the LLD, Object and
//   unused Transforms includes they needed.
// - ZigLLVMIROptimizationLevel gains O1, O2 and Os (appended, so Oz/O3/O0 keep their values),
//   mapped in toLLVMOptimizationLevel.
// Everything else is Roc's code unchanged, including its pass pipeline tuning (late
// re-vectorization, explicit loop unrolling) and the memset_pattern libcalls it marks unavailable.

/*
 * The point of this file is to contain all the LLVM C++ API interaction so that:
 * 1. The compile time of other files is kept under control.
 * 2. Provide a C interface to the LLVM functions we need for self-hosting purposes.
 * 3. Prevent C++ from infecting the rest of the project.
 */

#include "zig_llvm.h"

#if __GNUC__ >= 9
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Winit-list-lifetime"
#endif

#include <llvm/ADT/SmallVector.h>
#include <llvm/Analysis/AliasAnalysis.h>
#include <llvm/Analysis/TargetLibraryInfo.h>
#include <llvm/Analysis/TargetTransformInfo.h>
#include <llvm/Bitcode/BitcodeWriter.h>
#include <llvm/IR/DiagnosticInfo.h>
#include <llvm/IR/Instructions.h>
#include <llvm/IR/IntrinsicInst.h>
#include <llvm/IR/LegacyPassManager.h>
#include <llvm/IR/Module.h>
#include <llvm/IR/PassManager.h>
#include <llvm/IR/Verifier.h>
#include <llvm/InitializePasses.h>
#include <llvm/MC/TargetRegistry.h>
#include <llvm/Passes/OptimizationLevel.h>
#include <llvm/Passes/PassBuilder.h>
#include <llvm/Transforms/Vectorize/LoopVectorize.h>
#include <llvm/Transforms/Vectorize/SLPVectorizer.h>
#include <llvm/Transforms/Scalar/LoopUnrollPass.h>
#include <llvm/Transforms/Scalar/SROA.h>
#include <llvm/Transforms/Scalar/SimplifyCFG.h>
#include <llvm/Transforms/InstCombine/InstCombine.h>
#include <llvm/Passes/StandardInstrumentations.h>
#include <llvm/PassRegistry.h>
#include <llvm/Support/CommandLine.h>
#include <llvm/Support/ErrorHandling.h>
#include <llvm/Support/FileSystem.h>
#include <llvm/Support/Path.h>
#include <llvm/Support/Process.h>
#include <llvm/Support/TimeProfiler.h>
#include <llvm/Support/Timer.h>
#include <llvm/Support/raw_ostream.h>
#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>
#include <llvm/Target/TargetMachine.h>
#include <llvm/Target/TargetOptions.h>
#include <llvm/Target/CodeGenCWrappers.h>
#include <llvm/Transforms/IPO.h>
#include <llvm/Transforms/IPO/GlobalDCE.h>
#include <llvm/Transforms/Instrumentation/ThreadSanitizer.h>
#include <llvm/Transforms/Instrumentation/SanitizerCoverage.h>
#include <llvm/Transforms/Scalar.h>
#include <llvm/Transforms/Utils.h>
#include <llvm/Transforms/Utils/AddDiscriminators.h>
#include <llvm/Transforms/Utils/LowerMemIntrinsics.h>

#if __GNUC__ >= 9
#pragma GCC diagnostic pop
#endif

#include <new>
#include <utility>

#include <stdlib.h>

using namespace llvm;

#ifndef NDEBUG
static const bool assertions_on = true;
#else
static const bool assertions_on = false;
#endif

static OptimizationLevel toLLVMOptimizationLevel(ZigLLVMIROptimizationLevel level) {
    switch (level) {
        case ZigLLVMIROptimizationLevel_Oz:
            return OptimizationLevel::Oz;
        case ZigLLVMIROptimizationLevel_O3:
            return OptimizationLevel::O3;
        case ZigLLVMIROptimizationLevel_O0:
            return OptimizationLevel::O0;
        // compiler-llvm-ir additions.
        case ZigLLVMIROptimizationLevel_O1:
            return OptimizationLevel::O1;
        case ZigLLVMIROptimizationLevel_O2:
            return OptimizationLevel::O2;
        case ZigLLVMIROptimizationLevel_Os:
            return OptimizationLevel::Os;
    }

    llvm_unreachable("invalid LLVM IR optimization level");
}

namespace {
struct LowerMemoryIntrinsicsPass : PassInfoMixin<LowerMemoryIntrinsicsPass> {
    TargetIRAnalysis target_ir_analysis;

    explicit LowerMemoryIntrinsicsPass(TargetIRAnalysis target_ir_analysis)
        : target_ir_analysis(std::move(target_ir_analysis)) {}

    PreservedAnalyses run(Function &function, FunctionAnalysisManager &function_am) {
        SmallVector<Instruction *, 16> intrinsics;

        for (BasicBlock &block : function) {
            for (Instruction &instruction : block) {
                if (isa<MemCpyInst>(&instruction) ||
                    isa<MemMoveInst>(&instruction) ||
                    isa<MemSetInst>(&instruction) ||
                    isa<MemSetPatternInst>(&instruction)) {
                    intrinsics.push_back(&instruction);
                }
            }
        }

        if (intrinsics.empty()) {
            return PreservedAnalyses::all();
        }

        TargetTransformInfo tti = target_ir_analysis.run(function, function_am);
        bool changed = false;

        for (Instruction *instruction : intrinsics) {
            if (auto *memcpy = dyn_cast<MemCpyInst>(instruction)) {
                expandMemCpyAsLoop(memcpy, tti);
                instruction->eraseFromParent();
                changed = true;
            } else if (auto *memmove = dyn_cast<MemMoveInst>(instruction)) {
                if (expandMemMoveAsLoop(memmove, tti)) {
                    instruction->eraseFromParent();
                    changed = true;
                }
            } else if (auto *memset = dyn_cast<MemSetInst>(instruction)) {
                expandMemSetAsLoop(memset);
                instruction->eraseFromParent();
                changed = true;
            } else if (auto *memset_pattern = dyn_cast<MemSetPatternInst>(instruction)) {
                expandMemSetPatternAsLoop(memset_pattern);
                instruction->eraseFromParent();
                changed = true;
            }
        }

        return changed ? PreservedAnalyses::none() : PreservedAnalyses::all();
    }
};
} // end anonymous namespace

LLVMTargetMachineRef ZigLLVMCreateTargetMachine(LLVMTargetRef T, const char *Triple,
    const char *CPU, const char *Features, LLVMCodeGenOptLevel Level, LLVMRelocMode Reloc,
    LLVMCodeModel CodeModel, bool function_sections, bool data_sections, ZigLLVMFloatABI float_abi,
    const char *abi_name, bool emulated_tls)
{
    std::optional<Reloc::Model> RM;
    switch (Reloc){
        case LLVMRelocStatic:
            RM = Reloc::Static;
            break;
        case LLVMRelocPIC:
            RM = Reloc::PIC_;
            break;
        case LLVMRelocDynamicNoPic:
            RM = Reloc::DynamicNoPIC;
            break;
        case LLVMRelocROPI:
            RM = Reloc::ROPI;
            break;
        case LLVMRelocRWPI:
            RM = Reloc::RWPI;
            break;
        case LLVMRelocROPI_RWPI:
            RM = Reloc::ROPI_RWPI;
            break;
        default:
            break;
    }

    bool JIT;
    std::optional<CodeModel::Model> CM = unwrap(CodeModel, JIT);

    CodeGenOptLevel OL;
    switch (Level) {
        case LLVMCodeGenLevelNone:
            OL = CodeGenOptLevel::None;
            break;
        case LLVMCodeGenLevelLess:
            OL = CodeGenOptLevel::Less;
            break;
        case LLVMCodeGenLevelAggressive:
            OL = CodeGenOptLevel::Aggressive;
            break;
        default:
            OL = CodeGenOptLevel::Default;
            break;
    }

    TargetOptions opt;

    opt.UseInitArray = true;
    opt.FunctionSections = function_sections;
    opt.DataSections = data_sections;
    switch (float_abi) {
        case ZigLLVMFloatABI_Default:
            opt.FloatABIType = FloatABI::Default;
            break;
        case ZigLLVMFloatABI_Soft:
            opt.FloatABIType = FloatABI::Soft;
            break;
        case ZigLLVMFloatABI_Hard:
            opt.FloatABIType = FloatABI::Hard;
            break;
    }

    if (abi_name != nullptr) {
        opt.MCOptions.ABIName = abi_name;
    }

    if (emulated_tls) {
        opt.EmulatedTLS = true;
    }

    TargetMachine *TM = reinterpret_cast<Target*>(T)->createTargetMachine(llvm::Triple(Triple), CPU, Features, opt, RM, CM,
            OL, JIT);
    return reinterpret_cast<LLVMTargetMachineRef>(TM);
}

namespace {
// Path of the time-trace report to write. Empty disables time tracing; a
// developer who wants a trace sets a path here and rebuilds the compiler.
constexpr const char *kTimeTraceFile = "";
// Minimum duration, in milliseconds, of an event recorded in the time trace.
constexpr unsigned kTimeTraceGranularityMs = 500U;

// LLVM's time profiler can provide a hierarchy view of the time spent
// in each component. It generates JSON report in Chrome's "Trace Event"
// format. So the report can be easily visualized by the Chrome browser.
struct TimeTracerRAII {
  // Granularity in ms
  unsigned TimeTraceGranularity;
  StringRef TimeTraceFile, OutputFilename;
  bool EnableTimeTrace;

  TimeTracerRAII(StringRef ProgramName, StringRef OF)
    : TimeTraceGranularity(kTimeTraceGranularityMs),
      TimeTraceFile(kTimeTraceFile),
      OutputFilename(OF),
      EnableTimeTrace(!TimeTraceFile.empty()) {
    if (EnableTimeTrace) {
      llvm::timeTraceProfilerInitialize(TimeTraceGranularity, ProgramName);
    }
  }

  ~TimeTracerRAII() {
    if (EnableTimeTrace) {
      if (auto E = llvm::timeTraceProfilerWrite(TimeTraceFile, OutputFilename)) {
        handleAllErrors(std::move(E), [&](const StringError &SE) {
          errs() << SE.getMessage() << "\n";
        });
        return;
      }
      timeTraceProfilerCleanup();
    }
  }
};
} // end anonymous namespace

static SanitizerCoverageOptions getSanCovOptions(ZigLLVMCoverageOptions z) {
    SanitizerCoverageOptions o;
    o.CoverageType = (SanitizerCoverageOptions::Type)z.CoverageType;
    o.IndirectCalls = z.IndirectCalls;
    o.TraceBB = z.TraceBB;
    o.TraceCmp = z.TraceCmp;
    o.TraceDiv = z.TraceDiv;
    o.TraceGep = z.TraceGep;
    o.Use8bitCounters = z.Use8bitCounters;
    o.TracePC = z.TracePC;
    o.TracePCGuard = z.TracePCGuard;
    o.Inline8bitCounters = z.Inline8bitCounters;
    o.InlineBoolFlag = z.InlineBoolFlag;
    o.PCTable = z.PCTable;
    o.NoPrune = z.NoPrune;
    o.StackDepth = z.StackDepth;
    o.TraceLoads = z.TraceLoads;
    o.TraceStores = z.TraceStores;
    o.CollectControlFlow = z.CollectControlFlow;
    return o;
}

ZIG_EXTERN_C void ZigLLVMRunGlobalDCE(LLVMModuleRef module_ref) {
    Module &llvm_module = *unwrap(module_ref);

    PipelineTuningOptions pipeline_opts;
    PassBuilder pass_builder(nullptr, pipeline_opts, std::nullopt, nullptr);
    ModuleAnalysisManager module_am;
    pass_builder.registerModuleAnalyses(module_am);

    ModulePassManager module_pm;
    module_pm.addPass(GlobalDCEPass());
    module_pm.run(llvm_module, module_am);
}

static bool openEmitFile(const char *filename, std::unique_ptr<raw_fd_ostream> &dest, char **error_message) {
    if (!filename) return false;
    std::error_code EC;
    dest.reset(new(std::nothrow) raw_fd_ostream(filename, EC, sys::fs::OF_None));
    if (EC) {
        *error_message = strdup((const char *)StringRef(EC.message()).bytes_begin());
        return true;
    }
    return false;
}

// Runs the optimization and code generation pipeline, writing the object (or
// LTO bitcode) to `dest_bin` when it is non-null. The assembly and bitcode
// outputs named in `options` are written to their files.
static bool emitWithBinStream(LLVMTargetMachineRef targ_machine_ref, LLVMModuleRef module_ref,
    char **error_message, const ZigLLVMEmitOptions *options, raw_pwrite_stream *dest_bin,
    const char *time_trace_name)
{
    TimePassesIsEnabled = options->time_report_out != nullptr;

    std::unique_ptr<raw_fd_ostream> dest_asm, dest_bitcode;
    if (openEmitFile(options->asm_filename, dest_asm, error_message)) return true;
    if (openEmitFile(options->bitcode_filename, dest_bitcode, error_message)) return true;

    auto PID = sys::Process::getProcessId();
    std::string ProcName = "zig-";
    ProcName += std::to_string(PID);
    TimeTracerRAII TimeTracer(ProcName, time_trace_name);

    TargetMachine &target_machine = *reinterpret_cast<TargetMachine*>(targ_machine_ref);

    if (options->allow_fast_isel) {
        target_machine.setO0WantsFastISel(true);
    } else {
        target_machine.setFastISel(false);
    }

    if (!options->allow_machine_outliner) {
        target_machine.setMachineOutliner(false);
    }

    Module &llvm_module = *unwrap(module_ref);

    // Pipeline configurations
    const OptimizationLevel opt_level = toLLVMOptimizationLevel(options->ir_opt_level);
    PipelineTuningOptions pipeline_opts;
    // Loop unrolling is scheduled explicitly rather than by the pipeline: full
    // unrolling keeps its place in the simplification pipeline (see the loop
    // optimizer callback below), while runtime unrolling runs after the second
    // vectorization attempt. The pipeline's own runtime unroll would run before
    // that attempt, and a loop the vectorizer first sees already unrolled is
    // vectorized as interleaved strided groups, spending a shuffle sequence
    // per vector on a loop whose iterations are plain lane arithmetic.
    const bool unroll_loops = !options->is_debug;
    pipeline_opts.LoopUnrolling = false;
    pipeline_opts.SLPVectorization = !options->is_debug;
    pipeline_opts.LoopVectorization = false; // https://github.com/llvm/llvm-project/issues/186922
    pipeline_opts.LoopInterleaving = !options->is_debug;
    pipeline_opts.MergeFunctions = !options->is_debug;

    // Instrumentations
    PassInstrumentationCallbacks instr_callbacks;
    StandardInstrumentations std_instrumentations(llvm_module.getContext(), false);
    std_instrumentations.registerCallbacks(instr_callbacks);

    std::optional<PGOOptions> opt_pgo_options = {};
    PassBuilder pass_builder(&target_machine, pipeline_opts,
                             opt_pgo_options, &instr_callbacks);

    LoopAnalysisManager loop_am;
    FunctionAnalysisManager function_am;
    CGSCCAnalysisManager cgscc_am;
    ModuleAnalysisManager module_am;

    // Register the AA manager first so that our version is the one used
    function_am.registerPass([&] {
      return pass_builder.buildDefaultAAPipeline();
    });

    Triple target_triple(llvm_module.getTargetTriple());
    auto tlii = std::make_unique<TargetLibraryInfoImpl>(target_triple);
    if (options->no_target_libcalls) {
        tlii->disableAllFunctions();
    }
    // Compiled Roc code may call only the C routines its own private runtime
    // or its provider defines (`shim_symbols.llvm_private_runtime_set`,
    // `c_memory_set` and `c_math_set`). Darwin's pattern fills are not among
    // them: neither the private runtime, the freestanding default platform,
    // nor the compiler's in-process loader defines them.
    tlii->setUnavailable(LibFunc_memset_pattern4);
    tlii->setUnavailable(LibFunc_memset_pattern8);
    tlii->setUnavailable(LibFunc_memset_pattern16);
    function_am.registerPass([&] { return TargetLibraryAnalysis(*tlii); });

    // Initialize the AnalysisManagers
    pass_builder.registerModuleAnalyses(module_am);
    pass_builder.registerCGSCCAnalyses(cgscc_am);
    pass_builder.registerFunctionAnalyses(function_am);
    pass_builder.registerLoopAnalyses(loop_am);
    pass_builder.crossRegisterProxies(loop_am, function_am, cgscc_am, module_am);

    pass_builder.registerPipelineStartEPCallback([&](ModulePassManager &module_pm, OptimizationLevel level) {
        // Verify the input
        if (assertions_on) {
            module_pm.addPass(VerifierPass());
        }

        module_pm.addPass(createModuleToFunctionPassAdaptor(AddDiscriminatorsPass()));
    });

    // `LoopUnrolling = false` limits the simplification pipeline's full unroll
    // to loops whose metadata forces it. This callback runs immediately before
    // that pass, so adding an unrestricted full unroll here restores it at the
    // same position.
    pass_builder.registerLoopOptimizerEndEPCallback([&](LoopPassManager &loop_pm, OptimizationLevel level) {
        if (unroll_loops) {
            loop_pm.addPass(LoopFullUnrollPass(level.getSpeedupLevel(), /*OnlyWhenForced=*/false, pipeline_opts.ForgetAllSCEVInLoopUnroll));
        }
    });

    const bool early_san = options->is_debug;

    pass_builder.registerOptimizerEarlyEPCallback([&](ModulePassManager &module_pm, OptimizationLevel level, ThinOrFullLTOPhase lto_phase) {
        if (early_san) {
            // Code coverage instrumentation.
            if (options->sancov) {
                module_pm.addPass(SanitizerCoveragePass(getSanCovOptions(options->coverage)));
            }

            // Thread sanitizer
            if (options->tsan) {
                module_pm.addPass(ModuleThreadSanitizerPass());
                module_pm.addPass(createModuleToFunctionPassAdaptor(ThreadSanitizerPass()));
            }
        }
    });

    pass_builder.registerOptimizerLastEPCallback([&](ModulePassManager &module_pm, OptimizationLevel level, ThinOrFullLTOPhase lto_phase) {
        if (!early_san) {
            // Thread sanitizer
            if (options->tsan) {
                module_pm.addPass(ModuleThreadSanitizerPass());
                module_pm.addPass(createModuleToFunctionPassAdaptor(ThreadSanitizerPass()));
            }
        }

        // Verify the output
        if (assertions_on) {
            module_pm.addPass(VerifierPass());
        }
    });

    ModulePassManager module_pm;
    // Initialize the PassManager
    if (opt_level == OptimizationLevel::O0) {
      module_pm = pass_builder.buildO0DefaultPipeline(opt_level, static_cast<ThinOrFullLTOPhase>(options->lto));
    } else if (options->lto) {
      module_pm = pass_builder.buildLTOPreLinkDefaultPipeline(opt_level);
    } else {
      module_pm = pass_builder.buildPerModuleDefaultPipeline(opt_level);
    }

    // Unfortunately we don't have new PM for code generation
    legacy::PassManager codegen_pm;
    codegen_pm.add(
      createTargetTransformInfoWrapperPass(target_machine.getTargetIRAnalysis()));

    if (dest_bin && !options->lto) {
        if (target_machine.addPassesToEmitFile(codegen_pm, *dest_bin, nullptr, CodeGenFileType::ObjectFile)) {
            *error_message = strdup("TargetMachine can't emit an object file");
            return true;
        }
    }
    if (dest_asm) {
        if (target_machine.addPassesToEmitFile(codegen_pm, *dest_asm, nullptr, CodeGenFileType::AssemblyFile)) {
            *error_message = strdup("TargetMachine can't emit an assembly file");
            return true;
        }
    }

    // Optimization phase
    module_pm.run(llvm_module, module_am);

    // A second vectorization attempt. Roc emits list bounds and uniqueness
    // checks as ordinary calls, so a loop that will end up as pure lane
    // arithmetic still holds a call when the pipeline's vectorizer runs, and
    // only the later passes that prove the check redundant leave it in a
    // shape a vectorizer would take. Running one after those passes catches
    // the loops the first attempt could not see.
    if (opt_level != OptimizationLevel::O0) {
        FunctionPassManager revectorize_pm;
        revectorize_pm.addPass(LoopVectorizePass());
        revectorize_pm.addPass(SLPVectorizerPass());
        revectorize_pm.addPass(InstCombinePass());
        revectorize_pm.addPass(SimplifyCFGPass());
        // Runtime unrolling follows vectorization, as in LLVM's default
        // pipeline, with the cleanup that pipeline runs after it.
        if (unroll_loops) {
            revectorize_pm.addPass(LoopUnrollPass(LoopUnrollOptions(opt_level.getSpeedupLevel(), /*OnlyWhenForced=*/false, pipeline_opts.ForgetAllSCEVInLoopUnroll)));
            revectorize_pm.addPass(SROAPass(SROAOptions::PreserveCFG));
            revectorize_pm.addPass(InstCombinePass());
            revectorize_pm.addPass(SimplifyCFGPass());
        }

        for (Function &function : llvm_module) {
            if (!function.isDeclaration()) {
                revectorize_pm.run(function, function_am);
            }
        }
    }

    if (options->lower_memory_intrinsics_to_loops) {
        FunctionPassManager lower_mem_pm;
        lower_mem_pm.addPass(LowerMemoryIntrinsicsPass(target_machine.getTargetIRAnalysis()));

        for (Function &function : llvm_module) {
            if (!function.isDeclaration()) {
                lower_mem_pm.run(function, function_am);
            }
        }

        if (assertions_on) {
            std::string verify_error;
            raw_string_ostream verify_stream(verify_error);
            if (verifyModule(llvm_module, &verify_stream)) {
                verify_stream.flush();
                *error_message = strdup(verify_error.c_str());
                return true;
            }
        }
    }

    // Code coverage instrumentation for non-debug builds runs after the late
    // vectorization and unrolling pass so coverage counters and trace calls do
    // not block vectorization or get duplicated by unrolling. Debug builds
    // instrument early via OptimizerEarlyEPCallback.
    if (!early_san && options->sancov) {
        module_am.invalidate(llvm_module, PreservedAnalyses::none());
        ModulePassManager sancov_pm;
        sancov_pm.addPass(SanitizerCoveragePass(getSanCovOptions(options->coverage)));
        if (assertions_on) {
            sancov_pm.addPass(VerifierPass());
        }
        sancov_pm.run(llvm_module, module_am);
    }

    // Code generation phase
    codegen_pm.run(llvm_module);

    if (options->llvm_ir_filename) {
        if (LLVMPrintModuleToFile(module_ref, options->llvm_ir_filename, error_message)) {
            return true;
        }
    }

    if (dest_bin && options->lto) {
        WriteBitcodeToFile(llvm_module, *dest_bin);
    }
    if (dest_bitcode) {
        WriteBitcodeToFile(llvm_module, *dest_bitcode);
    }

    // This must only happen once we know we've succeeded and will be returning `false`, because
    // this code `malloc`s memory which will become owned by the caller (in Zig code).
    if (options->time_report_out != nullptr) {
        std::string out_str;
        auto os = raw_string_ostream(out_str);
        TimerGroup::printAll(os);
        TimerGroup::clearAll();
        // On allocation failure the report stays null, which the caller reports as out of memory.
        auto c_str = (char *)malloc(out_str.length() + 1);
        if (c_str != nullptr) {
            strcpy(c_str, out_str.c_str());
        }
        *options->time_report_out = c_str;
    }
    return false;
}

ZIG_EXTERN_C bool ZigLLVMTargetMachineEmitToFile(LLVMTargetMachineRef targ_machine_ref, LLVMModuleRef module_ref,
    char **error_message, const ZigLLVMEmitOptions *options)
{
    std::unique_ptr<raw_fd_ostream> dest_bin;
    if (openEmitFile(options->bin_filename, dest_bin, error_message)) return true;
    return emitWithBinStream(targ_machine_ref, module_ref, error_message, options, dest_bin.get(),
        options->bin_filename ? options->bin_filename : options->asm_filename);
}

ZIG_EXTERN_C bool ZigLLVMTargetMachineEmitObjectToMemory(LLVMTargetMachineRef targ_machine_ref, LLVMModuleRef module_ref,
    char **error_message, const ZigLLVMEmitOptions *options, char **out_bytes, size_t *out_len)
{
    SmallVector<char, 0> object_buf;
    raw_svector_ostream dest_bin(object_buf);
    if (emitWithBinStream(targ_machine_ref, module_ref, error_message, options, &dest_bin, "<memory>")) {
        return true;
    }

    char *bytes = (char *)malloc(object_buf.size() > 0 ? object_buf.size() : 1);
    if (bytes == nullptr) {
        *error_message = strdup("out of memory copying the emitted object");
        return true;
    }
    memcpy(bytes, object_buf.data(), object_buf.size());
    *out_bytes = bytes;
    *out_len = object_buf.size();
    return false;
}

ZIG_EXTERN_C void ZigLLVMFreeEmittedObject(char *bytes) {
    free(bytes);
}

void ZigLLVMSetMemoryIntrinsicStoreLimit(unsigned limit) {
    // LLVM's code generator reads these options each time it decides whether
    // to expand an llvm.memcpy, llvm.memmove or llvm.memset into loads and
    // stores, and a value of 0 means the target's own limits.
    auto &options = cl::getRegisteredOptions();
    for (const char *name : {"max-store-memcpy", "max-store-memmove", "max-store-memset"}) {
        auto entry = options.find(name);
        if (entry == options.end())
            llvm_unreachable("LLVM registers the memory intrinsic store limit options");
        *static_cast<cl::opt<unsigned> *>(entry->second) = limit;
    }
}

// Initialize all LLVM targets for compilation
void ZigLLVMInitializeAllTargets() {
    LLVMInitializeAllTargetInfos();
    LLVMInitializeAllTargets();
    LLVMInitializeAllTargetMCs();
    LLVMInitializeAllAsmParsers();
    LLVMInitializeAllAsmPrinters();
}

static_assert((FloatABI::ABIType)ZigLLVMFloatABI_Default == FloatABI::ABIType::Default, "");
static_assert((FloatABI::ABIType)ZigLLVMFloatABI_Soft == FloatABI::ABIType::Soft, "");
static_assert((FloatABI::ABIType)ZigLLVMFloatABI_Hard == FloatABI::ABIType::Hard, "");
