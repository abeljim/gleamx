; ModuleID = 'debug_required_fields_none'
source_filename = "debug_required_fields_none"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define void @uses_nulls() !dbg !0 {
entry:
  ret void
}

!llvm.dbg.cu = !{!1}
!llvm.module.flags = !{!2, !3}

!0 = distinct !DISubprogram(name: "uses_nulls", scope: !4, file: !4, line: 1, type: !5, scopeLine: 1, flags: 0, spFlags: DISPFlagDefinition, unit: !1)
!1 = distinct !DICompileUnit(language: DW_LANG_C99, file: !4, producer: "gleam", isOptimized: false, runtimeVersion: 0, emissionKind: FullDebug, splitDebugInlining: false)
!2 = !{i32 2, !"Debug Info Version", i32 3}
!3 = !{i32 7, !"Dwarf Version", i32 4}
!4 = !DIFile(filename: "required.gleam", directory: "/src")
!5 = !DISubroutineType(types: !6)
!6 = !{!7, !8}
!7 = !DIDerivedType(tag: DW_TAG_pointer_type, baseType: null, size: 64, align: 64)
!8 = !DICompositeType(tag: DW_TAG_enumeration_type, name: "Kind", scope: !1, file: !9, line: 3, baseType: !10, size: 32, align: 32, elements: !11)
!9 = !DIFile(filename: "", directory: "")
!10 = !DIBasicType(name: "Int", size: 32, encoding: DW_ATE_signed)
!11 = !{!12}
!12 = !DIEnumerator(name: "", value: 1, isUnsigned: false)
