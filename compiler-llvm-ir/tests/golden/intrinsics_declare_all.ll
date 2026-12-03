; ModuleID = 'intrinsics_declare_all'
source_filename = "intrinsics_declare_all"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

; Function Attrs: nounwind willreturn nofree nosync nocallback
declare void @llvm.va_start.p0(ptr %0) #0

; Function Attrs: nounwind willreturn nofree nosync nocallback
declare void @llvm.va_end.p0(ptr %0) #0

; Function Attrs: nounwind willreturn nofree nosync nocallback
declare void @llvm.va_copy.p0(ptr %0, ptr %1) #0

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(none)
declare ptr @llvm.returnaddress(i32 immarg %0) #1

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(none)
declare ptr @llvm.addressofreturnaddress.p0() #1

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(none)
declare ptr @llvm.sponentry.p0() #1

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(none)
declare ptr @llvm.frameaddress.p0(i32 immarg %0) #1

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(readwrite)
declare void @llvm.prefetch.p0(ptr nocapture readonly %0, i32 immarg %1, i32 immarg %2, i32 immarg %3) #2

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(none)
declare ptr @llvm.thread.pointer() #1

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.abs.i32(i32 %0, i1 immarg %1) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare i32 @llvm.smax.i32(i32 %0, i32 %1) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare i32 @llvm.smin.i32(i32 %0, i32 %1) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare i32 @llvm.umax.i32(i32 %0, i32 %1) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare i32 @llvm.umin.i32(i32 %0, i32 %1) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare i8 @llvm.scmp.i8.i32(i32 %0, i32 %1) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare i8 @llvm.ucmp.i8.i32(i32 %0, i32 %1) #4

; Function Attrs: nounwind willreturn nofree nocallback memory(argmem: readwrite)
declare void @llvm.memcpy.p0.p0.i64(ptr noalias nocapture writeonly %0, ptr noalias nocapture readonly %1, i64 %2, i1 immarg %3) #5

; Function Attrs: nounwind willreturn nofree nocallback memory(argmem: readwrite)
declare void @llvm.memcpy.inline.p0.p0.i64(ptr noalias nocapture writeonly %0, ptr noalias nocapture readonly %1, i64 %2, i1 immarg %3) #5

; Function Attrs: nounwind willreturn nofree nocallback memory(argmem: readwrite)
declare void @llvm.memmove.p0.p0.i64(ptr nocapture writeonly %0, ptr nocapture readonly %1, i64 %2, i1 immarg %3) #5

; Function Attrs: nounwind willreturn nofree nocallback memory(argmem: write)
declare void @llvm.memset.p0.i64(ptr nocapture writeonly %0, i8 %1, i64 %2, i1 immarg %3) #6

