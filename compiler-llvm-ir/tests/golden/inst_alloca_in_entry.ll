; ModuleID = 'inst_alloca_in_entry'
source_filename = "inst_alloca_in_entry"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define i32 @entry_allocas(i1 %0) {
entry:
  %fourth = alloca i16, align 2
  %third = alloca i8,i32 4
  %second = alloca i64, align 8
  %first = alloca i32, align 4
  store i32 1, ptr %first
  br i1 %0, label %then, label %join

then:
  store i8 3, ptr %third
  store i64 2, ptr %second
  br label %join

join:
  store i16 4, ptr %fourth
  %r = load i32, ptr %first, align 4
  ret i32 %r
}
