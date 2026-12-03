; ModuleID = 'inst_phi_fast'
source_filename = "inst_phi_fast"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define double @fast_phi(i1 %0, double %1) {
entry:
  br i1 %0, label %then, label %join

then:
  %doubled = fadd fast double %1, %1
  br label %join

join:
  %merged = phi fast double [ %1, %entry ], [ %doubled, %then ]
  ret double %merged
}
