; ModuleID = 'inst_forward_ref_control'
source_filename = "inst_forward_ref_control"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare i32 @callee(i32 %0)

declare double @fcallee(double %0)

declare i32 @printf(ptr %0, ...)

define i32 @calls(i32 %0, ptr %1) {
entry:
  ret i32 %0

uses:
  %fixed_arg = call i32 @callee(i32 %x)
  %callee = call i32 %fp(i32 %0)
  %callee_fast = tail call fast double %fp(double %d)
  %fixed_arg_fast = call fast double @fcallee(double %d)
  %varargs = call i32 (ptr, ...) @printf(ptr %1, i32 %x, double %d)
  %va_arg = va_arg ptr %list, i32
  ret i32 %x

defs:
  %x = add i32 %0, 1
  %fp = load ptr, ptr %1
  %d = sitofp i32 %0 to double
  %list = alloca ptr
  br label %uses
}

define void @terminators(i32 %0, i1 %1) {
entry:
  ret void

cond_br:
  br i1 %c, label %switch, label %indirect

switch:
  switch i32 %y, label %indirect [
    i32 0, label %defs
  ]

indirect:
  indirectbr ptr %addr, [label %defs]

defs:
  %y = add i32 %0, 1
  %c = icmp eq i32 %y, 0
  %addr = select i1 %1, ptr blockaddress(@terminators, %defs), ptr null
  ret void
}

define i32 @same_block(i32 %0, ptr %1) {
entry:
  ret i32 %0

backwards:
  %before = mul i32 %z, 2
  store i32 %z, ptr %1
  %z = add i32 %0, 1
  ret i32 %z
}
