; ModuleID = 'combined_program_stripped'
source_filename = "combined_program_stripped"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

module asm ".globl program_marker"
module asm "program_marker:"

%List = type { ptr, i64 }

$shared_table = comdat any

@greeting = private unnamed_addr constant [13 x i8] c"total: %lld\0A\00", align 1
@empty_list = global %List zeroinitializer
@shared_table = linkonce_odr global [3 x i64] [i64 1, i64 2, i64 3], comdat

; Function Attrs: nounwind
declare i32 @printf(ptr nocapture readonly %0, ...) #0

; Function Attrs: nounwind willreturn memory(none)
define internal fastcc i64 @step(i64 %0, i64 %1) #1 {
2:
  %3 = urem i64 %1, 3
  switch i64 %3, label %8 [
    i64 0, label %6
    i64 1, label %4
  ]

4:
  %5 = mul i64 %0, 2
  br label %12

6:
  %7 = add nsw i64 %0, %1
  br label %12

8:
  %9 = getelementptr inbounds [3 x i64], ptr @shared_table, i64 0, i64 %3
  %10 = load i64, ptr %9, align 8
  %11 = sub i64 %0, %10
  br label %12

12:
  %13 = phi i64 [ %7, %6 ], [ %5, %4 ], [ %11, %8 ]
  ret i64 %13
}

define i32 @main(i64 %0) {
1:
  %2 = alloca i64, align 8
  call void @llvm.lifetime.start.p0(ptr %2)
  br label %3

3:
  %4 = phi i64 [ 0, %1 ], [ %7, %3 ]
  %5 = phi i64 [ 0, %1 ], [ %6, %3 ]
  %6 = call fastcc i64 @step(i64 %5, i64 %4) #1
  %7 = add nuw i64 %4, 1
  %8 = icmp ult i64 %7, %0
  br i1 %8, label %3, label %9

9:
  store i64 %6, ptr %2, align 8
  %10 = load i64, ptr %2, align 8
  %11 = call i32 (ptr, ...) @printf(ptr nocapture readonly @greeting, i64 %10) #0
  call void @llvm.lifetime.end.p0(ptr %2)
  %12 = trunc i64 %10 to i32
  ret i32 %12
}

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(argmem: readwrite)
declare void @llvm.lifetime.start.p0(ptr nocapture %0) #2

; Function Attrs: nounwind willreturn nofree nosync nocallback memory(argmem: readwrite)
declare void @llvm.lifetime.end.p0(ptr nocapture %0) #2

attributes #0 = { nounwind }
attributes #1 = { nounwind willreturn memory(none) }
attributes #2 = { nounwind willreturn nofree nosync nocallback memory(argmem: readwrite) }