; Function Attrs: nounwind willreturn nofree nocallback memory(argmem: write)
declare void @llvm.memset.inline.p0.i64(ptr nocapture writeonly %0, i8 %1, i64 %2, i1 immarg %3) #6

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(argmem: readwrite)
declare void @llvm.lifetime.start.p0(ptr nocapture %0) #7

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(argmem: readwrite)
declare void @llvm.lifetime.end.p0(ptr nocapture %0) #7

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare double @llvm.sqrt.f64(double %0) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare double @llvm.powi.f64.i32(double %0, i32 %1) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare float @llvm.sin.f32(float %0) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare float @llvm.cos.f32(float %0) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare float @llvm.tan.f32(float %0) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare float @llvm.asin.f32(float %0) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare float @llvm.acos.f32(float %0) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare float @llvm.atan.f32(float %0) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare double @llvm.atan2.f64(double %0, double %1) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare float @llvm.sinh.f32(float %0) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare float @llvm.cosh.f32(float %0) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare float @llvm.tanh.f32(float %0) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare { double, double } @llvm.sincos.f64(double %0) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare { double, double } @llvm.sincospi.f64(double %0) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare { double, double } @llvm.modf.f64(double %0) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare double @llvm.pow.f64(double %0, double %1) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare double @llvm.exp.f64(double %0) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare double @llvm.exp2.f64(double %0) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare double @llvm.exp10.f64(double %0) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare double @llvm.ldexp.f64.i32(double %0, i32 %1) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare { double, i32 } @llvm.frexp.f64.i32(double %0) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare double @llvm.log.f64(double %0) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare double @llvm.log10.f64(double %0) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare double @llvm.log2.f64(double %0) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare double @llvm.fma.f64(double %0, double %1, double %2) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare double @llvm.fabs.f64(double %0) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare double @llvm.minnum.f64(double %0, double %1) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare double @llvm.maxnum.f64(double %0, double %1) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare double @llvm.minimum.f64(double %0, double %1) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare double @llvm.maximum.f64(double %0, double %1) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare double @llvm.minimumnum.f64(double %0, double %1) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare double @llvm.maximumnum.f64(double %0, double %1) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare double @llvm.copysign.f64(double %0, double %1) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare double @llvm.floor.f64(double %0) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare double @llvm.ceil.f64(double %0) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare double @llvm.trunc.f64(double %0) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare double @llvm.rint.f64(double %0) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare double @llvm.nearbyint.f64(double %0) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare double @llvm.round.f64(double %0) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare double @llvm.roundeven.f64(double %0) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare i64 @llvm.lround.i64.f64(double %0) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare i64 @llvm.llround.i64.f64(double %0) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare i64 @llvm.lrint.i64.f64(double %0) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare i64 @llvm.llrint.i64.f64(double %0) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare i32 @llvm.bitreverse.i32(i32 %0) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare i32 @llvm.bswap.i32(i32 %0) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare i32 @llvm.ctpop.i32(i32 %0) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.ctlz.i32(i32 %0, i1 immarg %1) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.cttz.i32(i32 %0, i1 immarg %1) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare i32 @llvm.fshl.i32(i32 %0, i32 %1, i32 %2) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare i32 @llvm.fshr.i32(i32 %0, i32 %1, i32 %2) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare i32 @llvm.clmul.i32(i32 %0, i32 %1) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare { i32, i1 } @llvm.sadd.with.overflow.i32(i32 %0, i32 %1) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare { i32, i1 } @llvm.uadd.with.overflow.i32(i32 %0, i32 %1) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare { i32, i1 } @llvm.ssub.with.overflow.i32(i32 %0, i32 %1) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare { i32, i1 } @llvm.usub.with.overflow.i32(i32 %0, i32 %1) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare { i32, i1 } @llvm.smul.with.overflow.i32(i32 %0, i32 %1) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare { i32, i1 } @llvm.umul.with.overflow.i32(i32 %0, i32 %1) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare i32 @llvm.sadd.sat.i32(i32 %0, i32 %1) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare i32 @llvm.uadd.sat.i32(i32 %0, i32 %1) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare i32 @llvm.ssub.sat.i32(i32 %0, i32 %1) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare i32 @llvm.usub.sat.i32(i32 %0, i32 %1) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.sshl.sat.i32(i32 %0, i32 %1) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.ushl.sat.i32(i32 %0, i32 %1) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.smul.fix.i32(i32 %0, i32 %1, i32 immarg %2) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.umul.fix.i32(i32 %0, i32 %1, i32 immarg %2) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.smul.fix.sat.i32(i32 %0, i32 %1, i32 immarg %2) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.umul.fix.sat.i32(i32 %0, i32 %1, i32 immarg %2) #3

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.sdiv.fix.i32(i32 %0, i32 %1, i32 immarg %2) #1

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.udiv.fix.i32(i32 %0, i32 %1, i32 immarg %2) #1

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.sdiv.fix.sat.i32(i32 %0, i32 %1, i32 immarg %2) #1

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.udiv.fix.sat.i32(i32 %0, i32 %1, i32 immarg %2) #1

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare double @llvm.canonicalize.f64(double %0) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare double @llvm.fmuladd.f64(double %0, double %1, double %2) #4

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.vector.reduce.add.v4i32(<4 x i32> %0) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare float @llvm.vector.reduce.fadd.v4f32(float %0, <4 x float> %1) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.vector.reduce.mul.v4i32(<4 x i32> %0) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare float @llvm.vector.reduce.fmul.v4f32(float %0, <4 x float> %1) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.vector.reduce.and.v4i32(<4 x i32> %0) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.vector.reduce.or.v4i32(<4 x i32> %0) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.vector.reduce.xor.v4i32(<4 x i32> %0) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.vector.reduce.smax.v4i32(<4 x i32> %0) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.vector.reduce.smin.v4i32(<4 x i32> %0) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.vector.reduce.umax.v4i32(<4 x i32> %0) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.vector.reduce.umin.v4i32(<4 x i32> %0) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare float @llvm.vector.reduce.fmax.v4f32(<4 x float> %0) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare float @llvm.vector.reduce.fmin.v4f32(<4 x float> %0) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare float @llvm.vector.reduce.fmaximum.v4f32(<4 x float> %0) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare float @llvm.vector.reduce.fminimum.v4f32(<4 x float> %0) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare <8 x i32> @llvm.vector.insert.v8i32.v2i32(<8 x i32> %0, <2 x i32> %1, i64 %2) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare <2 x i32> @llvm.vector.extract.v2i32.v8i32(<8 x i32> %0, i64 %1) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison
declare i1 @llvm.is.fpclass.f64(double %0, i32 immarg %1) #4

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(inaccessiblemem: readwrite)
declare void @llvm.var.annotation.p0.p0(ptr %0, ptr %1, ptr %2, i32 %3, ptr %4) #8

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(inaccessiblemem: readwrite)
declare ptr @llvm.ptr.annotation.p0.p0(ptr %0, ptr %1, ptr %2, i32 %3, ptr %4) #8

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(inaccessiblemem: readwrite)
declare i32 @llvm.annotation.i32.p0(i32 %0, ptr %1, ptr %2, i32 %3) #8

