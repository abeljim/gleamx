; ModuleID = 'debug_metadata_values'
source_filename = "debug_metadata_values"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@a_global = global i32 0

!values = !{!0, !1, !2}

!0 = !{!"fmt_string_7", !"a_global", !"trailing", !"quote\22 backslash\\ newline\0A byte\01"}
!1 = !{i1 true, i128 -5, double 0x3FF8000000000000, float 0x8000000000000000, ptr @a_global, ptr null, i8 undef, i16 poison, [2 x i8] zeroinitializer}
!2 = !{!0, !1, !3}
!3 = !{}
