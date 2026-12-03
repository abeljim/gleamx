; ModuleID = 'intrinsics_call_overloaded'
source_filename = "intrinsics_call_overloaded"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define void @calls(i32 %0, double %1, <4 x i32> %2, <4 x float> %3, ptr %4) {
entry:
  %ctlz = call i32 @llvm.ctlz.i32(i32 %0, i1 false)
  store i32 %ctlz, ptr %4
  %smax = call i32 @llvm.smax.i32(i32 %0, i32 %ctlz)
  store i32 %smax, ptr %4
  %smax_again = call i32 @llvm.smax.i32(i32 %smax, i32 %0)
  store i32 %smax_again, ptr %4
  %ovf = call { i32, i1 } @llvm.sadd.with.overflow.i32(i32 %0, i32 %smax)
  %ovf_bit = extractvalue { i32, i1 } %ovf, 1
  store i1 %ovf_bit, ptr %4
  %vovf = call { <4 x i32>, <4 x i1> } @llvm.umul.with.overflow.v4i32(<4 x i32> %2, <4 x i32> %2)
  %vovf_bits = extractvalue { <4 x i32>, <4 x i1> } %vovf, 1
  store <4 x i1> %vovf_bits, ptr %4
  %scmp = call i8 @llvm.scmp.i8.i32(i32 %0, i32 %smax)
  store i8 %scmp, ptr %4
  %fma = call fast double @llvm.fma.f64(double %1, double %1, double %1)
  store double %fma, ptr %4
  %sqrt = call double @llvm.sqrt.f64(double %fma)
  store double %sqrt, ptr %4
  %powi = call double @llvm.powi.f64.i32(double %1, i32 %0)
  store double %powi, ptr %4
  %frexp = call { double, i32 } @llvm.frexp.f64.i32(double %1)
  %exponent = extractvalue { double, i32 } %frexp, 1
  store i32 %exponent, ptr %4
  %sincos = call { double, double } @llvm.sincos.f64(double %1)
  %sine = extractvalue { double, double } %sincos, 0
  store double %sine, ptr %4
  %lround = call i64 @llvm.lround.i64.f64(double %1)
  store i64 %lround, ptr %4
  %is_nan = call i1 @llvm.is.fpclass.f64(double %1, i32 3)
  store i1 %is_nan, ptr %4
  %reduce = call i32 @llvm.vector.reduce.add.v4i32(<4 x i32> %2)
  store i32 %reduce, ptr %4
  %freduce = call fast float @llvm.vector.reduce.fadd.v4f32(float 0x0000000000000000, <4 x float> %3)
  store float %freduce, ptr %4
  %fmax = call float @llvm.vector.reduce.fmax.v4f32(<4 x float> %3)
  store float %fmax, ptr %4
  %expect = call i32 @llvm.expect.i32(i32 %0, i32 0)
  store i32 %expect, ptr %4
  %masked = call ptr @llvm.ptrmask.p0.i64(ptr %4, i64 -16)
  store ptr %masked, ptr %4
  %objsize = call i64 @llvm.objectsize.i64.p0(ptr %4, i1 false, i1 true, i1 false)
  store i64 %objsize, ptr %4
  %ret_addr = call ptr @llvm.returnaddress(i32 0)
  store ptr %ret_addr, ptr %4
  call void @llvm.prefetch.p0(ptr %4, i32 0, i32 3, i32 1)
  call void @llvm.donothing()
  call void @llvm.sideeffect()
  ret void
}

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.ctlz.i32(i32 %0, i1 immarg %1) #0

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare i32 @llvm.smax.i32(i32 %0, i32 %1) #1

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare { i32, i1 } @llvm.sadd.with.overflow.i32(i32 %0, i32 %1) #1

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare { <4 x i32>, <4 x i1> } @llvm.umul.with.overflow.v4i32(<4 x i32> %0, <4 x i32> %1) #1

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare i8 @llvm.scmp.i8.i32(i32 %0, i32 %1) #1

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare double @llvm.fma.f64(double %0, double %1, double %2) #1

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare double @llvm.sqrt.f64(double %0) #0

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare double @llvm.powi.f64.i32(double %0, i32 %1) #0

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare { double, i32 } @llvm.frexp.f64.i32(double %0) #1

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare { double, double } @llvm.sincos.f64(double %0) #0

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare i64 @llvm.lround.i64.f64(double %0) #1

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare i1 @llvm.is.fpclass.f64(double %0, i32 immarg %1) #1

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.vector.reduce.add.v4i32(<4 x i32> %0) #0

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare float @llvm.vector.reduce.fadd.v4f32(float %0, <4 x float> %1) #0

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare float @llvm.vector.reduce.fmax.v4f32(<4 x float> %0) #0

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.expect.i32(i32 %0, i32 %1) #2

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare ptr @llvm.ptrmask.p0.i64(ptr %0, i64 %1) #0

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i64 @llvm.objectsize.i64.p0(ptr %0, i1 immarg %1, i1 immarg %2, i1 immarg %3) #0

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(none)
declare ptr @llvm.returnaddress(i32 immarg %0) #2

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(readwrite)
declare void @llvm.prefetch.p0(ptr nocapture readonly %0, i32 immarg %1, i32 immarg %2, i32 immarg %3) #3

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(none)
declare void @llvm.donothing() #2

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(inaccessiblemem: readwrite)
declare void @llvm.sideeffect() #4

attributes #0 = { nounwind speculatable willreturn nofree nosync nocallback memory(none) }
attributes #1 = { nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison }
attributes #2 = { nounwind willreturn nofree nosync nocallback memory(none) }
attributes #3 = { nounwind willreturn nofree nosync nocallback memory(readwrite) }
attributes #4 = { nounwind willreturn nofree nosync nocallback memory(inaccessiblemem: readwrite) }
