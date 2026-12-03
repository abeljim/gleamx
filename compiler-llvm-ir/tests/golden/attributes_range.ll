; ModuleID = 'attributes_range'
source_filename = "attributes_range"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare void @p_range_i8(i8 range(i8 0, 10) %0)

declare void @p_range_negative(i32 range(i32 -5, 5) %0)

declare void @p_range_wrapping(i8 range(i8 100, -100) %0)

declare void @p_range_i1(i1 range(i1 0, -1) %0)

declare void @p_range_i64(i64 range(i64 -9223372036854775808, 9223372036854775807) %0)

declare void @p_range_vector(<4 x i32> range(i32 1, 100) %0)

declare void @p_range_i128(i128 range(i128 -1267650600228229401496703205376, 1329227995784915872903807060280344581) %0)

declare void @p_range_i100(i100 range(i100 -1, 7) %0)

declare range(i16 1, 256) i16 @r_range_i16()
