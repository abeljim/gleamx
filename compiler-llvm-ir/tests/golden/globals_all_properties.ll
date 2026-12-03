; ModuleID = 'globals_all_properties'
source_filename = "globals_all_properties"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@everything = weak_odr dso_local protected thread_local(initialexec) local_unnamed_addr addrspace(1) externally_initialized constant i64 9, section ".tdata.everything", align 32
