; ModuleID = 'intrinsics_metadata_string_operand'
source_filename = "intrinsics_metadata_string_operand"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define i1 @type_test(ptr %0) {
entry:
  %ok = call i1 @llvm.type.test(ptr %0, metadata !"_ZTS1A")
  ret i1 %ok
}

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i1 @llvm.type.test(ptr %0, metadata %1) #0

attributes #0 = { nounwind speculatable willreturn nofree nosync nocallback memory(none) }
