; ModuleID = 'debug_compile_unit'
source_filename = "debug_compile_unit"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

!llvm.dbg.cu = !{!0, !1}
!llvm.module.flags = !{!2, !3}

!0 = distinct !DICompileUnit(language: DW_LANG_C99, file: !4, producer: "gleam 1.13.0", isOptimized: false, runtimeVersion: 0, emissionKind: FullDebug, splitDebugInlining: false)
!1 = distinct !DICompileUnit(language: DW_LANG_C99, file: !5, producer: "gleam 1.13.0 (optimized)", isOptimized: true, runtimeVersion: 0, emissionKind: FullDebug, splitDebugInlining: false)
!2 = !{i32 2, !"Debug Info Version", i32 3}
!3 = !{i32 7, !"Dwarf Version", i32 4}
!4 = !DIFile(filename: "main.gleam", directory: "/src/project")
!5 = !DIFile(filename: "other.gleam", directory: ".")
