; ModuleID = 'globals_delete'
source_filename = "globals_delete"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@kept = global i32 1


define i32 @kept_fn() {
entry:
  %loaded = load i32, ptr @kept
  ret i32 %loaded
}
