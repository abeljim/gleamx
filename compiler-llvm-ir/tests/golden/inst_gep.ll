; ModuleID = 'inst_gep'
source_filename = "inst_gep"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define void @geps(ptr %0, i64 %1, <2 x i64> %2, ptr %3) {
entry:
  %byte = getelementptr i8, ptr %0, i64 %1
  store ptr %byte, ptr %3
  %elem = getelementptr inbounds { i8, i64, [4 x i32] }, ptr %0, i64 0, i32 2, i64 %1
  store ptr %elem, ptr %3
  %field = getelementptr inbounds { i8, i64, [4 x i32] }, ptr %0, i32 0, i32 1
  store ptr %field, ptr %3
  %lanes = getelementptr inbounds i32, ptr %0, <2 x i64> %2
  store <2 x ptr> %lanes, ptr %3
  %no_indices = getelementptr i8, ptr %0
  store ptr %no_indices, ptr %3
  ret void
}
