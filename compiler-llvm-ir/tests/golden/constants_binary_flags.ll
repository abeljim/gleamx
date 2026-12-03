; ModuleID = 'constants_binary_flags'
source_filename = "constants_binary_flags"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@x = global i8 0
@b_add_nsw = global i64 add nsw (i64 ptrtoint (ptr @x to i64), i64 1)
@b_add_nuw = global i64 add nuw (i64 ptrtoint (ptr @x to i64), i64 2)
@b_sub_nsw = global i64 sub nsw (i64 ptrtoint (ptr @x to i64), i64 3)
@b_sub_nuw = global i64 sub nuw (i64 ptrtoint (ptr @x to i64), i64 4)
