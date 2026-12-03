; ModuleID = 'attributes_align_forward_reference'
source_filename = "attributes_align_forward_reference"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

; Function Attrs: alignstack(8)
declare void @fwd_align(ptr %0) #0

attributes #0 = { alignstack=8 }
