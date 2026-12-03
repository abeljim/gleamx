; ModuleID = 'combined_program'
source_filename = "combined_program"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

module asm ".globl program_marker"
module asm "program_marker:"

%List = type { ptr, i64 }

$shared_table = comdat any

@greeting = private unnamed_addr constant [13 x i8] c"total: %lld\0A\00", align 1
@empty_list = global %List zeroinitializer
@shared_table = linkonce_odr global [3 x i64] [i64 1, i64 2, i64 3], comdat, !dbg !0

; Function Attrs: nounwind
declare i32 @printf(ptr nocapture readonly %0, ...) #0

; Function Attrs: nounwind willreturn memory(none)
define internal fastcc i64 @step(i64 %0, i64 %1) #1 !dbg !1 {
entry:
  %rem = urem i64 %1, 3, !dbg !2
  switch i64 %rem, label %other [
    i64 0, label %zero
    i64 1, label %one
  ], !dbg !2

one:
  %multiplied = mul i64 %0, 2, !dbg !3
  br label %done, !dbg !3

zero:
  %added = add nsw i64 %0, %1, !dbg !4
  br label %done, !dbg !4

other:
  %table_elem = getelementptr inbounds [3 x i64], ptr @shared_table, i64 0, i64 %rem, !dbg !5
  %loaded = load i64, ptr %table_elem, align 8, !dbg !5
  %subtracted = sub i64 %0, %loaded, !dbg !5
  br label %done, !dbg !5

done:
  %result = phi i64 [ %added, %zero ], [ %multiplied, %one ], [ %subtracted, %other ], !dbg !6
  ret i64 %result, !dbg !6
}

define i32 @main(i64 %0) !dbg !7 {
entry:
  %total_slot = alloca i64, align 8, !dbg !8
  call void @llvm.lifetime.start.p0(ptr %total_slot), !dbg !8
  br label %loop, !dbg !8

loop:
  %i = phi i64 [ 0, %entry ], [ %next_i, %loop ], !dbg !9
  %acc = phi i64 [ 0, %entry ], [ %next_acc, %loop ], !dbg !9
  %next_acc = call fastcc i64 @step(i64 %acc, i64 %i) #1, !dbg !9
  %next_i = add nuw i64 %i, 1, !dbg !9
  %more = icmp ult i64 %next_i, %0, !dbg !9
  br i1 %more, label %loop, label %exit, !dbg !9

exit:
  store i64 %next_acc, ptr %total_slot, align 8, !dbg !10
  %total = load i64, ptr %total_slot, align 8, !dbg !10
  %printed = call i32 (ptr, ...) @printf(ptr nocapture readonly @greeting, i64 %total) #0, !dbg !10
  call void @llvm.lifetime.end.p0(ptr %total_slot), !dbg !10
  %code = trunc i64 %total to i32, !dbg !10
  ret i32 %code, !dbg !10
}

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(argmem: readwrite)
declare void @llvm.lifetime.start.p0(ptr nocapture %0) #2

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(argmem: readwrite)
declare void @llvm.lifetime.end.p0(ptr nocapture %0) #2

attributes #0 = { nounwind }
attributes #1 = { nounwind willreturn memory(none) }
attributes #2 = { nounwind willreturn nofree nosync nocallback memory(argmem: readwrite) }

!llvm.dbg.cu = !{!11}
!llvm.module.flags = !{!12, !13}

!0 = !DIGlobalVariableExpression(var: !14, expr: !DIExpression())
!1 = distinct !DISubprogram(name: "step", linkageName: "app$step", scope: !15, file: !15, line: 10, type: !16, scopeLine: 10, flags: DIFlagPrototyped, spFlags: DISPFlagLocalToUnit | DISPFlagDefinition | DISPFlagOptimized, unit: !11)
!2 = !DILocation(line: 11, column: 3, scope: !1, isImplicitCode: false)
!3 = !DILocation(line: 13, column: 5, scope: !1, isImplicitCode: false)
!4 = !DILocation(line: 12, column: 5, scope: !1, isImplicitCode: false)
!5 = !DILocation(line: 14, column: 5, scope: !1, isImplicitCode: false)
!6 = !DILocation(line: 15, column: 3, scope: !1, isImplicitCode: false)
!7 = distinct !DISubprogram(name: "main", scope: !15, file: !15, line: 20, type: !16, scopeLine: 20, flags: 0, spFlags: DISPFlagDefinition, unit: !11)
!8 = !DILocation(line: 21, column: 3, scope: !7, isImplicitCode: false)
!9 = !DILocation(line: 22, column: 5, scope: !7, isImplicitCode: false)
!10 = !DILocation(line: 23, column: 3, scope: !7, isImplicitCode: false)
!11 = distinct !DICompileUnit(language: DW_LANG_C99, file: !15, producer: "gleam", isOptimized: true, runtimeVersion: 0, emissionKind: FullDebug, globals: !17, splitDebugInlining: false)
!12 = !{i32 2, !"Debug Info Version", i32 3}
!13 = !{i32 7, !"Dwarf Version", i32 5}
!14 = distinct !DIGlobalVariable(name: "shared_table", scope: !11, file: !15, line: 4, type: !18, isLocal: false, isDefinition: true)
!15 = !DIFile(filename: "program.gleam", directory: "/src/app")
!16 = !DISubroutineType(types: !19)
!17 = !{!0}
!18 = !DICompositeType(tag: DW_TAG_array_type, baseType: !20, size: 192, align: 64, elements: !21)
!19 = !{!20, !20, !20}
!20 = !DIBasicType(name: "Int", size: 64, encoding: DW_ATE_signed)
!21 = !{!22}
!22 = !DISubrange(count: 3, lowerBound: 0)
