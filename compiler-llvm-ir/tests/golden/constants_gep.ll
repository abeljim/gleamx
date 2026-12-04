; ModuleID = 'constants_gep'
source_filename = "constants_gep"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@base = global { i32, [4 x i64] } zeroinitializer
@g_plain = global ptr getelementptr (i8, ptr @base, i64 4)
@g_inbounds = global ptr getelementptr inbounds ({ i32, [4 x i64] }, ptr @base, i64 0, i32 1, i64 2)
@g_negative = global ptr getelementptr (i32, ptr @base, i64 -1)
@g_inrange = global ptr getelementptr inbounds inrange(0, 32) ({ i32, [4 x i64] }, ptr @base, i64 0, i32 1)
@g_no_indices = global ptr getelementptr (i8, ptr @base)
