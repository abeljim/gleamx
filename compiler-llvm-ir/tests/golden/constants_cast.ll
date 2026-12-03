; ModuleID = 'constants_cast'
source_filename = "constants_cast"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@target = global i64 0
@c_ptrtoint = global i64 ptrtoint (ptr @target to i64)
@c_trunc_ptrtoint = global i32 trunc (i64 ptrtoint (ptr @target to i64) to i32)
@c_inttoptr = global ptr inttoptr (i64 4096 to ptr)
@c_addrspacecast = global ptr addrspace(1) addrspacecast (ptr @target to ptr addrspace(1))
@c_bitcast = global i64 bitcast (<2 x i32> <i32 1, i32 2> to i64)
@conv_ptrtoint = global i64 ptrtoint (ptr @target to i64)
@conv_inttoptr = global ptr inttoptr (i64 8192 to ptr)
@conv_trunc = global i16 trunc (i64 ptrtoint (ptr @target to i64) to i16)
@conv_addrspacecast = global ptr addrspace(1) addrspacecast (ptr @target to ptr addrspace(1))
@conv_same = global i32 5
