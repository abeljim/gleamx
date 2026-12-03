; ModuleID = 'debug_types'
source_filename = "debug_types"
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
!6 = !{!7, !8, !9, !10, !11, !12, !13, !14, !15, !16, !17, !18}
!7 = !DIBasicType(name: "Bool", size: 8, encoding: DW_ATE_boolean)
!8 = !DIBasicType(name: "i32", size: 32, encoding: DW_ATE_signed)
!9 = !DIBasicType(name: "Float", size: 64, encoding: DW_ATE_float)
!10 = !DIBasicType(size: 16, encoding: DW_ATE_signed)
!11 = !DIDerivedType(tag: DW_TAG_pointer_type, baseType: !19, size: 64, align: 64)
!12 = !DIDerivedType(tag: DW_TAG_typedef, name: "Byte", scope: !1, baseType: !19, size: 0, align: 0)
!13 = !DICompositeType(tag: DW_TAG_structure_type, name: "Point", scope: !1, size: 128, align: 64, elements: !20)
!14 = !DICompositeType(tag: DW_TAG_union_type, name: "Either", scope: !1, size: 64, align: 64, elements: !21)
!15 = !DICompositeType(tag: DW_TAG_enumeration_type, name: "Color", scope: !1, baseType: !19, size: 8, align: 8, elements: !22)
!16 = !DICompositeType(tag: DW_TAG_enumeration_type, name: "Wide", scope: !1, size: 128, align: 128, elements: !23)
!17 = !DICompositeType(tag: DW_TAG_array_type, baseType: !8, size: 384, align: 32, elements: !24)
!18 = !DICompositeType(tag: DW_TAG_array_type, baseType: !19, size: 0, align: 8, elements: !25)
!19 = !DIBasicType(name: "u8", size: 8, encoding: DW_ATE_unsigned)
!20 = !{!26, !27}
!21 = !{!28, !29}
!22 = !{!30, !31, !32}
!23 = !{!33}
!24 = !{!34, !35}
!25 = !{!36}
!26 = !DIDerivedType(tag: DW_TAG_member, name: "x", baseType: !9, size: 64, align: 64)
!27 = !DIDerivedType(tag: DW_TAG_member, name: "y", baseType: !9, size: 64, align: 64, offset: 64)
!28 = !DIDerivedType(tag: DW_TAG_member, name: "int", baseType: !8, size: 32, align: 32)
!29 = !DIDerivedType(tag: DW_TAG_member, name: "float", baseType: !9, size: 64, align: 64)
!30 = !DIEnumerator(name: "Red", value: 0, isUnsigned: true)
!31 = !DIEnumerator(name: "Blue", value: 255, isUnsigned: true)
!32 = !DIEnumerator(name: "Negative", value: -1, isUnsigned: false)
!33 = !DIEnumerator(name: "Huge", value: 1267650600228229401496703205376, isUnsigned: true)
!34 = !DISubrange(count: 3, lowerBound: 0)
!35 = !DISubrange(count: 4, lowerBound: 1)
!36 = !DISubrange()
