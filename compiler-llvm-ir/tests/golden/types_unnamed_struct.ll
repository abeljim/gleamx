; ModuleID = 'types_unnamed_struct'
source_filename = "types_unnamed_struct"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

%0 = type { i32, ptr }
%1 = type opaque
%Named = type { %0, i8 }

@an_unnamed = external global %0
@an_unnamed_opaque = external global %1

declare void @uses_named(%Named %0)
