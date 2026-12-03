; ModuleID = 'attributes_call_conv_not_in_llvm22'
source_filename = "attributes_call_conv_not_in_llvm22"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare webkit_jscc void @cc_webkit_jscc()

declare avr_builtincc void @cc_avr_builtincc()

declare msp430_builtincc void @cc_msp430_builtincc()

declare m68k_intrcc void @cc_m68k_intrcc()

declare riscv_vectorcallcc void @cc_riscv_vectorcallcc()