; Function Attrs: noduplicate nounwind willreturn nofree nosync nocallback memory(inaccessiblemem: readwrite)
declare void @llvm.codeview.annotation(metadata %0) #9

; Function Attrs: noreturn nounwind cold memory(inaccessiblemem: write)
declare void @llvm.trap() #10

; Function Attrs: nounwind
declare void @llvm.debugtrap() #11

; Function Attrs: noreturn nounwind cold
declare void @llvm.ubsantrap(i8 immarg %0) #12

; Function Attrs: nounwind willreturn nofree nosync nocallback
declare void @llvm.stackprotector(ptr %0, ptr %1) #0

; Function Attrs: nounwind willreturn nofree nosync nocallback
declare ptr @llvm.stackguard() #0

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i64 @llvm.objectsize.i64.p0(ptr %0, i1 immarg %1, i1 immarg %2, i1 immarg %3) #3

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(none)
declare i64 @llvm.expect.i64(i64 %0, i64 %1) #1

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(none)
declare i64 @llvm.expect.with.probability.i64(i64 %0, i64 %1, double immarg %2) #1

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(inaccessiblemem: write)
declare void @llvm.assume(i1 noundef %0) #13

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.ssa.copy.i32(i32 returned %0) #1

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i1 @llvm.type.test(ptr %0, metadata %1) #3

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(none)
declare { ptr, i1 } @llvm.type.checked.load(ptr %0, i32 %1, metadata %2) #1

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(none)
declare { ptr, i1 } @llvm.type.checked.load.relative(ptr %0, i32 %1, metadata %2) #1

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare double @llvm.arithmetic.fence.f64(double %0) #3

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(none)
declare void @llvm.donothing() #1

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(argmem: read)
declare ptr @llvm.load.relative.i32(ptr %0, i32 %1) #14

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(inaccessiblemem: readwrite)
declare void @llvm.sideeffect() #8

