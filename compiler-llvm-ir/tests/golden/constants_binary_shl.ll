; ModuleID = 'constants_binary_shl'
source_filename = "constants_binary_shl"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@x = global i8 0

define i64 @b_shl() {
entry:
  %shifted = shl i64 ptrtoint (ptr @x to i64), 3
  ret i64 %shifted
}
