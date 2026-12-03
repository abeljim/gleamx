; ModuleID = 'inst_unary'
source_filename = "inst_unary"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define void @unary_ops(float %0, i64 %1, ptr %2) {
entry:
  %fneg = fneg float %0
  store float %fneg, ptr %2
  %fneg_fast = fneg fast float %0
  store float %fneg_fast, ptr %2
  %not = xor i64 %1, -1
  store i64 %not, ptr %2
  %neg = sub i64 0, %1
  store i64 %neg, ptr %2
  ret void
}
