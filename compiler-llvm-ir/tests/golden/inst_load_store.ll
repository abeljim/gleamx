; ModuleID = 'inst_load_store'
source_filename = "inst_load_store"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define void @memory(ptr %0, ptr %1) {
entry:
  %a = load i32, ptr %0
  %v = load volatile i64, ptr %0, align 8
  %s = load { i8, double }, ptr %0, align 16
  store i32 %a, ptr %1
  store volatile i64 %v, ptr %1, align 8
  store { i8, double } %s, ptr %1, align 1
  ret void
}
