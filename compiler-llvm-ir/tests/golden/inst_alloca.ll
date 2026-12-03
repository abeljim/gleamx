; ModuleID = 'inst_alloca'
source_filename = "inst_alloca"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare void @takes_inalloca(ptr inalloca(i64) %0)

define void @allocas(i32 %0) {
entry:
  %plain = alloca i32
  %aligned = alloca i64, align 32
  %counted = alloca i8,i32 16, align 1
  %dynamic = alloca double,i32 %0
  %args = alloca inalloca i64, align 8
  store i32 0, ptr %plain
  store i64 0, ptr %aligned
  store i8 0, ptr %counted
  store double 0x0000000000000000, ptr %dynamic
  call void @takes_inalloca(ptr inalloca(i64) %args)
  ret void
}
