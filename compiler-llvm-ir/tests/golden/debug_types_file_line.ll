; ModuleID = 'debug_types_file_line'
source_filename = "debug_types_file_line"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define void @uses_types() !dbg !0 {
entry:
  ret void
}

!llvm.dbg.cu = !{!1}
!llvm.module.flags = !{!2, !3}

!0 = distinct !DISubprogram(name: "uses_types", scope: !4, file: !4, line: 20, type: !5, scopeLine: 20, flags: 0, spFlags: DISPFlagDefinition, unit: !1)
!1 = distinct !DICompileUnit(language: DW_LANG_C99, file: !4, producer: "gleam", isOptimized: false, runtimeVersion: 0, emissionKind: FullDebug, splitDebugInlining: false)
!2 = !{i32 2, !"Debug Info Version", i32 3}
!3 = !{i32 7, !"Dwarf Version", i32 4}
!4 = !DIFile(filename: "types.gleam", directory: "/src")
!5 = !DISubroutineType(types: !6)
!6 = !{!7, !8}
!7 = !DIDerivedType(tag: DW_TAG_typedef, name: "Coord", scope: !1, file: !4, line: 9, baseType: !9, size: 0, align: 0)
!8 = !DICompositeType(tag: DW_TAG_array_type, baseType: !10, size: 256, align: 256, flags: DIFlagVector, elements: !11)
!9 = !DICompositeType(tag: DW_TAG_structure_type, name: "Point", scope: !1, file: !4, line: 5, size: 128, align: 64, elements: !12)
!10 = !DIBasicType(name: "Float", size: 64, encoding: DW_ATE_float)
!11 = !{!13}
!12 = !{!14, !15}
!13 = !DISubrange(count: 4, lowerBound: 0)
!14 = !DIDerivedType(tag: DW_TAG_member, name: "x", file: !4, line: 6, baseType: !10, size: 64, align: 64)
!15 = !DIDerivedType(tag: DW_TAG_member, name: "y", file: !4, line: 7, baseType: !10, size: 64, align: 64, offset: 64)
