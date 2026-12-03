; ModuleID = 'intrinsics_misc'
source_filename = "intrinsics_misc"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define void @misc(i1 %0, ptr %1) {
entry:
  %slot = alloca i64, align 8
  call void @llvm.lifetime.start.p0(ptr %slot)
  store i64 1, ptr %slot, align 8
  call void @llvm.lifetime.end.p0(ptr %slot)
  %copy = alloca ptr, align 8
  call void @llvm.va_copy.p0(ptr %copy, ptr %1)
  br i1 %0, label %cold, label %hot

hot:
  call void @llvm.assume(i1 %0)
  ret void

cold:
  call void @llvm.assume(i1 true) [ "cold"() ]
  call void @llvm.trap()
  unreachable
}

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(argmem: readwrite)
declare void @llvm.lifetime.start.p0(ptr nocapture %0) #0

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(argmem: readwrite)
declare void @llvm.lifetime.end.p0(ptr nocapture %0) #0

; Function Attrs: nounwind willreturn nofree nosync nocallback
declare void @llvm.va_copy.p0(ptr %0, ptr %1) #1

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(inaccessiblemem: write)
declare void @llvm.assume(i1 noundef %0) #2

; Function Attrs: noreturn nounwind cold memory(inaccessiblemem: write)
declare void @llvm.trap() #3

attributes #0 = { nounwind willreturn nofree nosync nocallback memory(argmem: readwrite) }
attributes #1 = { nounwind willreturn nofree nosync nocallback }
attributes #2 = { nounwind willreturn nofree nosync nocallback memory(inaccessiblemem: write) }
attributes #3 = { noreturn nounwind cold memory(inaccessiblemem: write) }
