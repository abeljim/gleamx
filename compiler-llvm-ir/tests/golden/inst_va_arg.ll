; ModuleID = 'inst_va_arg'
source_filename = "inst_va_arg"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define i32 @sum_varargs(i32 %0, ...) {
entry:
  %list = alloca [1 x { i32, i32, ptr, ptr }], align 16
  call void @llvm.va_start.p0(ptr %list)
  %first = va_arg ptr %list, i32
  %second = va_arg ptr %list, double
  %as_int = fptosi double %second to i32
  %sum = add i32 %first, %as_int
  call void @llvm.va_end.p0(ptr %list)
  ret i32 %sum
}

; Function Attrs: nounwind willreturn nofree nosync nocallback
declare void @llvm.va_start.p0(ptr %0) #0

; Function Attrs: nounwind willreturn nofree nosync nocallback
declare void @llvm.va_end.p0(ptr %0) #0

attributes #0 = { nounwind willreturn nofree nosync nocallback }
