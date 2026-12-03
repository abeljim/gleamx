; ModuleID = 'attributes_elementtype'
source_filename = "attributes_elementtype"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define void @asm_elementtype(ptr %0) {
entry:
  call void asm sideeffect "incl $0", "=*m"(ptr elementtype(i32) %0)
  ret void
}
