; ModuleID = 'globals_section'
source_filename = "globals_section"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@in_section = global i32 1, section ".data.custom"
@in_odd_section = global i32 2, section "__DATA,\22odd\\name\22"
@same_section = global i32 3, section ".data.custom"

define void @f_in_section() section ".text.custom" {
entry:
  ret void
}
