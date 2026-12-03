; ModuleID = 'attributes_call_site'
source_filename = "attributes_call_site"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare ptr @callee(ptr %0, i32 %1)

; Function Attrs: nounwind uwtable(sync)
define nonnull ptr @caller(ptr nocapture readonly %0) #0 {
entry:
  %r = call dereferenceable(8) ptr @callee(ptr align 8 %0, i32 zeroext 7) #1
  ret ptr %r
}

attributes #0 = { nounwind uwtable(sync) }
attributes #1 = { builtin cold }
