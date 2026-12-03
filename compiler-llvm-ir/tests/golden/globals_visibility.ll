; ModuleID = 'globals_visibility'
source_filename = "globals_visibility"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@v_default = global i32 0
@v_hidden = hidden global i32 0
@v_protected = protected global i32 0
@v_hidden_decl = external hidden global i32
@v_internal_hidden = internal global i32 0

declare protected void @f_protected()
