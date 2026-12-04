; ModuleID = 'globals_partition'
source_filename = "globals_partition"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@partitioned = global i32 1, partition "part1"
@partitioned_tls = hidden thread_local(initialexec) global i64 2, section ".tdata.p", partition "part \22two\22", align 16

@partitioned_alias = alias ptr, ptr @partitioned, partition "partitioned"

declare void @partitioned_decl() partition "part1"

define i32 @partitioned_def() section ".text.p" partition "part1" align 16 {
entry:
  %loaded = load i32, ptr @partitioned
  ret i32 %loaded
}
