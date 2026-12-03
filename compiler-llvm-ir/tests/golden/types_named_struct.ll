; ModuleID = 'types_named_struct'
source_filename = "types_named_struct"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

%Opaque = type opaque
%Node = type { ptr, i32 }
%PackedNamed = type <{ i8, i64 }>
%Inner = type { i16, %Node }
%InnerOpaque = type opaque
%"needs quoting" = type { %Inner, %InnerOpaque }
%Node.2 = type { i8 }

@opaque_ext = external global %Opaque
@a_node = external global { ptr }

declare void @uses_named(%PackedNamed %0, %"needs quoting" %1, %Node.2 %2)
