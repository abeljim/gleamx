; ModuleID = 'inst_switch'
source_filename = "inst_switch"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define i32 @switches(i32 %0, i8 %1, i64 %2) {
entry:
  switch i32 %0, label %s2 [
    i32 1, label %case_a
    i32 2, label %case_b
    i32 -7, label %case_a
  ]

s2:
  switch i8 %1, label %default [
    i8 0, label %case_a
    i8 -1, label %case_b
  ], !prof !0

case_b:
  ret i32 2

case_a:
  ret i32 1

default:
  ret i32 0
}

!0 = !{!"branch_weights", i32 10, i32 90, i32 5}
