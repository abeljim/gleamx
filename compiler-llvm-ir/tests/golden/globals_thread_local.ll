; ModuleID = 'globals_thread_local'
source_filename = "globals_thread_local"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@tl_default = global i32 0
@tl_generaldynamic = thread_local global i32 0
@tl_localdynamic = thread_local(localdynamic) global i32 0
@tl_initialexec = external thread_local(initialexec) global i32
@tl_localexec = thread_local(localexec) global i32 0
