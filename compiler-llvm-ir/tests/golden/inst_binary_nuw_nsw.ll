; ModuleID = 'inst_binary_nuw_nsw'
source_filename = "inst_binary_nuw_nsw"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define void @nuw_nsw_ops(i32 %0, i32 %1, <4 x i32> %2, ptr %3) {
entry:
  %r = add nuw nsw i32 %0, %1
  store i32 %r, ptr %3
  %r.1 = sub nuw nsw i32 %0, %1
  store i32 %r.1, ptr %3
  %r.2 = mul nuw nsw i32 %0, %1
  store i32 %r.2, ptr %3
  %r.3 = shl nuw nsw i32 %0, %1
  store i32 %r.3, ptr %3
  %vr = add nuw nsw <4 x i32> %2, %2
  store <4 x i32> %vr, ptr %3
  ret void
}
