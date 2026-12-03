; ModuleID = 'types_struct'
source_filename = "types_struct"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@s_empty = external global {  }
@s_flat = external global { i8, i32, ptr, double }
@s_nested = external global { { i8, i32, ptr, double }, [2 x i16], {  } }
@s_packed = external global <{ i8, i32, i16 }>
@s_packed_empty = external global <{  }>

declare { i8, i32, ptr, double } @struct_fn({ { i8, i32, ptr, double }, [2 x i16], {  } } %0, <{ i8, i32, i16 }> %1)
