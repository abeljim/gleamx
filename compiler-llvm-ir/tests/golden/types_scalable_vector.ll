; ModuleID = 'types_scalable_vector'
source_filename = "types_scalable_vector"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare <vscale x 4 x i32> @scalable_vectors(<vscale x 16 x i1> %0, <vscale x 2 x double> %1, <vscale x 8 x bfloat> %2, <vscale x 2 x ptr> %3)
