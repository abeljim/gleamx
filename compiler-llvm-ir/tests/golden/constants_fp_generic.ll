; ModuleID = 'constants_fp_generic'
source_filename = "constants_fp_generic"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@fp_half = global half 0xH4100
@fp_float = global float 0x3FD0000000000000
@fp_double = global double 0x3EFF75104D551D69
@fp_fp128 = global fp128 0xLCEB0B2784C4CE0BF414B249AD2594C37
@fp_x86_fp80 = global x86_fp80 0xKC001E000000000000000
@fp_ppc_fp128 = global ppc_fp128 0xM3FE00000000000008000000000000000
@nan_half = global half 0xH7E00
@nan_float = global float 0x7FF8000000000000
@nan_double = global double 0x7FF8000000000000
@nan_fp128 = global fp128 0xL00000000000000007FFF800000000000
@nan_x86_fp80 = global x86_fp80 0xK7FFFC000000000000000
@nan_ppc_fp128 = global ppc_fp128 0xM7FF80000000000007FF8000000000000
