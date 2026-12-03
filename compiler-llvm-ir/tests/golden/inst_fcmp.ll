; ModuleID = 'inst_fcmp'
source_filename = "inst_fcmp"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define void @fcmps(double %0, double %1, <2 x float> %2, ptr %3) {
entry:
  %c = fcmp oeq double %0, %1
  store i1 %c, ptr %3
  %c.1 = fcmp ogt double %0, %1
  store i1 %c.1, ptr %3
  %c.2 = fcmp oge double %0, %1
  store i1 %c.2, ptr %3
  %c.3 = fcmp olt double %0, %1
  store i1 %c.3, ptr %3
  %c.4 = fcmp ole double %0, %1
  store i1 %c.4, ptr %3
  %c.5 = fcmp one double %0, %1
  store i1 %c.5, ptr %3
  %c.6 = fcmp ord double %0, %1
  store i1 %c.6, ptr %3
  %c.7 = fcmp uno double %0, %1
  store i1 %c.7, ptr %3
  %c.8 = fcmp ueq double %0, %1
  store i1 %c.8, ptr %3
  %c.9 = fcmp ugt double %0, %1
  store i1 %c.9, ptr %3
  %c.10 = fcmp uge double %0, %1
  store i1 %c.10, ptr %3
  %c.11 = fcmp ult double %0, %1
  store i1 %c.11, ptr %3
  %c.12 = fcmp ule double %0, %1
  store i1 %c.12, ptr %3
  %c.13 = fcmp une double %0, %1
  store i1 %c.13, ptr %3
  %cf = fcmp fast oeq double %0, %1
  store i1 %cf, ptr %3
  %cf.1 = fcmp fast ogt double %0, %1
  store i1 %cf.1, ptr %3
  %cf.2 = fcmp fast oge double %0, %1
  store i1 %cf.2, ptr %3
  %cf.3 = fcmp fast olt double %0, %1
  store i1 %cf.3, ptr %3
  %cf.4 = fcmp fast ole double %0, %1
  store i1 %cf.4, ptr %3
  %cf.5 = fcmp fast one double %0, %1
  store i1 %cf.5, ptr %3
  %cf.6 = fcmp fast ord double %0, %1
  store i1 %cf.6, ptr %3
  %cf.7 = fcmp fast uno double %0, %1
  store i1 %cf.7, ptr %3
  %cf.8 = fcmp fast ueq double %0, %1
  store i1 %cf.8, ptr %3
  %cf.9 = fcmp fast ugt double %0, %1
  store i1 %cf.9, ptr %3
  %cf.10 = fcmp fast uge double %0, %1
  store i1 %cf.10, ptr %3
  %cf.11 = fcmp fast ult double %0, %1
  store i1 %cf.11, ptr %3
  %cf.12 = fcmp fast ule double %0, %1
  store i1 %cf.12, ptr %3
  %cf.13 = fcmp fast une double %0, %1
  store i1 %cf.13, ptr %3
  %vc = fcmp olt <2 x float> %2, %2
  store <2 x i1> %vc, ptr %3
  ret void
}
