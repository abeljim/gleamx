; ModuleID = 'inst_indirectbr'
source_filename = "inst_indirectbr"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define i32 @computed_goto(i1 %0) {
entry:
  %target = select i1 %0, ptr blockaddress(@computed_goto, %second), ptr blockaddress(@computed_goto, %first)
  indirectbr ptr %target, [label %first, label %second]

second:
  ret i32 2

first:
  ret i32 1
}
