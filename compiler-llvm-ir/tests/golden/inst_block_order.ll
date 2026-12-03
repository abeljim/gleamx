; ModuleID = 'inst_block_order'
source_filename = "inst_block_order"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define i32 @reordered(i1 %0, i32 %1) {
entry:
  br i1 %0, label %left, label %right

right:
  %r = sub i32 %1, 1
  br label %exit

left:
  %l = add i32 %1, 1
  br label %exit

exit:
  %merged = phi i32 [ %l, %left ], [ %r, %right ]
  ret i32 %merged

orphan:
  unreachable
}
