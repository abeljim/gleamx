; ModuleID = 'globals_alias'
source_filename = "globals_alias"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@target_var = global [4 x i32] zeroinitializer
@tls_var = thread_local global i32 0
@target_as1 = addrspace(1) global i32 0

@alias_var = alias ptr, ptr @target_var
@alias_elem = internal alias ptr, ptr getelementptr inbounds ([4 x i32], ptr @target_var, i64 0, i64 2)
@alias_fn = hidden unnamed_addr alias ptr, ptr @target_fn
@alias_tls = weak thread_local(localexec) alias ptr, ptr @tls_var
@alias_as1 = alias ptr addrspace(1), ptr addrspace(1) @target_as1

define void @target_fn() {
entry:
  ret void
}
