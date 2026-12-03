; ModuleID = 'intrinsics_metadata_params'
source_filename = "intrinsics_metadata_params"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define i1 @metadata_args(ptr %0) {
entry:
  %ok = call i1 @llvm.type.test(ptr %0, metadata !0)
  %loaded = call { ptr, i1 } @llvm.type.checked.load(ptr %0, i32 8, metadata !0)
  %fn_ptr = extractvalue { ptr, i1 } %loaded, 0
  call void @llvm.codeview.annotation(metadata !1)
  ret i1 %ok
}

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i1 @llvm.type.test(ptr %0, metadata %1) #0

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(none)
declare { ptr, i1 } @llvm.type.checked.load(ptr %0, i32 %1, metadata %2) #1

; Function Attrs: noduplicate nounwind willreturn nofree nosync nocallback memory(inaccessiblemem: readwrite)
declare void @llvm.codeview.annotation(metadata %0) #2

attributes #0 = { nounwind speculatable willreturn nofree nosync nocallback memory(none) }
attributes #1 = { nounwind willreturn nofree nosync nocallback memory(none) }
attributes #2 = { noduplicate nounwind willreturn nofree nosync nocallback memory(inaccessiblemem: readwrite) }

!0 = !{!"_ZTS1A"}
!1 = !{!"annotation text"}
