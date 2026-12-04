; ModuleID = 'inst_forward_ref_arith'
source_filename = "inst_forward_ref_arith"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define void @arith(i32 %0, double %1, i1 %2) {
entry:
  ret void

uses:
  %add = add i32 %x, 2
  %rhs_only = sub i32 %0, %x
  %exact = udiv exact i32 %x, 3
  %nuw_nsw = add nuw nsw i32 %x, 4
  %fast = fmul fast double %d, 0x4000000000000000
  %trunc = trunc i32 %x to i8
  %trunc_nuw = trunc nuw i32 %x to i8
  %sitofp = sitofp i32 %x to float
  %icmp = icmp slt i32 %x, 5
  %icmp_rhs_only = icmp ne i32 %0, %x
  %fcmp_fast = fcmp fast olt double %d, 0x0000000000000000
  %fneg = fneg double %d
  %fneg_fast = fneg fast double %d
  %select = select i1 %c, i32 %x, i32 0
  %select_false_only = select i1 %2, i32 %0, i32 %x
  %select_fast = select fast i1 %2, double %d, double %1
  unreachable

defs:
  %x = add i32 %0, 1
  %d = fadd double %1, 0x3FF0000000000000
  %c = icmp eq i32 %0, 0
  unreachable
}
