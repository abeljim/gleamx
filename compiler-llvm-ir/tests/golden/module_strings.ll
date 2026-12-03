; ModuleID = 'module_strings'
source_filename = "module_strings"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@plain_name = global i8 1, section ".data.strings"
@fmt_name_7 = global i8 2, section ".data.fmt.3"
@trailing_name = global i8 3, section ".data.trailing"
@string_with_nul = global [15 x i8] c"nul terminated\00"
