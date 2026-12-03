; ModuleID = 'globals_preemption'
source_filename = "globals_preemption"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@preemptable = global i32 0
@dso_local_var = dso_local global i32 0
@implicit_local = global i32 0
@hidden_local = hidden global i32 0
@weak_local = extern_weak dso_local global i32

declare dso_local void @f_dso_local()
