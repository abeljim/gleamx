; ModuleID = 'bc_metadata'
source_filename = "bc_metadata"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux5.10.0-gnu2.31.0"

!my.named = !{!0, !1, !2}
!empty.named = !{}
!llvm.module.flags = !{!3}

!0 = !{!"hello"}
!1 = !{!"hello", !0}
!2 = !{}
!3 = !{i32 2, !"Debug Info Version", i32 3}
