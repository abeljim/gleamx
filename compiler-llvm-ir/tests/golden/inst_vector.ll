; ModuleID = 'inst_vector'
source_filename = "inst_vector"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define void @vectors(<4 x float> %0, <4 x float> %1, float %2, i32 %3, ptr %4) {
entry:
  %elem = extractelement <4 x float> %0, i32 %3
  %elem2 = extractelement <4 x float> %0, i64 2
  store float %elem, ptr %4
  store float %elem2, ptr %4
  %inserted = insertelement <4 x float> %0, float %2, i32 1
  store <4 x float> %inserted, ptr %4
  %interleaved = shufflevector <4 x float> %0, <4 x float> %1, <8 x i32> <i32 0, i32 4, i32 1, i32 5, i32 2, i32 6, i32 3, i32 7>
  store <8 x float> %interleaved, ptr %4
  %narrowed = shufflevector <4 x float> %0, <4 x float> poison, <2 x i32> <i32 3, i32 poison>
  store <2 x float> %narrowed, ptr %4
  %splat = insertelement <1 x float> poison, float %2, i32 0
  %splat.1 = shufflevector <1 x float> %splat, <1 x float> poison, <3 x i32> zeroinitializer
  store <3 x float> %splat.1, ptr %4
  %splat_const = insertelement <1 x float> poison, float 0x3FF0000000000000, i32 0
  %splat_const.1 = shufflevector <1 x float> %splat_const, <1 x float> poison, <4 x i32> zeroinitializer
  store <4 x float> %splat_const.1, ptr %4
  ret void
}
