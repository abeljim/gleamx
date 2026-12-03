; ModuleID = 'inst_binary_int'
source_filename = "inst_binary_int"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define void @int_ops(i32 %0, i32 %1, <4 x i32> %2, <4 x i32> %3, ptr %4) {
entry:
  %r = add i32 %0, %1
  store i32 %r, ptr %4
  %r.1 = add nsw i32 %0, %1
  store i32 %r.1, ptr %4
  %r.2 = add nuw i32 %0, %1
  store i32 %r.2, ptr %4
  %r.3 = sub i32 %0, %1
  store i32 %r.3, ptr %4
  %r.4 = sub nsw i32 %0, %1
  store i32 %r.4, ptr %4
  %r.5 = sub nuw i32 %0, %1
  store i32 %r.5, ptr %4
  %r.6 = mul i32 %0, %1
  store i32 %r.6, ptr %4
  %r.7 = mul nsw i32 %0, %1
  store i32 %r.7, ptr %4
  %r.8 = mul nuw i32 %0, %1
  store i32 %r.8, ptr %4
  %r.9 = sdiv i32 %0, %1
  store i32 %r.9, ptr %4
  %r.10 = sdiv exact i32 %0, %1
  store i32 %r.10, ptr %4
  %r.11 = udiv i32 %0, %1
  store i32 %r.11, ptr %4
  %r.12 = udiv exact i32 %0, %1
  store i32 %r.12, ptr %4
  %r.13 = srem i32 %0, %1
  store i32 %r.13, ptr %4
  %r.14 = urem i32 %0, %1
  store i32 %r.14, ptr %4
  %r.15 = shl i32 %0, %1
  store i32 %r.15, ptr %4
  %r.16 = shl nsw i32 %0, %1
  store i32 %r.16, ptr %4
  %r.17 = shl nuw i32 %0, %1
  store i32 %r.17, ptr %4
  %r.18 = lshr i32 %0, %1
  store i32 %r.18, ptr %4
  %r.19 = lshr exact i32 %0, %1
  store i32 %r.19, ptr %4
  %r.20 = ashr i32 %0, %1
  store i32 %r.20, ptr %4
  %r.21 = ashr exact i32 %0, %1
  store i32 %r.21, ptr %4
  %r.22 = and i32 %0, %1
  store i32 %r.22, ptr %4
  %r.23 = or i32 %0, %1
  store i32 %r.23, ptr %4
  %r.24 = xor i32 %0, %1
  store i32 %r.24, ptr %4
  %vr = add nsw <4 x i32> %2, %3
  %vs = xor <4 x i32> %vr, %3
  store <4 x i32> %vs, ptr %4
  ret void
}
