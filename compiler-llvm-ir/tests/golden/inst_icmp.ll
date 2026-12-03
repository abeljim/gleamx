; ModuleID = 'inst_icmp'
source_filename = "inst_icmp"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define void @icmps(i32 %0, i32 %1, ptr %2, <4 x i16> %3, ptr %4) {
entry:
  %c = icmp eq i32 %0, %1
  store i1 %c, ptr %4
  %c.1 = icmp ne i32 %0, %1
  store i1 %c.1, ptr %4
  %c.2 = icmp ugt i32 %0, %1
  store i1 %c.2, ptr %4
  %c.3 = icmp uge i32 %0, %1
  store i1 %c.3, ptr %4
  %c.4 = icmp ult i32 %0, %1
  store i1 %c.4, ptr %4
  %c.5 = icmp ule i32 %0, %1
  store i1 %c.5, ptr %4
  %c.6 = icmp sgt i32 %0, %1
  store i1 %c.6, ptr %4
  %c.7 = icmp sge i32 %0, %1
  store i1 %c.7, ptr %4
  %c.8 = icmp slt i32 %0, %1
  store i1 %c.8, ptr %4
  %c.9 = icmp sle i32 %0, %1
  store i1 %c.9, ptr %4
  %is_null = icmp eq ptr %2, null
  store i1 %is_null, ptr %4
  %neg_lanes = icmp slt <4 x i16> %3, zeroinitializer
  store <4 x i1> %neg_lanes, ptr %4
  ret void
}
