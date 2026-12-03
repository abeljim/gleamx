; ModuleID = 'inst_phi_self_reference'
source_filename = "inst_phi_self_reference"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define i32 @self_phi(i32 %0, i1 %1) {
entry:
  br label %loop

loop:
  %same = phi i32 [ %0, %entry ], [ %same, %loop ]
  br i1 %1, label %loop, label %exit

exit:
  ret i32 %same
}
