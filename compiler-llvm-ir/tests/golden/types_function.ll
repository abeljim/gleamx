; ModuleID = 'types_function'
source_filename = "types_function"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare void @no_params()

declare void @only_varargs(...)

declare i64 @params_and_varargs(i8 %0, ptr %1, <2 x float> %2, ...)

define i32 @indirect(ptr %0, i32 %1) {
entry:
  %r = call i32 %0(i32 %1)
  ret i32 %r
}
