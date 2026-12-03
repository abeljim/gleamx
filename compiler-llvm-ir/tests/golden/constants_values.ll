; ModuleID = 'constants_values'
source_filename = "constants_values"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define void @stores(ptr %0) {
entry:
  store i32 7, ptr %0
  store i128 -170141183460469231731687303715884105728, ptr %0
  store double 0x4004000000000000, ptr %0
  store float 0x7FF8000000000000, ptr %0
  store half 0xH3555, ptr %0
  store float 0x3FE8000000000000, ptr %0
  store double 0xBFC0000000000000, ptr %0
  store fp128 0xL00000000000000004000000000000000, ptr %0
  store x86_fp80 0xK40008000000000000000, ptr %0
  store ppc_fp128 0xM40000000000000000000000000000000, ptr %0
  store ptr null, ptr %0
  store { i8, i8 } { i8 1, i8 2 }, ptr %0
  store [2 x i8] [i8 3, i8 4], ptr %0
  store [3 x i8] c"abc", ptr %0
  store <2 x i16> <i16 5, i16 6>, ptr %0
  store <2 x i16> <i16 7, i16 7>, ptr %0
  store { i8, i8 } zeroinitializer, ptr %0
  store i64 undef, ptr %0
  store i64 poison, ptr %0
  store ptr blockaddress(@stores, %next), ptr %0
  store ptr dso_local_equivalent @decl, ptr %0
  store ptr no_cfi @decl, ptr %0
  store ptr inttoptr (i64 64 to ptr), ptr %0
  store i64 ptrtoint (ptr @decl to i64), ptr %0
  store ptr getelementptr inbounds (i8, ptr @decl, i64 1), ptr %0
  store i64 add (i64 ptrtoint (ptr @decl to i64), i64 8), ptr %0
  br label %next

next:
  ret void
}

declare void @decl()
