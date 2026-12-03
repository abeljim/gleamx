; ModuleID = 'inst_switch_unpredictable'
source_filename = "inst_switch_unpredictable"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define i32 @unpredictable_switch(i64 %0, i64 %1) {
entry:
  switch i64 %0, label %next [
  ], !unpredictable !{}

next:
  switch i64 %1, label %default [
    i64 1, label %one
    i64 2, label %default
  ], !unpredictable !{}

one:
  ret i32 1

default:
  ret i32 0
}
