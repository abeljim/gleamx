; ModuleID = 'constants_ppc_fp128'
source_filename = "constants_ppc_fp128"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@p_one = global ppc_fp128 0xM3FF00000000000000000000000000000
@p_sum = global ppc_fp128 0xM3FF00000000000003BC79CA10C924223
@p_neg_zero = global ppc_fp128 0xM80000000000000000000000000000000
@p_inf = global ppc_fp128 0xM7FF00000000000000000000000000000
@p_nan = global ppc_fp128 0xM7FF80000000000000000000000000000
