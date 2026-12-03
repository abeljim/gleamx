; ModuleID = 'inst_open_phi'
source_filename = "inst_open_phi"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define i32 @count_down(i32 %0) {
entry:
  br label %loop

loop:
  %counter = phi i32 [ %0, %entry ], [ %next, %loop ]
  %acc = phi i32 [ 0, %entry ], [ %acc_next, %loop ]
  %next = sub i32 %counter, 1
  %acc_next = add i32 %acc, %counter
  %done = icmp eq i32 %next, 0
  br i1 %done, label %exit, label %loop

exit:
  ret i32 %acc_next
}
