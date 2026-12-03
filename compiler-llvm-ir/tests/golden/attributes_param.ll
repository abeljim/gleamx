; ModuleID = 'attributes_param'
source_filename = "attributes_param"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare void @p_zeroext(i8 zeroext %0)

declare void @p_signext(i8 signext %0)

declare void @p_noext(i8 noext %0)

declare void @p_inreg(i32 inreg %0)

declare void @p_byval(ptr byval({ i64, i64, i64 }) %0)

declare void @p_byref(ptr byref({ i64, i64, i64 }) %0)

declare void @p_preallocated(ptr preallocated({ i64, i64, i64 }) %0)

declare void @p_inalloca(ptr inalloca({ i64, i64, i64 }) %0)

declare void @p_sret(ptr sret({ i64, i64, i64 }) %0)

declare void @p_align(ptr align 16 %0)

declare void @p_noalias(ptr noalias %0)

declare void @p_nocapture(ptr nocapture %0)

declare void @p_captures_none(ptr captures(none) %0)

declare void @p_nofree(ptr nofree %0)

declare void @p_nest(ptr nest %0)

declare void @p_nonnull(ptr nonnull %0)

declare void @p_dereferenceable(ptr dereferenceable(24) %0)

declare void @p_dereferenceable_or_null(ptr dereferenceable_or_null(8) %0)

declare void @p_swiftself(ptr swiftself %0)

declare void @p_swiftasync(ptr swiftasync %0)

declare void @p_swifterror(ptr swifterror %0)

declare void @p_noundef(i32 noundef %0)

declare void @p_nofpclass_nan(double nofpclass( nan) %0)

declare void @p_nofpclass_pinf(float nofpclass( pinf) %0)

declare void @p_alignstack(ptr alignstack(8) %0)

declare void @p_allocalign(i64 allocalign %0)

declare void @p_allocptr(ptr allocptr %0)

declare void @p_readnone(ptr readnone %0)

declare void @p_readonly(ptr readonly %0)

declare void @p_writeonly(ptr writeonly %0)

declare void @p_writable(ptr writable %0)

declare void @p_dead_on_unwind(ptr dead_on_unwind %0)

declare ptr @p_returned(ptr returned %0)

declare void @p_multi(ptr align 4 noalias nonnull dereferenceable(4) %0, i32 signext noundef %1, ptr %2)
