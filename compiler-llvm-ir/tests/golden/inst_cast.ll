; ModuleID = 'inst_cast'
source_filename = "inst_cast"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define void @casts(i32 %0, double %1, ptr %2, ptr %3) {
entry:
  %trunc = trunc i32 %0 to i8
  store i8 %trunc, ptr %3
  %trunc_nuw = trunc nuw i32 %0 to i8
  store i8 %trunc_nuw, ptr %3
  %trunc_nsw = trunc nsw i32 %0 to i8
  store i8 %trunc_nsw, ptr %3
  %trunc_nuw_nsw = trunc nuw nsw i32 %0 to i8
  store i8 %trunc_nuw_nsw, ptr %3
  %zext = zext i32 %0 to i64
  store i64 %zext, ptr %3
  %sext = sext i32 %0 to i64
  store i64 %sext, ptr %3
  %fptrunc = fptrunc double %1 to float
  store float %fptrunc, ptr %3
  %fpext = fpext double %1 to fp128
  store fp128 %fpext, ptr %3
  %fptoui = fptoui double %1 to i32
  store i32 %fptoui, ptr %3
  %fptosi = fptosi double %1 to i32
  store i32 %fptosi, ptr %3
  %uitofp = uitofp i32 %0 to float
  store float %uitofp, ptr %3
  %sitofp = sitofp i32 %0 to float
  store float %sitofp, ptr %3
  %ptrtoint = ptrtoint ptr %2 to i64
  store i64 %ptrtoint, ptr %3
  %inttoptr = inttoptr i32 %0 to ptr
  store ptr %inttoptr, ptr %3
  %bitcast = bitcast double %1 to i64
  store i64 %bitcast, ptr %3
  %addrspacecast = addrspacecast ptr %2 to ptr addrspace(1)
  store ptr addrspace(1) %addrspacecast, ptr %3
  store i32 %0, ptr %3
  ret void
}