; Function Attrs: nounwind convergent willreturn nofree nosync nocallback memory(none)
declare i1 @llvm.is.constant.i32(i32 %0) #15

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare ptr @llvm.ptrmask.p0.i64(ptr %0, i64 %1) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare nonnull ptr @llvm.threadlocal.address.p0(ptr nonnull %0) #3

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(none)
declare i64 @llvm.vscale.i64() #1

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare void @llvm.dbg.declare(metadata %0, metadata %1, metadata %2) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare void @llvm.dbg.value(metadata %0, metadata %1, metadata %2) #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.amdgcn.workitem.id.x() #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.amdgcn.workitem.id.y() #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.amdgcn.workitem.id.z() #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.amdgcn.workgroup.id.x() #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.amdgcn.workgroup.id.y() #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.amdgcn.workgroup.id.z() #3

; Function Attrs: nounwind speculatable willreturn nofree nosync nocallback memory(none)
declare align 4 ptr addrspace(4) @llvm.amdgcn.dispatch.ptr() #3

; Function Attrs: nounwind readnone
declare i32 @llvm.nvvm.read.ptx.sreg.tid.x() #16

; Function Attrs: nounwind readnone
declare i32 @llvm.nvvm.read.ptx.sreg.tid.y() #16

; Function Attrs: nounwind readnone
declare i32 @llvm.nvvm.read.ptx.sreg.tid.z() #16

; Function Attrs: nounwind readnone
declare i32 @llvm.nvvm.read.ptx.sreg.ntid.x() #16

; Function Attrs: nounwind readnone
declare i32 @llvm.nvvm.read.ptx.sreg.ntid.y() #16

; Function Attrs: nounwind readnone
declare i32 @llvm.nvvm.read.ptx.sreg.ntid.z() #16

; Function Attrs: nounwind readnone
declare i32 @llvm.nvvm.read.ptx.sreg.ctaid.x() #16

; Function Attrs: nounwind readnone
declare i32 @llvm.nvvm.read.ptx.sreg.ctaid.y() #16

; Function Attrs: nounwind readnone
declare i32 @llvm.nvvm.read.ptx.sreg.ctaid.z() #16

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(none)
declare i32 @llvm.wasm.memory.size.i32(i32 %0) #1

; Function Attrs: nounwind willreturn nofree nosync nocallback
declare i32 @llvm.wasm.memory.grow.i32(i32 %0, i32 %1) #0

attributes #0 = { nounwind willreturn nofree nosync nocallback }
attributes #1 = { nounwind willreturn nofree nosync nocallback memory(none) }
attributes #2 = { nounwind willreturn nofree nosync nocallback memory(readwrite) }
attributes #3 = { nounwind speculatable willreturn nofree nosync nocallback memory(none) }
attributes #4 = { nounwind speculatable willreturn nofree nosync nocallback memory(none) nocreateundeforpoison }
attributes #5 = { nounwind willreturn nofree nocallback memory(argmem: readwrite) }
attributes #6 = { nounwind willreturn nofree nocallback memory(argmem: write) }
attributes #7 = { nounwind willreturn nofree nosync nocallback memory(argmem: readwrite) }
attributes #8 = { nounwind willreturn nofree nosync nocallback memory(inaccessiblemem: readwrite) }
attributes #9 = { noduplicate nounwind willreturn nofree nosync nocallback memory(inaccessiblemem: readwrite) }
attributes #10 = { noreturn nounwind cold memory(inaccessiblemem: write) }
attributes #11 = { nounwind }
attributes #12 = { noreturn nounwind cold }
attributes #13 = { nounwind willreturn nofree nosync nocallback memory(inaccessiblemem: write) }
attributes #14 = { nounwind willreturn nofree nosync nocallback memory(argmem: read) }
attributes #15 = { nounwind convergent willreturn nofree nosync nocallback memory(none) }
attributes #16 = { nounwind readnone }
