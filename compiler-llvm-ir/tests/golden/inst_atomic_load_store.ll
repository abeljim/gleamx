; ModuleID = 'inst_atomic_load_store'
source_filename = "inst_atomic_load_store"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define void @atomics(ptr %0) {
entry:
  %l = load atomic i32, ptr %0 unordered, align 4
  %ls = load atomic i32, ptr %0 syncscope("singlethread") unordered, align 4
  %l.1 = load atomic i32, ptr %0 monotonic, align 4
  %ls.1 = load atomic i32, ptr %0 syncscope("singlethread") monotonic, align 4
  %l.2 = load atomic i32, ptr %0 acquire, align 4
  %ls.2 = load atomic i32, ptr %0 syncscope("singlethread") acquire, align 4
  %l.3 = load atomic i32, ptr %0 seq_cst, align 4
  %ls.3 = load atomic i32, ptr %0 syncscope("singlethread") seq_cst, align 4
  %lv = load atomic volatile i64, ptr %0 seq_cst, align 8
  %not_atomic = load i32, ptr %0, align 4
  store atomic i32 1, ptr %0 unordered, align 4
  store atomic i32 2, ptr %0 syncscope("singlethread") unordered, align 4
  store atomic i32 1, ptr %0 monotonic, align 4
  store atomic i32 2, ptr %0 syncscope("singlethread") monotonic, align 4
  store atomic i32 1, ptr %0 release, align 4
  store atomic i32 2, ptr %0 syncscope("singlethread") release, align 4
  store atomic i32 1, ptr %0 seq_cst, align 4
  store atomic i32 2, ptr %0 syncscope("singlethread") seq_cst, align 4
  store atomic volatile i64 3, ptr %0 release, align 8
  store i32 4, ptr %0, align 4
  ret void
}
