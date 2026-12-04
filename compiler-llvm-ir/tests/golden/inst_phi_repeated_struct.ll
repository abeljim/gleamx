; ModuleID = 'inst_phi_repeated_struct'
source_filename = "inst_phi_repeated_struct"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

define { { i8 }, { i8 } } @pick_pair(i1 %0, { { i8 }, { i8 } } %1) {
entry:
  br i1 %0, label %swap, label %join

swap:
  %first = extractvalue { { i8 }, { i8 } } %1, 0
  %second = extractvalue { { i8 }, { i8 } } %1, 1
  %half = insertvalue { { i8 }, { i8 } } %1, { i8 } %second, 0
  %swapped = insertvalue { { i8 }, { i8 } } %half, { i8 } %first, 1
  br label %join

join:
  %merged = phi { { i8 }, { i8 } } [ %1, %entry ], [ %swapped, %swap ]
  br label %loop

loop:
  %current = phi { { i8 }, { i8 } } [ %merged, %join ], [ %current, %loop ]
  br i1 %0, label %loop, label %exit

exit:
  ret { { i8 }, { i8 } } %current
}
