; ModuleID = 'globals_dll_storage'
source_filename = "globals_dll_storage"
target datalayout = "e-m:w-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-pc-windows-msvc"

@v_default = global i32 0
@v_import = external dllimport global i32
@v_export = dllexport global i32 0

declare dllimport void @f_import()
