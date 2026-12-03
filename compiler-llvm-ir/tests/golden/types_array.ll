; ModuleID = 'types_array'
source_filename = "types_array"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@empty = external global [0 x i8]
@small = external global [3 x i32]
@large = external global [8589934592 x i8]
@nested = external global [2 x [3 x float]]
@of_vectors = external global [2 x <4 x i16>]
