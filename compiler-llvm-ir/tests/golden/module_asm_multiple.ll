; ModuleID = 'module_asm_multiple'
source_filename = "module_asm_multiple"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

module asm ".section .text.first"
module asm ".ascii \22quote\\\22d\22"
module asm "  nop"
module asm "  nop"
