; ModuleID = 'constants_float'
source_filename = "constants_float"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@f_one = global float 0x3FF0000000000000
@f_tenth = global float 0x3FB99999A0000000
@f_neg = global float 0xC0934A0000000000
@f_neg_zero = global float 0x8000000000000000
@f_inf = global float 0x7FF0000000000000
@f_neg_inf = global float 0xFFF0000000000000
@f_qnan = global float 0x7FF8000000000000
@f_nan_payload = global float 0x7FF8024680000000
@f_snan = global float 0x7FF0000020000000
@f_neg_nan = global float 0xFFF8000000000000
@f_denorm_min = global float 0x36A0000000000000
@f_max = global float 0x47EFFFFFE0000000
