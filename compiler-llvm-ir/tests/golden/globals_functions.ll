; ModuleID = 'globals_functions'
source_filename = "globals_functions"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare void @decl_void()

declare i32 @decl_vararg(ptr %0, i64 %1, ...)

declare fastcc double @decl_fastcc(double %0)

define internal i64 @def_identity(i64 %0) {
entry:
  ret i64 %0
}
