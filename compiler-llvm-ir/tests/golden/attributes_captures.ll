; ModuleID = 'attributes_captures'
source_filename = "attributes_captures"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare void @p_captures_address_is_null(ptr captures(address_is_null, ret: none) %0)

declare void @p_captures_address(ptr captures(address, ret: none) %0)

declare void @p_captures_read_provenance(ptr captures(read_provenance, ret: none) %0)

declare void @p_captures_provenance(ptr captures(provenance, ret: none) %0)

declare void @p_captures_all(ptr captures(address, provenance) %0)

declare void @p_captures_ret_only(ptr captures(ret: address) %0)

declare void @p_captures_mixed(ptr captures(address_is_null, ret: address, provenance) %0)

declare void @p_captures_same(ptr captures(address) %0)

declare void @p_captures_implied(ptr captures(address, provenance) %0)
