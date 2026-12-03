; ModuleID = 'intrinsics_mem'
source_filename = "intrinsics_mem"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define void @mem(ptr %0, ptr %1, i64 %2, i32 %3) {
entry:
  call void @llvm.memcpy.p0.p0.i64(ptr align 8 %0, ptr align 4 %1, i64 %2, i1 false)
  call void @llvm.memcpy.inline.p0.p0.i64(ptr align 1 %0, ptr align 1 %1, i64 16, i1 false)
  call void @llvm.memcpy.p0.p0.i32(ptr %0, ptr %1, i32 %3, i1 true)
  call void @llvm.memmove.p0.p0.i64(ptr align 16 %0, ptr align 16 %1, i64 %2, i1 false)
  call void @llvm.memmove.p0.p0.i64(ptr %0, ptr %1, i64 %2, i1 true)
  call void @llvm.memset.p0.i64(ptr align 2 %0, i8 -86, i64 %2, i1 false)
  call void @llvm.memset.inline.p0.i64(ptr %0, i8 0, i64 32, i1 false)
  call void @llvm.memset.p0.i64(ptr align 4 %0, i8 1, i64 %2, i1 true)
  ret void
}

; Function Attrs: nounwind willreturn nofree nocallback memory(argmem: readwrite)
declare void @llvm.memcpy.p0.p0.i64(ptr noalias nocapture writeonly %0, ptr noalias nocapture readonly %1, i64 %2, i1 immarg %3) #0

; Function Attrs: nounwind willreturn nofree nocallback memory(argmem: readwrite)
declare void @llvm.memcpy.inline.p0.p0.i64(ptr noalias nocapture writeonly %0, ptr noalias nocapture readonly %1, i64 %2, i1 immarg %3) #0

; Function Attrs: nounwind willreturn nofree nocallback memory(argmem: readwrite)
declare void @llvm.memcpy.p0.p0.i32(ptr noalias nocapture writeonly %0, ptr noalias nocapture readonly %1, i32 %2, i1 immarg %3) #0

; Function Attrs: nounwind willreturn nofree nocallback memory(argmem: readwrite)
declare void @llvm.memmove.p0.p0.i64(ptr nocapture writeonly %0, ptr nocapture readonly %1, i64 %2, i1 immarg %3) #0

; Function Attrs: nounwind willreturn nofree nocallback memory(argmem: write)
declare void @llvm.memset.p0.i64(ptr nocapture writeonly %0, i8 %1, i64 %2, i1 immarg %3) #1

; Function Attrs: nounwind willreturn nofree nocallback memory(argmem: write)
declare void @llvm.memset.inline.p0.i64(ptr nocapture writeonly %0, i8 %1, i64 %2, i1 immarg %3) #1

attributes #0 = { nounwind willreturn nofree nocallback memory(argmem: readwrite) }
attributes #1 = { nounwind willreturn nofree nocallback memory(argmem: write) }
