; ModuleID = 'inst_unnamed_blocks'
source_filename = "inst_unnamed_blocks"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define i32 @unnamed_blocks(i1 %0, i32 %1) {
entry:
  br i1 %0, label %2, label %else

else:
  %negated = sub i32 0, %1
  br label %4

2:
  %3 = add i32 %1, %1
  br label %4

4:
  %5 = phi i32 [ %3, %2 ], [ %negated, %else ]
  ret i32 %5
}
