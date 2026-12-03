; ModuleID = 'constants_asm'
source_filename = "constants_asm"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define void @asm_calls() {
entry:
  call void asm "nop", ""()
  call void asm sideeffect "nop", ""()
  call void asm alignstack "nop", ""()
  call void asm sideeffect alignstack "nop", ""()
  call void asm inteldialect "nop", ""()
  call void asm sideeffect inteldialect "nop", ""()
  call void asm alignstack inteldialect "nop", ""()
  call void asm sideeffect alignstack inteldialect "nop", ""()
  call void asm unwind "nop", ""()
  call void asm sideeffect unwind "nop", ""()
  call void asm alignstack unwind "nop", ""()
  call void asm sideeffect alignstack unwind "nop", ""()
  call void asm inteldialect unwind "nop", ""()
  call void asm sideeffect inteldialect unwind "nop", ""()
  call void asm alignstack inteldialect unwind "nop", ""()
  call void asm sideeffect alignstack inteldialect unwind "nop", ""()
  %sum = call i32 asm "lea ($1,$2), $0\0A\09# \22quoted\22 \\ text", "=r,r,r,~{dirflag},~{fpsr},~{flags}"(i32 1, i32 2)
  call void asm sideeffect "pause", ""()
  call void asm sideeffect "mfence", ""()
  ret void
}
