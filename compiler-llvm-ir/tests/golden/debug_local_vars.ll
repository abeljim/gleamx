; ModuleID = 'debug_local_vars'
source_filename = "debug_local_vars"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define i64 @locals(i64 %0) !dbg !0 {
entry:
  call void @llvm.dbg.value(metadata i64 %0, metadata !2, metadata !DIExpression()), !dbg !1
  %slot = alloca i64, align 8, !dbg !1
  store i64 %0, ptr %slot, align 8, !dbg !1
  call void @llvm.dbg.declare(metadata ptr %slot, metadata !3, metadata !DIExpression()), !dbg !1
  %pair = alloca { i64, i64 }, align 8, !dbg !1
  call void @llvm.dbg.declare(metadata ptr %pair, metadata !5, metadata !DIExpression()), !dbg !4
  %doubled = add i64 %0, %0, !dbg !4
  call void @llvm.dbg.value(metadata i64 %doubled, metadata !7, metadata !DIExpression()), !dbg !6
  call void @llvm.dbg.value(metadata i64 21, metadata !9, metadata !DIExpression()), !dbg !8
  call void @llvm.dbg.value(metadata i64 %doubled, metadata !10, metadata !DIExpression(4096, 64, 64)), !dbg !8
  call void @llvm.dbg.value(metadata i64 %doubled, metadata !11, metadata !DIExpression(16, 1, 34)), !dbg !8
  ret i64 %doubled, !dbg !12
}

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare void @llvm.dbg.value(metadata %0, metadata %1, metadata %2) #0

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare void @llvm.dbg.declare(metadata %0, metadata %1, metadata %2) #0

attributes #0 = { nounwind speculatable willreturn nofree nosync nocallback memory(none) }

!llvm.dbg.cu = !{!13}
!llvm.module.flags = !{!14, !15}

!0 = distinct !DISubprogram(name: "locals", scope: !16, file: !16, line: 5, type: !17, scopeLine: 5, flags: DIFlagPrototyped, spFlags: DISPFlagDefinition, unit: !13)
!1 = !DILocation(line: 5, column: 1, scope: !0, isImplicitCode: false)
!2 = !DILocalVariable(name: "n", arg: 1, scope: !0, file: !16, line: 5, type: !18)
!3 = !DILocalVariable(name: "slot", scope: !0, file: !16, line: 6, type: !18)
!4 = !DILocation(line: 7, column: 3, scope: !0, isImplicitCode: false)
!5 = !DILocalVariable(name: "pair", scope: !0, file: !16, line: 7, type: !19)
!6 = !DILocation(line: 8, column: 3, scope: !0, isImplicitCode: false)
!7 = !DILocalVariable(name: "doubled", scope: !0, file: !16, line: 8, type: !18)
!8 = !DILocation(line: 9, column: 3, scope: !0, isImplicitCode: false)
!9 = !DILocalVariable(name: "half", scope: !0, file: !16, line: 9, type: !18)
!10 = !DILocalVariable(name: "wide", scope: !0, file: !16, line: 10, type: !19)
!11 = !DILocalVariable(scope: !0, file: !16, line: 11, type: !18)
!12 = !DILocation(line: 12, column: 3, scope: !0, isImplicitCode: false)
!13 = distinct !DICompileUnit(language: DW_LANG_C99, file: !16, producer: "gleam", isOptimized: false, runtimeVersion: 0, emissionKind: FullDebug, splitDebugInlining: false)
!14 = !{i32 2, !"Debug Info Version", i32 3}
!15 = !{i32 7, !"Dwarf Version", i32 4}
!16 = !DIFile(filename: "locals.gleam", directory: "/src")
!17 = !DISubroutineType(types: !20)
!18 = !DIBasicType(name: "Int", size: 64, encoding: DW_ATE_signed)
!19 = !DICompositeType(tag: DW_TAG_structure_type, name: "Pair", scope: !13, size: 128, align: 64, elements: !21)
!20 = !{!18, !18}
!21 = !{!22, !23}
!22 = !DIDerivedType(tag: DW_TAG_member, name: "a", baseType: !18, size: 64, align: 64)
!23 = !DIDerivedType(tag: DW_TAG_member, name: "b", baseType: !18, size: 64, align: 64, offset: 64)
