; ModuleID = 'inst_conv'
source_filename = "inst_conv"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define void @convs(i32 %0, float %1, ptr %2, ptr %3) {
entry:
  %zext = zext i32 %0 to i64
  store i64 %zext, ptr %3
  %sext = sext i32 %0 to i64
  store i64 %sext, ptr %3
  %trunc = trunc i32 %0 to i8
  store i8 %trunc, ptr %3
  %trunc_nuw = trunc nuw i32 %0 to i8
  store i8 %trunc_nuw, ptr %3
  %trunc_nsw = trunc nsw i32 %0 to i8
  store i8 %trunc_nsw, ptr %3
  %trunc_nuw_nsw = trunc nuw nsw i32 %0 to i8
  store i8 %trunc_nuw_nsw, ptr %3
  %trunc_nsw_unneeded = trunc nsw i32 %0 to i8
  store i8 %trunc_nsw_unneeded, ptr %3
  %uitofp = uitofp i32 %0 to double
  store double %uitofp, ptr %3
  %sitofp = sitofp i32 %0 to double
  store double %sitofp, ptr %3
  %fptoui = fptoui float %1 to i16
  store i16 %fptoui, ptr %3
  %fptosi = fptosi float %1 to i16
  store i16 %fptosi, ptr %3
  %fpext = fpext float %1 to double
  store double %fpext, ptr %3
  %fptrunc = fptrunc float %1 to half
  store half %fptrunc, ptr %3
  %ptrtoint = ptrtoint ptr %2 to i64
  store i64 %ptrtoint, ptr %3
  %inttoptr = inttoptr i32 %0 to ptr
  store ptr %inttoptr, ptr %3
  %addrspacecast = addrspacecast ptr %2 to ptr addrspace(3)
  store ptr addrspace(3) %addrspacecast, ptr %3
  store i32 %0, ptr %3
  ret void
}
