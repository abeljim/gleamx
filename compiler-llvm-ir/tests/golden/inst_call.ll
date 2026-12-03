; ModuleID = 'inst_call'
source_filename = "inst_call"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@fmt = private constant [4 x i8] c"%d\0A\00"

declare i32 @callee(i32 %0)

declare double @fcallee(double %0)

declare fastcc i32 @fast_callee(i32 %0)

declare i32 @printf(ptr %0, ...)

declare void @side_effect()

define i32 @calls(i32 %0) {
entry:
  %normal = call i32 @callee(i32 %0)
  %tail = tail call i32 @callee(i32 %normal)
  %notail = notail call i32 @callee(i32 %tail)
  %d = sitofp i32 %notail to double
  %fast = call fast double @fcallee(double %d)
  %tail_fast = tail call fast double @fcallee(double %fast)
  %notail_fast = notail call fast double @fcallee(double %tail_fast)
  %back = fptosi double %notail_fast to i32
  %fastcc = call fastcc i32 @fast_callee(i32 %back)
  %printed = call i32 (ptr, ...) @printf(ptr @fmt, i32 %fastcc, double %notail_fast)
  call void @side_effect()
  %musttail = musttail call i32 @callee(i32 %fastcc)
  ret i32 %musttail
}

define double @musttail_fast_caller(double %0) {
entry:
  %m = musttail call fast double @fcallee(double %0)
  ret double %m
}
