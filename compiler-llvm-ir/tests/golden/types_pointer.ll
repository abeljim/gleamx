; ModuleID = 'types_pointer'
source_filename = "types_pointer"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare ptr @pointers(ptr %0, ptr addrspace(1) %1, ptr addrspace(4) %2, ptr addrspace(257) %3, ptr addrspace(16777215) %4)
