; ModuleID = 'types_layout_custom'
source_filename = "types_layout_custom"
target datalayout = "E-m:e-p:64:64:64:32-p1:32:32-p2:128:128:128:64-i1:8:8-i8:8:32-i16:16:32-i24:32-i64:64-i128:128-f16:16-f80:128-f128:128-v64:64-v128:128:128-a:0:64-n8:16:32:64-ni:2-S128"
target triple = "x86_64-unknown-linux-gnu"

%Named = type { i16, double }

@layout.i1 = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 1, i1 false, i64 1, i64 1, i64 1, i64 1, i1 true }
@layout.i8 = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 8, i1 false, i64 1, i64 1, i64 1, i64 4, i1 true }
@layout.i16 = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 16, i1 false, i64 2, i64 2, i64 2, i64 4, i1 true }
@layout.i24 = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 24, i1 false, i64 3, i64 4, i64 4, i64 4, i1 true }
@layout.i32 = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 32, i1 false, i64 4, i64 4, i64 4, i64 4, i1 true }
@layout.i64 = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 64, i1 false, i64 8, i64 8, i64 8, i64 8, i1 true }
@layout.i128 = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 128, i1 false, i64 16, i64 16, i64 16, i64 16, i1 true }
@layout.i200 = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 200, i1 false, i64 25, i64 32, i64 16, i64 16, i1 true }
@layout.half = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 16, i1 false, i64 2, i64 2, i64 2, i64 2, i1 true }
@layout.bfloat = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 16, i1 false, i64 2, i64 2, i64 2, i64 2, i1 true }
@layout.float = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 32, i1 false, i64 4, i64 4, i64 4, i64 4, i1 true }
@layout.double = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 64, i1 false, i64 8, i64 8, i64 8, i64 8, i1 true }
@layout.x86_fp80 = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 80, i1 false, i64 10, i64 16, i64 16, i64 16, i1 true }
@layout.fp128 = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 128, i1 false, i64 16, i64 16, i64 16, i64 16, i1 true }
@layout.ppc_fp128 = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 128, i1 false, i64 16, i64 16, i64 16, i64 16, i1 true }
@layout.ptr = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 64, i1 false, i64 8, i64 8, i64 8, i64 8, i1 true }
@layout.ptr_as1 = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 32, i1 false, i64 4, i64 4, i64 4, i64 4, i1 true }
@layout.ptr_as2 = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 128, i1 false, i64 16, i64 16, i64 16, i64 16, i1 true }
@layout.ptr_as270 = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 64, i1 false, i64 8, i64 8, i64 8, i64 8, i1 true }
@layout.v4i32 = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 128, i1 false, i64 16, i64 16, i64 16, i64 16, i1 true }
@layout.v3i8 = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 24, i1 false, i64 3, i64 4, i64 4, i64 4, i1 true }
@layout.v2i1 = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 2, i1 false, i64 1, i64 1, i64 1, i64 1, i1 true }
@layout.v8f64 = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 512, i1 false, i64 64, i64 64, i64 64, i64 64, i1 true }
@layout.nxv4i32 = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 128, i1 true, i64 16, i64 16, i64 16, i64 16, i1 true }
@layout.a3i32 = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 96, i1 false, i64 12, i64 12, i64 4, i64 4, i1 true }
@layout.a0i8 = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 0, i1 false, i64 0, i64 0, i64 1, i64 4, i1 true }
@layout.a2x86_fp80 = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 256, i1 false, i64 32, i64 32, i64 16, i64 16, i1 true }
@layout.s_i8_i64 = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 128, i1 false, i64 16, i64 16, i64 8, i64 8, i1 true }
@layout.s_i8_i16_i8 = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 48, i1 false, i64 6, i64 6, i64 2, i64 8, i1 true }
@layout.p_i8_i64 = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 72, i1 false, i64 9, i64 9, i64 1, i64 8, i1 true }
@layout.s_empty = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 0, i1 false, i64 0, i64 0, i64 1, i64 8, i1 true }
@layout.named = constant { i64, i1, i64, i64, i64, i64, i1 } { i64 128, i1 false, i64 16, i64 16, i64 8, i64 8, i1 true }

declare void @derived_types(<4 x i8> %0, <8 x i32> %1, <2 x double> %2, ptr %3, { float, ptr } %4, half %5, i32 %6)
