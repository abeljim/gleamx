; ModuleID = 'module_comdat_largest'
source_filename = "module_comdat_largest"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

$shared_largest = comdat largest

@shared_largest = weak_odr global [4 x i32] zeroinitializer, comdat
