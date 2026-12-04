; ModuleID = 'types_named_struct_self_referential'
source_filename = "types_named_struct_self_referential"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

%Node = type { i64, ptr, [2 x ptr], { ptr, i32 } }

@head = external global %Node

define i64 @next_value(ptr %0) {
entry:
  %next_field = getelementptr inbounds %Node, ptr %0, i64 0, i32 1
  %next = load ptr, ptr %next_field, align 8
  %value_field = getelementptr inbounds %Node, ptr %next, i64 0, i32 0
  %value = load i64, ptr %value_field, align 8
  ret i64 %value
}
