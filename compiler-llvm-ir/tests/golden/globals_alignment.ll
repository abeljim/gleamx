; ModuleID = 'globals_alignment'
source_filename = "globals_alignment"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@align1 = global i8 0, align 1
@align16 = global i128 0, align 16
@align4096 = external global i32, align 4096
@align4g = global i32 0, align 4294967296
@align_default = global i32 0

define void @f_align64() align 64 {
entry:
  ret void
}
