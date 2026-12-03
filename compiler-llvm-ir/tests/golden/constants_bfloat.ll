; ModuleID = 'constants_bfloat'
source_filename = "constants_bfloat"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@bf_one_and_half = global bfloat 0xR3FC0
@bf_neg_zero = global bfloat 0xR8000
@bf_inf = global bfloat 0xR7F80
@bf_nan = global bfloat 0xR7FC0
@bf_denorm = global bfloat 0xR0001
@fp_bfloat = global bfloat 0xRC000
@nan_bfloat = global bfloat 0xR7FC0

define void @store_bfloat(ptr %0) {
entry:
  store bfloat 0xR4000, ptr %0
  ret void
}
