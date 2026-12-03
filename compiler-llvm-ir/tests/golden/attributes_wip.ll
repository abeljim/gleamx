; ModuleID = 'attributes_wip'
source_filename = "attributes_wip"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

; Function Attrs: nounwind
declare signext i32 @from_wip(i8 %0, ptr nonnull dereferenceable(4) %1) #0

; Function Attrs: nounwind willreturn
declare signext i32 @from_to_wip(i8 noundef %0, ptr nonnull dereferenceable(4) %1) #1

attributes #0 = { nounwind "k"="v" }
attributes #1 = { nounwind willreturn "k"="v" }
