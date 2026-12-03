; ModuleID = 'inst_phi'
source_filename = "inst_phi"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define double @phis(i1 %0, i32 %1, double %2) {
entry:
  br i1 %0, label %then, label %join

then:
  %doubled = fadd double %2, %2
  %plus_one = add i32 %1, 1
  br label %join

join:
  %int_phi = phi i32 [ 0, %entry ], [ %plus_one, %then ]
  %float_phi = phi double [ %2, %entry ], [ %doubled, %then ]
  %as_float = sitofp i32 %int_phi to double
  %sum = fadd fast double %float_phi, %as_float
  ret double %sum
}
