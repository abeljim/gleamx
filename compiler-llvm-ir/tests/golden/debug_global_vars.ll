; ModuleID = 'debug_global_vars'
source_filename = "debug_global_vars"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@counter = global i64 0, !dbg !0
@hidden = internal global i64 1, !dbg !1

!llvm.dbg.cu = !{!2}
!llvm.module.flags = !{!3, !4}

!0 = !DIGlobalVariableExpression(var: !5, expr: !DIExpression())
!1 = !DIGlobalVariableExpression(var: !6, expr: !DIExpression(35, 8))
!2 = distinct !DICompileUnit(language: DW_LANG_C99, file: !7, producer: "gleam", isOptimized: false, runtimeVersion: 0, emissionKind: FullDebug, globals: !8, splitDebugInlining: false)
!3 = !{i32 2, !"Debug Info Version", i32 3}
!4 = !{i32 7, !"Dwarf Version", i32 4}
!5 = distinct !DIGlobalVariable(name: "counter", linkageName: "module$counter", file: !7, line: 3, type: !9, isLocal: false, isDefinition: true)
!6 = distinct !DIGlobalVariable(name: "hidden", file: !7, line: 4, type: !9, isLocal: true, isDefinition: true)
!7 = !DIFile(filename: "globals.gleam", directory: "/src")
!8 = !{!0, !1}
!9 = !DIBasicType(name: "Int", size: 64, encoding: DW_ATE_signed)
