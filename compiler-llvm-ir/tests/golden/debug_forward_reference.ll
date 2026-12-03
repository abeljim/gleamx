; ModuleID = 'debug_forward_reference'
source_filename = "debug_forward_reference"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@head = global ptr null, !dbg !0

!llvm.dbg.cu = !{!1}
!llvm.module.flags = !{!2, !3}

!0 = !DIGlobalVariableExpression(var: !4, expr: !DIExpression())
!1 = distinct !DICompileUnit(language: DW_LANG_C99, file: !5, producer: "gleam", isOptimized: false, runtimeVersion: 0, emissionKind: FullDebug, enums: !6, globals: !7, splitDebugInlining: false)
!2 = !{i32 2, !"Debug Info Version", i32 3}
!3 = !{i32 7, !"Dwarf Version", i32 4}
!4 = distinct !DIGlobalVariable(name: "head", scope: !1, file: !5, line: 7, type: !8, isLocal: false, isDefinition: true)
!5 = !DIFile(filename: "fwd.gleam", directory: "/src")
!6 = !{!9}
!7 = !{!0}
!8 = !DIDerivedType(tag: DW_TAG_pointer_type, baseType: !10, size: 64, align: 64)
!9 = !DICompositeType(tag: DW_TAG_enumeration_type, name: "Kind", scope: !1, baseType: !11, size: 64, align: 64, elements: !12)
!10 = !DICompositeType(tag: DW_TAG_structure_type, name: "Node", scope: !1, size: 128, align: 64, elements: !13)
!11 = !DIBasicType(name: "Int", size: 64, encoding: DW_ATE_signed)
!12 = !{!14}
!13 = !{!15, !16}
!14 = !DIEnumerator(name: "One", value: 1, isUnsigned: false)
!15 = !DIDerivedType(tag: DW_TAG_member, name: "value", scope: !10, baseType: !11, size: 64, align: 64)
!16 = !DIDerivedType(tag: DW_TAG_member, name: "next", scope: !10, baseType: !8, size: 64, align: 64, offset: 64)
