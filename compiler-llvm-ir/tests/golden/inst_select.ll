; ModuleID = 'inst_select'
source_filename = "inst_select"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define void @selects(i1 %0, <2 x i1> %1, i32 %2, float %3, <2 x float> %4, ptr %5) {
entry:
  %s = select i1 %0, i32 %2, i32 0
  store i32 %s, ptr %5
  %sf = select fast i1 %0, float %3, float 0x0000000000000000
  store float %sf, ptr %5
  %sv = select <2 x i1> %1, <2 x float> %4, <2 x float> zeroinitializer
  store <2 x float> %sv, ptr %5
  %svf = select fast <2 x i1> %1, <2 x float> %4, <2 x float> %4
  store <2 x float> %svf, ptr %5
  ret void
}
