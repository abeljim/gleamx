; ModuleID = 'inst_br'
source_filename = "inst_br"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define i32 @branches(i1 %0, i1 %1) {
entry:
  br i1 %0, label %b1, label %b2

b1:
  br i1 %1, label %b2, label %exit, !unpredictable !{}

exit:
  ret i32 0

b2:
  br label %b1
}
