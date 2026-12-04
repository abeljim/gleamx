; ModuleID = 'inst_fcmp_false_true'
source_filename = "inst_fcmp_false_true"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define void @fcmp_constant(double %0, double %1, <2 x float> %2, ptr %3) {
entry:
  %c = fcmp false double %0, %1
  store i1 %c, ptr %3
  %cf = fcmp fast false double %0, %1
  store i1 %cf, ptr %3
  %vc = fcmp false <2 x float> %2, %2
  store <2 x i1> %vc, ptr %3
  %c.1 = fcmp true double %0, %1
  store i1 %c.1, ptr %3
  %cf.1 = fcmp fast true double %0, %1
  store i1 %cf.1, ptr %3
  %vc.1 = fcmp true <2 x float> %2, %2
  store <2 x i1> %vc.1, ptr %3
  ret void
}
