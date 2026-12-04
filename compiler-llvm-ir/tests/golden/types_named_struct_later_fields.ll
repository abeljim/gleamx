; ModuleID = 'types_named_struct_later_fields'
source_filename = "types_named_struct_later_fields"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

%Record = type { i48, [4 x i16], <2 x float>, { i8, [3 x i64] }, [2 x %Later] }
%Later = type <{ i24, i8 }>

@a_record = global %Record zeroinitializer, partition "records"
@later_elem = global ptr getelementptr inbounds (%Record, ptr @a_record, i64 0, i32 4, i64 1)

declare void @sink(i32 %0, ...)

declare void @take_record(ptr byval(%Record) %0)

define i40 @uses_record(i40 %0, ptr %1, i1 %2) {
entry:
  %slot = alloca %Record, align 8
  %field = getelementptr inbounds %Record, ptr %slot, i64 0, i32 1
  %arr = load [4 x i16], ptr %field, align 2
  %wide = load i48, ptr %slot, align 8
  %narrow = trunc i48 %wide to i40
  call void @take_record(ptr byval(%Record) %slot)
  call void asm sideeffect "", "r"(i40 %0)
  switch i48 %wide, label %join [
    i48 1, label %one
  ]

one:
  %changed = insertvalue [4 x i16] %arr, i16 7, 1
  br label %join

join:
  %merged = phi [4 x i16] [ %arr, %entry ], [ %changed, %one ]
  %third = extractvalue [4 x i16] %merged, 2
  ret i40 %narrow

uses:
  %fwd_field = getelementptr inbounds %Record, ptr %late_ptr, i64 0, i32 2
  %fwd_zext = zext i48 %late_wide to i64
  %fwd_first = extractvalue [4 x i16] %late_arr, 0
  call void (i32, ...) @sink(i32 0, i40 %late_narrow)
  unreachable

defs:
  %late_ptr = getelementptr i8, ptr %1, i64 8
  %late_wide = load i48, ptr %late_ptr, align 8
  %late_narrow = trunc i48 %late_wide to i40
  %late_arr = load [4 x i16], ptr %late_ptr, align 2
  unreachable
}
