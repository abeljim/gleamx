; ModuleID = 'constants_double'
source_filename = "constants_double"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@d_one = global double 0x3FF0000000000000
@d_tenth = global double 0x3FB999999999999A
@d_big = global double 0x7E37E43C8800759C
@d_neg_zero = global double 0x8000000000000000
@d_inf = global double 0x7FF0000000000000
@d_neg_inf = global double 0xFFF0000000000000
@d_qnan = global double 0x7FF8000000000000
@d_snan = global double 0x7FF0000000000001
@d_denorm_min = global double 0x0000000000000001
@d_max = global double 0x7FEFFFFFFFFFFFFF
