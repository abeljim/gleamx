; ModuleID = 'inst_aggregate'
source_filename = "inst_aggregate"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define { { i32, i8 }, [2 x double] } @aggregates({ { i32, i8 }, [2 x double] } %0, i32 %1, double %2) {
entry:
  %nested = extractvalue { { i32, i8 }, [2 x double] } %0, 0, 1
  %arr_elem = extractvalue { { i32, i8 }, [2 x double] } %0, 1, 0
  %updated = insertvalue { { i32, i8 }, [2 x double] } %0, i32 %1, 0, 0
  %updated2 = insertvalue { { i32, i8 }, [2 x double] } %updated, double %arr_elem, 1, 1
  %built_inner = insertvalue { i32, i8 } poison, i32 %1, 0
  %built_inner.1 = insertvalue { i32, i8 } %built_inner, i8 %nested, 1
  %built_array = insertvalue [2 x double] poison, double %2, 0
  %built_array.1 = insertvalue [2 x double] %built_array, double %arr_elem, 1
  %built = insertvalue { { i32, i8 }, [2 x double] } poison, { i32, i8 } %built_inner.1, 0
  %built.1 = insertvalue { { i32, i8 }, [2 x double] } %built, [2 x double] %built_array.1, 1
  %all_const = insertvalue { i32, i8 } poison, i32 1, 0
  %all_const.1 = insertvalue { i32, i8 } %all_const, i8 2, 1
  %first = extractvalue { { i32, i8 }, [2 x double] } %built.1, 0
  %merged = insertvalue { { i32, i8 }, [2 x double] } %updated2, { i32, i8 } %first, 0
  ret { { i32, i8 }, [2 x double] } %merged
}
