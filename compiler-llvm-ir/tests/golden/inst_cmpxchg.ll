; ModuleID = 'inst_cmpxchg'
source_filename = "inst_cmpxchg"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define i1 @cas(ptr %0, i32 %1, i32 %2) {
entry:
  %cx = cmpxchg ptr %0, i32 %1, i32 %2 monotonic monotonic, align 4
  %cx.1 = cmpxchg ptr %0, i32 %1, i32 %2 monotonic acquire, align 4
  %cx.2 = cmpxchg ptr %0, i32 %1, i32 %2 monotonic seq_cst, align 4
  %cx.3 = cmpxchg ptr %0, i32 %1, i32 %2 acquire monotonic, align 4
  %cx.4 = cmpxchg ptr %0, i32 %1, i32 %2 acquire acquire, align 4
  %cx.5 = cmpxchg ptr %0, i32 %1, i32 %2 acquire seq_cst, align 4
  %cx.6 = cmpxchg ptr %0, i32 %1, i32 %2 release monotonic, align 4
  %cx.7 = cmpxchg ptr %0, i32 %1, i32 %2 release acquire, align 4
  %cx.8 = cmpxchg ptr %0, i32 %1, i32 %2 release seq_cst, align 4
  %cx.9 = cmpxchg ptr %0, i32 %1, i32 %2 acq_rel monotonic, align 4
  %cx.10 = cmpxchg ptr %0, i32 %1, i32 %2 acq_rel acquire, align 4
  %cx.11 = cmpxchg ptr %0, i32 %1, i32 %2 acq_rel seq_cst, align 4
  %cx.12 = cmpxchg ptr %0, i32 %1, i32 %2 seq_cst monotonic, align 4
  %cx.13 = cmpxchg ptr %0, i32 %1, i32 %2 seq_cst acquire, align 4
  %cx.14 = cmpxchg ptr %0, i32 %1, i32 %2 seq_cst seq_cst, align 4
  %weak = cmpxchg weak ptr %0, i32 %1, i32 %2 seq_cst monotonic, align 4
  %vol = cmpxchg volatile ptr %0, i32 %1, i32 %2 syncscope("singlethread") acquire acquire, align 8
  %ptr_cas = cmpxchg weak volatile ptr %0, ptr null, ptr %0 syncscope("singlethread") acq_rel monotonic, align 8
  %old = extractvalue { ptr, i1 } %ptr_cas, 0
  %ok = extractvalue { ptr, i1 } %ptr_cas, 1
  ret i1 %ok
}
