; ModuleID = 'constants_half'
source_filename = "constants_half"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@h_one = global half 0xH3C00
@h_neg_zero = global half 0xH8000
@h_inf = global half 0xH7C00
@h_neg_inf = global half 0xHFC00
@h_qnan = global half 0xH7E00
@h_snan = global half 0xH7C01
@h_denorm = global half 0xH0001
@h_max = global half 0xH7BFF
