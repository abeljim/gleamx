; ModuleID = 'module_comdat_groups'
source_filename = "module_comdat_groups"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

$group = comdat any
$"needs quoting" = comdat any
$group_fn = comdat any

@group_data = linkonce_odr global i32 7, comdat($group)
@quoted_data = linkonce_odr global i8 1, comdat($"needs quoting")

define linkonce_odr void @group_fn() comdat {
entry:
  ret void
}

define linkonce_odr i32 @group_member_fn() comdat($group) {
entry:
  ret i32 0
}
