; ModuleID = 'inst_binary_float'
source_filename = "inst_binary_float"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define void @float_ops(double %0, double %1, <2 x double> %2, ptr %3) {
entry:
  %r = fadd double %0, %1
  store double %r, ptr %3
  %r.1 = fadd fast double %0, %1
  store double %r.1, ptr %3
  %r.2 = fsub double %0, %1
  store double %r.2, ptr %3
  %r.3 = fsub fast double %0, %1
  store double %r.3, ptr %3
  %r.4 = fmul double %0, %1
  store double %r.4, ptr %3
  %r.5 = fmul fast double %0, %1
  store double %r.5, ptr %3
  %r.6 = fdiv double %0, %1
  store double %r.6, ptr %3
  %r.7 = fdiv fast double %0, %1
  store double %r.7, ptr %3
  %r.8 = frem double %0, %1
  store double %r.8, ptr %3
  %r.9 = frem fast double %0, %1
  store double %r.9, ptr %3
  %vr = fmul fast <2 x double> %2, %2
  store <2 x double> %vr, ptr %3
  ret void
}
