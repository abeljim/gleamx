; ModuleID = 'constants_x86_fp80'
source_filename = "constants_x86_fp80"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@x_one = global x86_fp80 0xK3FFF8000000000000000
@x_neg_two = global x86_fp80 0xKC0008000000000000000
@x_neg_zero = global x86_fp80 0xK80000000000000000000
@x_inf = global x86_fp80 0xK7FFF8000000000000000
@x_nan = global x86_fp80 0xK7FFFC000000000000000
@x_denorm_min = global x86_fp80 0xK00000000000000000001
