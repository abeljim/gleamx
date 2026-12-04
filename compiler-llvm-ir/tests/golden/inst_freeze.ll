; ModuleID = 'inst_freeze'
source_filename = "inst_freeze"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define i32 @freezes(i32 %0, double %1, ptr %2, <4 x i32> %3, { i32, double } %4) {
entry:
  %i = freeze i32 %0
  %d = freeze double %1
  store double %d, ptr %2
  %p = freeze ptr %2
  store ptr %p, ptr %2
  %v = freeze <4 x i32> %3
  store <4 x i32> %v, ptr %2
  %s = freeze { i32, double } %4
  store { i32, double } %s, ptr %2
  %u = freeze i32 undef
  %sum = add i32 %i, %u
  ret i32 %sum

uses:
  %fy = freeze i32 %y
  store i32 %fy, ptr %2
  br label %later

later:
  %y = add i32 %0, 1
  br label %uses
}
