; ModuleID = 'globals_manipulation'
source_filename = "globals_manipulation"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@new_name = global i32 1
@replacement = global i32 4
@user = global ptr @replacement
@was_function = global i16 5
@alias_target = global i32 6
@explicit_global = internal unnamed_addr global i8 7

@was_variable_now_alias = alias ptr, ptr @alias_target

declare void @was_variable()
