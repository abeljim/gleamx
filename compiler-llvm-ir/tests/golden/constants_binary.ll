; ModuleID = 'constants_binary'
source_filename = "constants_binary"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@x = global i8 0
@y = global i8 0
@b_add = global i64 add (i64 ptrtoint (ptr @x to i64), i64 ptrtoint (ptr @y to i64))
@b_sub = global i64 sub (i64 ptrtoint (ptr @x to i64), i64 ptrtoint (ptr @y to i64))
@b_xor = global i64 xor (i64 ptrtoint (ptr @x to i64), i64 -1)
