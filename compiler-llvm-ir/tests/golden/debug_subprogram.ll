; ModuleID = 'debug_subprogram'
source_filename = "debug_subprogram"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define i64 @outer(i64 %0) !dbg !0 {
entry:
  %a = add i64 %0, 1, !dbg !1
  %a2 = add i64 %a, %a, !dbg !1
  %c = mul i64 %a2, %a2, !dbg !2
  %d = sub i64 %c, %a, !dbg !3
  %e = xor i64 %d, %a
  ret i64 %e, !dbg !4
}

define void @has_decl_sp() !dbg !5 {
entry:
  ret void, !dbg !6
}

!llvm.dbg.cu = !{!7}
!llvm.module.flags = !{!8, !9}

!0 = distinct !DISubprogram(name: "outer", linkageName: "module$outer", scope: !10, file: !10, line: 10, type: !11, scopeLine: 11, flags: DIFlagPublic | DIFlagPrototyped, spFlags: DISPFlagDefinition | DISPFlagOptimized, unit: !7)
!1 = !DILocation(line: 11, column: 1, scope: !0, isImplicitCode: false)
!2 = !DILocation(line: 12, column: 7, scope: !0, isImplicitCode: false)
!3 = !DILocation(line: 31, column: 2, scope: !12, inlinedAt: !13, isImplicitCode: false)
!4 = !DILocation(line: 14, column: 0, scope: !0, isImplicitCode: false)
!5 = distinct !DISubprogram(name: "has_decl_sp", scope: !10, file: !10, line: 60, type: !14, scopeLine: 60, flags: DIFlagPrivate | DIFlagStaticMember, spFlags: DISPFlagDefinition, unit: !7)
!6 = !DILocation(line: 61, column: 1, scope: !5, isImplicitCode: false)
!7 = distinct !DICompileUnit(language: DW_LANG_C99, file: !10, producer: "gleam", isOptimized: true, runtimeVersion: 0, emissionKind: FullDebug, splitDebugInlining: false)
!8 = !{i32 2, !"Debug Info Version", i32 3}
!9 = !{i32 7, !"Dwarf Version", i32 4}
!10 = !DIFile(filename: "sub.gleam", directory: "/src")
!11 = !DISubroutineType(types: !15)
!12 = distinct !DISubprogram(name: "inlined", scope: !10, file: !10, line: 30, type: !11, scopeLine: 30, flags: DIFlagArtificial | DIFlagNoReturn, spFlags: DISPFlagLocalToUnit | DISPFlagDefinition, unit: !7)
!13 = !DILocation(line: 13, column: 5, scope: !0, isImplicitCode: false)
!14 = !DISubroutineType(types: !16)
!15 = !{!17, !17}
!16 = !{}
!17 = !DIBasicType(name: "Int", size: 64, encoding: DW_ATE_signed)
