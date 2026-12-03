; ModuleID = 'inst_ret_unreachable'
source_filename = "inst_ret_unreachable"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define i64 @ret_value(i64 %0) {
entry:
  ret i64 %0
}

define void @ret_void() {
entry:
  ret void
}

define void @never_returns() {
entry:
  unreachable
}

define { i32, float } @ret_struct() {
entry:
  ret { i32, float } { i32 1, float 0x4000000000000000 }
}
