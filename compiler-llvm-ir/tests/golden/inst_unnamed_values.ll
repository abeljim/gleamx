; ModuleID = 'inst_unnamed_values'
source_filename = "inst_unnamed_values"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define i32 @numbered(i32 %0, i32 %1) {
entry:
  %2 = add i32 %0, %1
  %named = mul i32 %2, %2
  br label %next

next:
  %3 = sub i32 %named, %0
  ret i32 %3
}
