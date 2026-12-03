; ModuleID = 'globals_names'
source_filename = "globals_names"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@0 = private global i8 0
@1 = private global i8 1
@dup = global i8 2
@dup.2 = global i8 3
@dup.3 = global i8 4
@"needs quoting \22here\22" = global i8 5
@"1starts_with_digit" = global i8 6
@$valid.name-with_chars = global i8 7
@fmt_name_42 = global i8 8
