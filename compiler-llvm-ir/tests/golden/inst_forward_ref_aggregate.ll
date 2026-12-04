; ModuleID = 'inst_forward_ref_aggregate'
source_filename = "inst_forward_ref_aggregate"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define void @aggregates(<4 x i32> %0, { i32, double } %1, ptr %2, i64 %3) {
entry:
  ret void

uses:
  %extractvalue = extractvalue { i32, double } %agg, 1
  %insertvalue = insertvalue { i32, double } %agg, i32 %elem, 0
  %insertvalue_elem = insertvalue { i32, double } %1, i32 %elem, 0
  %extractelement = extractelement <4 x i32> %v, i64 %idx
  %extractelement_index = extractelement <4 x i32> %0, i64 %idx
  %insertelement = insertelement <4 x i32> %v, i32 %elem, i64 %idx
  %insertelement_elem = insertelement <4 x i32> %0, i32 %elem, i64 0
  %shufflevector = shufflevector <4 x i32> %v, <4 x i32> %0, <4 x i32> <i32 0, i32 4, i32 1, i32 5>
  %shufflevector_rhs = shufflevector <4 x i32> %0, <4 x i32> %v, <4 x i32> <i32 0, i32 4, i32 1, i32 5>
  %gep = getelementptr inbounds i32, ptr %p, i64 %idx
  %gep_index = getelementptr { i32, double }, ptr %2, i64 %idx, i32 1
  unreachable

defs:
  %v = add <4 x i32> %0, %0
  %agg = insertvalue { i32, double } %1, i32 1, 0
  %first = extractvalue { i32, double } %1, 0
  %elem = add i32 %first, 1
  %idx = add i64 %3, 1
  %p = getelementptr i8, ptr %2, i64 8
  unreachable
}
