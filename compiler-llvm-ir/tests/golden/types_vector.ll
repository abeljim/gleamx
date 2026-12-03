; ModuleID = 'types_vector'
source_filename = "types_vector"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare <4 x i32> @vectors(<1 x i1> %0, <16 x i8> %1, <2 x double> %2, <8 x half> %3, <4 x ptr> %4, <3 x i7> %5)
