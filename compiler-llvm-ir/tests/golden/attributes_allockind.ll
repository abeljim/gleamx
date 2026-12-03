; ModuleID = 'attributes_allockind'
source_filename = "attributes_allockind"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

; Function Attrs: allockind(",allocuninitialized")
declare void @f_allockind_alloc() #0

; Function Attrs: allockind(",free")
declare void @f_allockind_free() #1

attributes #0 = { allockind(",allocuninitialized") }
attributes #1 = { allockind(",free") }
