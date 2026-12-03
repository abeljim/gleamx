; ModuleID = 'globals_mutability'
source_filename = "globals_mutability"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@mutable = global i32 1
@immutable = constant i32 2
@immutable_decl = external constant i32
