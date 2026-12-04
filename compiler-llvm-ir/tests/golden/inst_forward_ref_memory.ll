; ModuleID = 'inst_forward_ref_memory'
source_filename = "inst_forward_ref_memory"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define void @memory(ptr %0, i32 %1) {
entry:
  ret void

uses:
  %load = load i32, ptr %p
  %load_atomic = load atomic volatile i32, ptr %p syncscope("singlethread") acquire, align 4
  store i32 %v, ptr %0
  store i32 %1, ptr %p
  store atomic i32 %v, ptr %p release, align 4
  %rmw = atomicrmw add ptr %p, i32 %v seq_cst, align 4
  %rmw_val = atomicrmw xchg ptr %0, i32 %v monotonic, align 4
  %cmpxchg = cmpxchg ptr %p, i32 %v, i32 %v seq_cst seq_cst, align 4
  %cmpxchg_new = cmpxchg weak ptr %0, i32 %1, i32 %v acquire monotonic, align 4
  %alloca = alloca i64,i32 %v
  unreachable

defs:
  %p = getelementptr i8, ptr %0, i64 4
  %v = add i32 %1, 1
  unreachable
}
