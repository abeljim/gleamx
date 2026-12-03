; ModuleID = 'types_x86_amx'
source_filename = "types_x86_amx"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare void @takes_amx(x86_amx %0)
