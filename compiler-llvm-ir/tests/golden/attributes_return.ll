; ModuleID = 'attributes_return'
source_filename = "attributes_return"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare zeroext i1 @r_zeroext()

declare signext i16 @r_signext()

declare noext i16 @r_noext()

declare inreg i32 @r_inreg()

declare noalias ptr @r_noalias()

declare nonnull ptr @r_nonnull()

declare dereferenceable(16) ptr @r_dereferenceable()

declare dereferenceable_or_null(32) ptr @r_dereferenceable_or_null()

declare align 64 ptr @r_align()

declare noundef i64 @r_noundef()

declare nofpclass( all) double @r_nofpclass()
