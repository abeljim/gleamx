; ModuleID = 'globals_unnamed_addr'
source_filename = "globals_unnamed_addr"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@v_default = global i8 0
@v_unnamed = unnamed_addr global i8 0
@v_local_unnamed = local_unnamed_addr global i8 0

declare void @f_unnamed() unnamed_addr

declare void @f_local_unnamed() local_unnamed_addr
