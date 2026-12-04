; ModuleID = 'types_named_struct_mutually_recursive'
source_filename = "types_named_struct_mutually_recursive"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

%Tree = type { i64, %Forest, [2 x %Forest] }
%Forest = type { ptr, [4 x ptr], i32 }

@root = external global %Tree

define i64 @first_child_value(ptr %0) {
entry:
  %first_field = getelementptr inbounds %Tree, ptr %0, i64 0, i32 1, i32 0
  %first = load ptr, ptr %first_field, align 8
  %value = load i64, ptr %first, align 8
  ret i64 %value
}
