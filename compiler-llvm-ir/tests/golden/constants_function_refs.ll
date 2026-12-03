; ModuleID = 'constants_function_refs'
source_filename = "constants_function_refs"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

@block_addr = global ptr blockaddress(@with_blocks, %target)
@dso_equiv = global ptr dso_local_equivalent @external_fn
@no_cfi_ref = global ptr no_cfi @external_fn

define void @with_blocks() {
entry:
  br label %target

target:
  ret void
}

declare void @external_fn()
