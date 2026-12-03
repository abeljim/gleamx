; ModuleID = 'inst_value_names'
source_filename = "inst_value_names"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define i32 @value_names(i32 %lhs, i32 %"needs quoting", i32 %0) {
entry:
  %x = add i32 %lhs, %"needs quoting"
  %x.1 = mul i32 %x, %x
  %1 = sub i32 %x.1, %0
  %"with \22quotes\22 and space" = xor i32 %1, %x
  %"caf\C3\A9" = and i32 %"with \22quotes\22 and space", %lhs
  br label %x2

x2:
  ret i32 %"caf\C3\A9"
}
