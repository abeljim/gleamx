; ModuleID = 'constants_aggregate'
source_filename = "constants_aggregate"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

%Pair = type { i16, i16 }

@a_struct = global { i8, i32, double } { i8 1, i32 2, double 0x4008000000000000 }
@a_packed = global <{ i8, i32 }> <{ i8 4, i32 5 }>
@a_named = global %Pair { i16 6, i16 7 }
@a_struct_zeros = global { i8, i32, double } zeroinitializer
@an_array = global [3 x i32] [i32 10, i32 20, i32 30]
@an_array_same = global [3 x i32] [i32 9, i32 9, i32 9]
@a_nested_array = global [2 x { i8, i32, double }] [{ i8, i32, double } zeroinitializer, { i8, i32, double } undef]
@a_string = global [13 x i8] c"hello, world\0A"
@a_string_nul = global [9 x i8] c"with nul\00"
@a_string_escapes = global [23 x i8] c"quote\22 back\\ tab\09 high\FF"
@a_string_zeros = global [3 x i8] zeroinitializer
@a_vector = global <4 x i32> <i32 1, i32 2, i32 3, i32 4>
@a_vector_same = global <4 x i32> <i32 8, i32 8, i32 8, i32 8>
@a_splat = global <8 x float> <float 0x3FF0000000000000, float 0x3FF0000000000000, float 0x3FF0000000000000, float 0x3FF0000000000000, float 0x3FF0000000000000, float 0x3FF0000000000000, float 0x3FF0000000000000, float 0x3FF0000000000000>
@a_splat_i1 = global <2 x i1> <i1 true, i1 true>
@a_float_vector = global <2 x double> <double 0x3FE0000000000000, double 0xBFE0000000000000>
