; ModuleID = 'debug_subroutine_type_null'
source_filename = "debug_subroutine_type_null"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define void @untyped() !dbg !0 {
entry:
  ret void
}

!llvm.dbg.cu = !{!1}
!llvm.module.flags = !{!2, !3}

!0 = distinct !DISubprogram(name: "untyped", scope: !4, file: !4, line: 1, type: !5, scopeLine: 1, flags: 0, spFlags: DISPFlagDefinition, unit: !1)
!1 = distinct !DICompileUnit(language: DW_LANG_C99, file: !4, producer: "gleam", isOptimized: false, runtimeVersion: 0, emissionKind: FullDebug, splitDebugInlining: false)
!2 = !{i32 2, !"Debug Info Version", i32 3}
!3 = !{i32 7, !"Dwarf Version", i32 4}
!4 = !DIFile(filename: "sub.gleam", directory: "/src")
!5 = !DISubroutineType(types: null)
