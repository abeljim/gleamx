; ModuleID = 'module_flags'
source_filename = "module_flags"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

!llvm.module.flags = !{!0, !1, !2, !3, !4, !5}

!0 = !{i32 1, !"error flag", i32 1}
!1 = !{i32 2, !"Debug Info Version", i32 3}
!2 = !{i32 5, !"append list", !6}
!3 = !{i32 7, !"Dwarf Version", i32 5}
!4 = !{i32 8, !"min flag", i32 4}
!5 = !{i32 4, !"PIC Level", i32 2}
!6 = !{!"a"}
