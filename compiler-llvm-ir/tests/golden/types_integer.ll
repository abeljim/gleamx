; ModuleID = 'types_integer'
source_filename = "types_integer"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@widest = external global i8388607

declare void @preinterned(i1 %0, i8 %1, i16 %2, i29 %3, i32 %4, i64 %5, i80 %6, i128 %7)

declare void @arbitrary(i2 %0, i7 %1, i24 %2, i33 %3, i256 %4, i1024 %5, i65535 %6)
