; ModuleID = 'globals_addr_space'
source_filename = "globals_addr_space"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@in_as1 = addrspace(1) global i32 1
@in_as3 = external addrspace(3) global i32
@in_gs = addrspace(256) global i64 0
@ptr_to_as1 = global ptr addrspace(1) @in_as1

declare void @f_as2() addrspace(2)
