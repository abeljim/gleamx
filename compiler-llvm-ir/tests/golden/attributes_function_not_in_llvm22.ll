; ModuleID = 'attributes_function_not_in_llvm22'
source_filename = "attributes_function_not_in_llvm22"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

; Function Attrs:
declare void @f_nooutline() #0

attributes #0 = { "nooutline" }
