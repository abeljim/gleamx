; ModuleID = 'attributes_initializes'
source_filename = "attributes_initializes"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare void @p_initializes_one(ptr initializes((0, 4)) %0)

declare void @p_initializes_many(ptr initializes((-16, -8), (0, 4), (8, 24)) %0)

declare void @p_initializes_widest(ptr initializes((-9223372036854775808, 9223372036854775807)) %0)

declare void @p_initializes_one_again(ptr initializes((0, 4)) %0)
