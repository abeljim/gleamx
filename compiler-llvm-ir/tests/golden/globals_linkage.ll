; ModuleID = 'globals_linkage'
source_filename = "globals_linkage"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@v_private = private global i32 1
@v_internal = internal global i32 1
@v_weak = weak global i32 1
@v_weak_odr = weak_odr global i32 1
@v_linkonce = linkonce global i32 1
@v_linkonce_odr = linkonce_odr global i32 1
@v_available_externally = available_externally global i32 1
@v_appending = appending global [2 x ptr] [ptr @v_internal, ptr @v_private]
@v_common = common global i32 0
@v_extern_weak = extern_weak global i32
@v_external_def = global i32 1
@v_external_decl = external global i32
