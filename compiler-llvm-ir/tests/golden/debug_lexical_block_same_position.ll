; ModuleID = 'debug_lexical_block_same_position'
source_filename = "debug_lexical_block_same_position"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define i32 @two_blocks(i32 %0) !dbg !0 {
entry:
  %a = add i32 %0, %0, !dbg !1
  %c = mul i32 %a, %a, !dbg !2
  ret i32 %c, !dbg !2
}

!llvm.dbg.cu = !{!3}
!llvm.module.flags = !{!4, !5}

!0 = distinct !DISubprogram(name: "two_blocks", scope: !6, file: !6, line: 1, type: !7, scopeLine: 1, flags: 0, spFlags: DISPFlagDefinition, unit: !3)
!1 = !DILocation(line: 2, column: 4, scope: !8, isImplicitCode: false)
!2 = !DILocation(line: 2, column: 4, scope: !9, isImplicitCode: false)
!3 = distinct !DICompileUnit(language: DW_LANG_C99, file: !6, producer: "gleam", isOptimized: false, runtimeVersion: 0, emissionKind: FullDebug, splitDebugInlining: false)
!4 = !{i32 2, !"Debug Info Version", i32 3}
!5 = !{i32 7, !"Dwarf Version", i32 4}
!6 = !DIFile(filename: "blocks.gleam", directory: "/src")
!7 = !DISubroutineType(types: !10)
!8 = distinct !DILexicalBlock(scope: !0, file: !6, line: 2, column: 3)
!9 = distinct !DILexicalBlock(scope: !0, file: !6, line: 2, column: 3)
!10 = !{}
