; ModuleID = 'globals_unnamed_out_of_order'
source_filename = "globals_unnamed_out_of_order"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@0 = private global ptr @2
@named = global ptr @0
@1 = internal global ptr @named

@2 = private alias ptr, ptr @3

define internal ptr @3() {
entry:
  %loaded = load ptr, ptr @1
  ret ptr %loaded
}
