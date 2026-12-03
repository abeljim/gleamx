; ModuleID = 'inst_br_weights'
source_filename = "inst_br_weights"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define i32 @weighted(i1 %0, i1 %1) {
entry:
  br i1 %0, label %b1, label %exit, , !prof !0

b1:
  br i1 %1, label %other, label %exit, , !prof !1

exit:
  ret i32 0

other:
  ret i32 1
}

!0 = !{!"branch_weights", i32 2000, i32 1}
!1 = !{!"branch_weights", i32 1, i32 2000}
