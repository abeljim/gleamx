; ModuleID = 'inst_atomicrmw'
source_filename = "inst_atomicrmw"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define void @rmw(ptr %0, i32 %1, float %2) {
entry:
  %i = atomicrmw xchg ptr %0, i32 %1 seq_cst, align 4
  %i.1 = atomicrmw add ptr %0, i32 %1 seq_cst, align 4
  %i.2 = atomicrmw sub ptr %0, i32 %1 seq_cst, align 4
  %i.3 = atomicrmw and ptr %0, i32 %1 seq_cst, align 4
  %i.4 = atomicrmw nand ptr %0, i32 %1 seq_cst, align 4
  %i.5 = atomicrmw or ptr %0, i32 %1 seq_cst, align 4
  %i.6 = atomicrmw xor ptr %0, i32 %1 seq_cst, align 4
  %i.7 = atomicrmw max ptr %0, i32 %1 seq_cst, align 4
  %i.8 = atomicrmw min ptr %0, i32 %1 seq_cst, align 4
  %i.9 = atomicrmw umax ptr %0, i32 %1 seq_cst, align 4
  %i.10 = atomicrmw umin ptr %0, i32 %1 seq_cst, align 4
  %f = atomicrmw xchg ptr %0, float %2 monotonic, align 4
  %f.1 = atomicrmw fadd ptr %0, float %2 monotonic, align 4
  %f.2 = atomicrmw fsub ptr %0, float %2 monotonic, align 4
  %f.3 = atomicrmw fmax ptr %0, float %2 monotonic, align 4
  %f.4 = atomicrmw fmin ptr %0, float %2 monotonic, align 4
  %o = atomicrmw add ptr %0, i32 %1 syncscope("singlethread") monotonic, align 4
  %o.1 = atomicrmw add ptr %0, i32 %1 syncscope("singlethread") acquire, align 4
  %o.2 = atomicrmw add ptr %0, i32 %1 syncscope("singlethread") release, align 4
  %o.3 = atomicrmw add ptr %0, i32 %1 syncscope("singlethread") acq_rel, align 4
  %o.4 = atomicrmw add ptr %0, i32 %1 syncscope("singlethread") seq_cst, align 4
  %vol = atomicrmw volatile xchg ptr %0, ptr null acq_rel, align 8
  ret void
}
