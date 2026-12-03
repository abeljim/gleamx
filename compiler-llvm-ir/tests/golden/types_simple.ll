; ModuleID = 'types_simple'
source_filename = "types_simple"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@a_double = global double 0x3FF8000000000000

declare void @takes_floats(half %0, bfloat %1, float %2, double %3, fp128 %4, x86_fp80 %5, ppc_fp128 %6)

declare half @ret_half()

declare bfloat @ret_bfloat()

declare fp128 @ret_fp128()

declare x86_fp80 @ret_x86_fp80()

declare ppc_fp128 @ret_ppc_fp128()
