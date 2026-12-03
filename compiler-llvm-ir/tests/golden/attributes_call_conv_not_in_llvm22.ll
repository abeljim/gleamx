; ModuleID = 'attributes_call_conv_not_in_llvm22'
source_filename = "attributes_call_conv_not_in_llvm22"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare cc12 void @cc_webkit_jscc()

declare cc86 void @cc_avr_builtincc()

declare cc94 void @cc_msp430_builtincc()

declare cc101 void @cc_m68k_intrcc()

declare cc110 void @cc_riscv_vectorcallcc()
