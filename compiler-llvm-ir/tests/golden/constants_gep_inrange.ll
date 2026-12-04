; ModuleID = 'constants_gep_inrange'
source_filename = "constants_gep_inrange"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@vtable = constant { [4 x ptr], [4 x ptr] } zeroinitializer
@vtable_slot = global ptr getelementptr inbounds inrange(-16, 16) ({ [4 x ptr], [4 x ptr] }, ptr @vtable, i64 0, i32 1, i64 2)
@plain_inrange = global ptr getelementptr inrange(0, 8) (i8, ptr @vtable, i64 8)
@narrow = addrspace(270) global [4 x ptr] zeroinitializer
@narrow_inrange = global ptr addrspace(270) getelementptr inbounds inrange(-4, 4) (i32, ptr addrspace(270) @narrow, i32 1)
