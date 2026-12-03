; ModuleID = 'attributes_memory_other'
source_filename = "attributes_memory_other"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

; Function Attrs: memory(read)
declare void @f_memory_read() #0

; Function Attrs: memory(readwrite)
declare void @f_memory_readwrite() #1

; Function Attrs: memory(write, argmem: read, inaccessiblemem: none)
declare void @f_memory_mixed() #2

attributes #0 = { memory(read) }
attributes #1 = { memory(readwrite) }
attributes #2 = { memory(write, argmem: read, inaccessiblemem: none) }
