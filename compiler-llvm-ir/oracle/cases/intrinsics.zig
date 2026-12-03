//! Intrinsics: every intrinsic the builder defines is declared through
//! `getIntrinsic`, and a representative set is called, including every
//! signature shape (overloaded parameters and returns, multiple returns,
//! matched and changed-scalar parameters, `immarg` and metadata parameters)
//! and the `callMem*` / `callIntrinsicAssumeCold` helpers.
//!
//! The builder defines no vararg intrinsics.

const std = @import("std");
const Allocator = std.mem.Allocator;
const Builder = @import("../reference/Builder.zig");
const common = @import("common.zig");

/// `getIntrinsic` for every intrinsic LLVM 22 accepts as the builder
/// declares it.
pub fn intrinsics_declare_all(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "intrinsics_declare_all");
    errdefer b.deinit();
    const v4i32 = try b.vectorType(.normal, 4, .i32);
    const v4f32 = try b.vectorType(.normal, 4, .float);
    const v8i32 = try b.vectorType(.normal, 8, .i32);
    const v2i32 = try b.vectorType(.normal, 2, .i32);
    _ = try b.getIntrinsic(.va_start, &.{.ptr});
    _ = try b.getIntrinsic(.va_end, &.{.ptr});
    _ = try b.getIntrinsic(.va_copy, &.{.ptr});
    _ = try b.getIntrinsic(.returnaddress, &.{});
    _ = try b.getIntrinsic(.addressofreturnaddress, &.{.ptr});
    _ = try b.getIntrinsic(.sponentry, &.{.ptr});
    _ = try b.getIntrinsic(.frameaddress, &.{.ptr});
    _ = try b.getIntrinsic(.prefetch, &.{.ptr});
    _ = try b.getIntrinsic(.@"thread.pointer", &.{});
    _ = try b.getIntrinsic(.abs, &.{.i32});
    _ = try b.getIntrinsic(.smax, &.{.i32});
    _ = try b.getIntrinsic(.smin, &.{.i32});
    _ = try b.getIntrinsic(.umax, &.{.i32});
    _ = try b.getIntrinsic(.umin, &.{.i32});
    _ = try b.getIntrinsic(.scmp, &.{ .i8, .i32 });
    _ = try b.getIntrinsic(.ucmp, &.{ .i8, .i32 });
    _ = try b.getIntrinsic(.memcpy, &.{ .ptr, .ptr, .i64 });
    _ = try b.getIntrinsic(.@"memcpy.inline", &.{ .ptr, .ptr, .i64 });
    _ = try b.getIntrinsic(.memmove, &.{ .ptr, .ptr, .i64 });
    _ = try b.getIntrinsic(.memset, &.{ .ptr, .i64 });
    _ = try b.getIntrinsic(.@"memset.inline", &.{ .ptr, .i64 });
    _ = try b.getIntrinsic(.@"lifetime.start", &.{.ptr});
    _ = try b.getIntrinsic(.@"lifetime.end", &.{.ptr});
    _ = try b.getIntrinsic(.sqrt, &.{.double});
    _ = try b.getIntrinsic(.powi, &.{ .double, .i32 });
    _ = try b.getIntrinsic(.sin, &.{.float});
    _ = try b.getIntrinsic(.cos, &.{.float});
    _ = try b.getIntrinsic(.tan, &.{.float});
    _ = try b.getIntrinsic(.asin, &.{.float});
    _ = try b.getIntrinsic(.acos, &.{.float});
    _ = try b.getIntrinsic(.atan, &.{.float});
    _ = try b.getIntrinsic(.atan2, &.{.double});
    _ = try b.getIntrinsic(.sinh, &.{.float});
    _ = try b.getIntrinsic(.cosh, &.{.float});
    _ = try b.getIntrinsic(.tanh, &.{.float});
    _ = try b.getIntrinsic(.sincos, &.{.double});
    _ = try b.getIntrinsic(.sincospi, &.{.double});
    _ = try b.getIntrinsic(.modf, &.{.double});
    _ = try b.getIntrinsic(.pow, &.{.double});
    _ = try b.getIntrinsic(.exp, &.{.double});
    _ = try b.getIntrinsic(.exp2, &.{.double});
    _ = try b.getIntrinsic(.exp10, &.{.double});
    _ = try b.getIntrinsic(.ldexp, &.{ .double, .i32 });
    _ = try b.getIntrinsic(.frexp, &.{ .double, .i32 });
    _ = try b.getIntrinsic(.log, &.{.double});
    _ = try b.getIntrinsic(.log10, &.{.double});
    _ = try b.getIntrinsic(.log2, &.{.double});
    _ = try b.getIntrinsic(.fma, &.{.double});
    _ = try b.getIntrinsic(.fabs, &.{.double});
    _ = try b.getIntrinsic(.minnum, &.{.double});
    _ = try b.getIntrinsic(.maxnum, &.{.double});
    _ = try b.getIntrinsic(.minimum, &.{.double});
    _ = try b.getIntrinsic(.maximum, &.{.double});
    _ = try b.getIntrinsic(.minimumnum, &.{.double});
    _ = try b.getIntrinsic(.maximumnum, &.{.double});
    _ = try b.getIntrinsic(.copysign, &.{.double});
    _ = try b.getIntrinsic(.floor, &.{.double});
    _ = try b.getIntrinsic(.ceil, &.{.double});
    _ = try b.getIntrinsic(.trunc, &.{.double});
    _ = try b.getIntrinsic(.rint, &.{.double});
    _ = try b.getIntrinsic(.nearbyint, &.{.double});
    _ = try b.getIntrinsic(.round, &.{.double});
    _ = try b.getIntrinsic(.roundeven, &.{.double});
    _ = try b.getIntrinsic(.lround, &.{ .i64, .double });
    _ = try b.getIntrinsic(.llround, &.{ .i64, .double });
    _ = try b.getIntrinsic(.lrint, &.{ .i64, .double });
    _ = try b.getIntrinsic(.llrint, &.{ .i64, .double });
    _ = try b.getIntrinsic(.bitreverse, &.{.i32});
    _ = try b.getIntrinsic(.bswap, &.{.i32});
    _ = try b.getIntrinsic(.ctpop, &.{.i32});
    _ = try b.getIntrinsic(.ctlz, &.{.i32});
    _ = try b.getIntrinsic(.cttz, &.{.i32});
    _ = try b.getIntrinsic(.fshl, &.{.i32});
    _ = try b.getIntrinsic(.fshr, &.{.i32});
    _ = try b.getIntrinsic(.clmul, &.{.i32});
    _ = try b.getIntrinsic(.@"sadd.with.overflow", &.{.i32});
    _ = try b.getIntrinsic(.@"uadd.with.overflow", &.{.i32});
    _ = try b.getIntrinsic(.@"ssub.with.overflow", &.{.i32});
    _ = try b.getIntrinsic(.@"usub.with.overflow", &.{.i32});
    _ = try b.getIntrinsic(.@"smul.with.overflow", &.{.i32});
    _ = try b.getIntrinsic(.@"umul.with.overflow", &.{.i32});
    _ = try b.getIntrinsic(.@"sadd.sat", &.{.i32});
    _ = try b.getIntrinsic(.@"uadd.sat", &.{.i32});
    _ = try b.getIntrinsic(.@"ssub.sat", &.{.i32});
    _ = try b.getIntrinsic(.@"usub.sat", &.{.i32});
    _ = try b.getIntrinsic(.@"sshl.sat", &.{.i32});
    _ = try b.getIntrinsic(.@"ushl.sat", &.{.i32});
    _ = try b.getIntrinsic(.@"smul.fix", &.{.i32});
    _ = try b.getIntrinsic(.@"umul.fix", &.{.i32});
    _ = try b.getIntrinsic(.@"smul.fix.sat", &.{.i32});
    _ = try b.getIntrinsic(.@"umul.fix.sat", &.{.i32});
    _ = try b.getIntrinsic(.@"sdiv.fix", &.{.i32});
    _ = try b.getIntrinsic(.@"udiv.fix", &.{.i32});
    _ = try b.getIntrinsic(.@"sdiv.fix.sat", &.{.i32});
    _ = try b.getIntrinsic(.@"udiv.fix.sat", &.{.i32});
    _ = try b.getIntrinsic(.canonicalize, &.{.double});
    _ = try b.getIntrinsic(.fmuladd, &.{.double});
    _ = try b.getIntrinsic(.@"vector.reduce.add", &.{v4i32});
    _ = try b.getIntrinsic(.@"vector.reduce.fadd", &.{v4f32});
    _ = try b.getIntrinsic(.@"vector.reduce.mul", &.{v4i32});
    _ = try b.getIntrinsic(.@"vector.reduce.fmul", &.{v4f32});
    _ = try b.getIntrinsic(.@"vector.reduce.and", &.{v4i32});
    _ = try b.getIntrinsic(.@"vector.reduce.or", &.{v4i32});
    _ = try b.getIntrinsic(.@"vector.reduce.xor", &.{v4i32});
    _ = try b.getIntrinsic(.@"vector.reduce.smax", &.{v4i32});
    _ = try b.getIntrinsic(.@"vector.reduce.smin", &.{v4i32});
    _ = try b.getIntrinsic(.@"vector.reduce.umax", &.{v4i32});
    _ = try b.getIntrinsic(.@"vector.reduce.umin", &.{v4i32});
    _ = try b.getIntrinsic(.@"vector.reduce.fmax", &.{v4f32});
    _ = try b.getIntrinsic(.@"vector.reduce.fmin", &.{v4f32});
    _ = try b.getIntrinsic(.@"vector.reduce.fmaximum", &.{v4f32});
    _ = try b.getIntrinsic(.@"vector.reduce.fminimum", &.{v4f32});
    _ = try b.getIntrinsic(.@"vector.insert", &.{ v8i32, v2i32 });
    _ = try b.getIntrinsic(.@"vector.extract", &.{ v2i32, v8i32 });
    _ = try b.getIntrinsic(.@"is.fpclass", &.{.double});
    _ = try b.getIntrinsic(.@"var.annotation", &.{ .ptr, .ptr });
    _ = try b.getIntrinsic(.@"ptr.annotation", &.{ .ptr, .ptr });
    _ = try b.getIntrinsic(.annotation, &.{ .i32, .ptr });
    _ = try b.getIntrinsic(.@"codeview.annotation", &.{});
    _ = try b.getIntrinsic(.trap, &.{});
    _ = try b.getIntrinsic(.debugtrap, &.{});
    _ = try b.getIntrinsic(.ubsantrap, &.{});
    _ = try b.getIntrinsic(.stackprotector, &.{});
    _ = try b.getIntrinsic(.stackguard, &.{});
    _ = try b.getIntrinsic(.objectsize, &.{ .i64, .ptr });
    _ = try b.getIntrinsic(.expect, &.{.i64});
    _ = try b.getIntrinsic(.@"expect.with.probability", &.{.i64});
    _ = try b.getIntrinsic(.assume, &.{});
    _ = try b.getIntrinsic(.@"ssa.copy", &.{.i32});
    _ = try b.getIntrinsic(.@"type.test", &.{});
    _ = try b.getIntrinsic(.@"type.checked.load", &.{});
    _ = try b.getIntrinsic(.@"type.checked.load.relative", &.{});
    _ = try b.getIntrinsic(.@"arithmetic.fence", &.{.double});
    _ = try b.getIntrinsic(.donothing, &.{});
    _ = try b.getIntrinsic(.@"load.relative", &.{.i32});
    _ = try b.getIntrinsic(.sideeffect, &.{});
    _ = try b.getIntrinsic(.@"is.constant", &.{.i32});
    _ = try b.getIntrinsic(.ptrmask, &.{ .ptr, .i64 });
    _ = try b.getIntrinsic(.@"threadlocal.address", &.{.ptr});
    _ = try b.getIntrinsic(.vscale, &.{.i64});
    _ = try b.getIntrinsic(.@"dbg.declare", &.{});
    _ = try b.getIntrinsic(.@"dbg.value", &.{});
    _ = try b.getIntrinsic(.@"amdgcn.workitem.id.x", &.{});
    _ = try b.getIntrinsic(.@"amdgcn.workitem.id.y", &.{});
    _ = try b.getIntrinsic(.@"amdgcn.workitem.id.z", &.{});
    _ = try b.getIntrinsic(.@"amdgcn.workgroup.id.x", &.{});
    _ = try b.getIntrinsic(.@"amdgcn.workgroup.id.y", &.{});
    _ = try b.getIntrinsic(.@"amdgcn.workgroup.id.z", &.{});
    _ = try b.getIntrinsic(.@"amdgcn.dispatch.ptr", &.{});
    _ = try b.getIntrinsic(.@"nvvm.read.ptx.sreg.tid.x", &.{});
    _ = try b.getIntrinsic(.@"nvvm.read.ptx.sreg.tid.y", &.{});
    _ = try b.getIntrinsic(.@"nvvm.read.ptx.sreg.tid.z", &.{});
    _ = try b.getIntrinsic(.@"nvvm.read.ptx.sreg.ntid.x", &.{});
    _ = try b.getIntrinsic(.@"nvvm.read.ptx.sreg.ntid.y", &.{});
    _ = try b.getIntrinsic(.@"nvvm.read.ptx.sreg.ntid.z", &.{});
    _ = try b.getIntrinsic(.@"nvvm.read.ptx.sreg.ctaid.x", &.{});
    _ = try b.getIntrinsic(.@"nvvm.read.ptx.sreg.ctaid.y", &.{});
    _ = try b.getIntrinsic(.@"nvvm.read.ptx.sreg.ctaid.z", &.{});
    _ = try b.getIntrinsic(.@"wasm.memory.size", &.{.i32});
    _ = try b.getIntrinsic(.@"wasm.memory.grow", &.{.i32});
    return b;
}

/// Calls of overloaded intrinsics: one and several overloaded types, a
/// struct (multiple) return, `matches_changed_scalar` (`*.with.overflow`,
/// `is.fpclass`), `matches_scalar` (vector reductions), `immarg` operands,
/// `fast` calls, and reusing an already-declared intrinsic.
pub fn intrinsics_call_overloaded(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "intrinsics_call_overloaded");
    errdefer b.deinit();
    const v4 = try b.vectorType(.normal, 4, .i32);
    const v4f = try b.vectorType(.normal, 4, .float);
    const f = try b.addFunction(try b.fnType(.void, &.{ .i32, .double, v4, v4f, .ptr }, .normal), try b.strtabString("calls"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const x = wip.arg(0);
    const d = wip.arg(1);
    const out = wip.arg(4);
    const ctlz = try wip.callIntrinsic(.normal, .none, .ctlz, &.{.i32}, &.{ x, Builder.Value.false }, "ctlz");
    _ = try wip.store(.normal, ctlz, out, .default);
    const smax = try wip.callIntrinsic(.normal, .none, .smax, &.{.i32}, &.{ x, ctlz }, "smax");
    _ = try wip.store(.normal, smax, out, .default);
    const smax_again = try wip.callIntrinsic(.normal, .none, .smax, &.{.i32}, &.{ smax, x }, "smax_again");
    _ = try wip.store(.normal, smax_again, out, .default);
    const ovf = try wip.callIntrinsic(.normal, .none, .@"sadd.with.overflow", &.{.i32}, &.{ x, smax }, "ovf");
    const ovf_bit = try wip.extractValue(ovf, &.{1}, "ovf_bit");
    _ = try wip.store(.normal, ovf_bit, out, .default);
    const vovf = try wip.callIntrinsic(.normal, .none, .@"umul.with.overflow", &.{v4}, &.{ wip.arg(2), wip.arg(2) }, "vovf");
    _ = try wip.store(.normal, try wip.extractValue(vovf, &.{1}, "vovf_bits"), out, .default);
    const scmp = try wip.callIntrinsic(.normal, .none, .scmp, &.{ .i8, .i32 }, &.{ x, smax }, "scmp");
    _ = try wip.store(.normal, scmp, out, .default);
    const fma = try wip.callIntrinsic(.fast, .none, .fma, &.{.double}, &.{ d, d, d }, "fma");
    _ = try wip.store(.normal, fma, out, .default);
    const sqrt = try wip.callIntrinsic(.normal, .none, .sqrt, &.{.double}, &.{fma}, "sqrt");
    _ = try wip.store(.normal, sqrt, out, .default);
    const powi = try wip.callIntrinsic(.normal, .none, .powi, &.{ .double, .i32 }, &.{ d, x }, "powi");
    _ = try wip.store(.normal, powi, out, .default);
    const frexp = try wip.callIntrinsic(.normal, .none, .frexp, &.{ .double, .i32 }, &.{d}, "frexp");
    _ = try wip.store(.normal, try wip.extractValue(frexp, &.{1}, "exponent"), out, .default);
    const sincos = try wip.callIntrinsic(.normal, .none, .sincos, &.{.double}, &.{d}, "sincos");
    _ = try wip.store(.normal, try wip.extractValue(sincos, &.{0}, "sine"), out, .default);
    const lround = try wip.callIntrinsic(.normal, .none, .lround, &.{ .i64, .double }, &.{d}, "lround");
    _ = try wip.store(.normal, lround, out, .default);
    const fpclass = try wip.callIntrinsic(.normal, .none, .@"is.fpclass", &.{.double}, &.{ d, try b.intValue(.i32, 3) }, "is_nan");
    _ = try wip.store(.normal, fpclass, out, .default);
    const reduce = try wip.callIntrinsic(.normal, .none, .@"vector.reduce.add", &.{v4}, &.{wip.arg(2)}, "reduce");
    _ = try wip.store(.normal, reduce, out, .default);
    const freduce = try wip.callIntrinsic(.fast, .none, .@"vector.reduce.fadd", &.{v4f}, &.{ try b.floatValue(0.0), wip.arg(3) }, "freduce");
    _ = try wip.store(.normal, freduce, out, .default);
    const fmax = try wip.callIntrinsic(.normal, .none, .@"vector.reduce.fmax", &.{v4f}, &.{wip.arg(3)}, "fmax");
    _ = try wip.store(.normal, fmax, out, .default);
    const expect = try wip.callIntrinsic(.normal, .none, .expect, &.{.i32}, &.{ x, try b.intValue(.i32, 0) }, "expect");
    _ = try wip.store(.normal, expect, out, .default);
    const ptrmask = try wip.callIntrinsic(.normal, .none, .ptrmask, &.{ .ptr, .i64 }, &.{ out, try b.intValue(.i64, -16) }, "masked");
    _ = try wip.store(.normal, ptrmask, out, .default);
    const objsize = try wip.callIntrinsic(.normal, .none, .objectsize, &.{ .i64, .ptr }, &.{ out, Builder.Value.false, Builder.Value.true, Builder.Value.false }, "objsize");
    _ = try wip.store(.normal, objsize, out, .default);
    const ret_addr = try wip.callIntrinsic(.normal, .none, .returnaddress, &.{}, &.{try b.intValue(.i32, 0)}, "ret_addr");
    _ = try wip.store(.normal, ret_addr, out, .default);
    _ = try wip.callIntrinsic(.normal, .none, .prefetch, &.{.ptr}, &.{ out, try b.intValue(.i32, 0), try b.intValue(.i32, 3), try b.intValue(.i32, 1) }, "");
    _ = try wip.callIntrinsic(.normal, .none, .donothing, &.{}, &.{}, "");
    _ = try wip.callIntrinsic(.normal, .none, .sideeffect, &.{}, &.{}, "");
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

/// `callMemCpy` (plain, inline, volatile), `callMemMove` and `callMemSet`
/// (plain, inline, volatile), with alignments on the pointer operands.
pub fn intrinsics_mem(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "intrinsics_mem");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.void, &.{ .ptr, .ptr, .i64, .i32 }, .normal), try b.strtabString("mem"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const dst = wip.arg(0);
    const src = wip.arg(1);
    const len = wip.arg(2);
    _ = try wip.callMemCpy(dst, .fromByteUnits(8), src, .fromByteUnits(4), len, .normal, false);
    _ = try wip.callMemCpy(dst, .fromByteUnits(1), src, .fromByteUnits(1), try b.intValue(.i64, 16), .normal, true);
    _ = try wip.callMemCpy(dst, .default, src, .default, wip.arg(3), .@"volatile", false);
    _ = try wip.callMemMove(dst, .fromByteUnits(16), src, .fromByteUnits(16), len, .normal);
    _ = try wip.callMemMove(dst, .default, src, .default, len, .@"volatile");
    _ = try wip.callMemSet(dst, .fromByteUnits(2), try b.intValue(.i8, 0xaa), len, .normal, false);
    _ = try wip.callMemSet(dst, .default, try b.intValue(.i8, 0), try b.intValue(.i64, 32), .normal, true);
    _ = try wip.callMemSet(dst, .fromByteUnits(4), try b.intValue(.i8, 1), len, .@"volatile", false);
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

/// Roc's `lifetime.start`/`lifetime.end` (pointer-only, LLVM 22 shape) on an
/// alloca, `assume` with the cold operand bundle
/// (`callIntrinsicAssumeCold`), `trap`, and `va_copy`.
pub fn intrinsics_misc(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "intrinsics_misc");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.void, &.{ .i1, .ptr }, .normal), try b.strtabString("misc"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    const entry = try wip.block(0, "entry");
    const cold = try wip.block(1, "cold");
    const hot = try wip.block(1, "hot");
    wip.cursor = .{ .block = entry };
    const slot = try wip.alloca(.normal, .i64, .none, .fromByteUnits(8), .default, "slot");
    _ = try wip.callIntrinsic(.normal, .none, .@"lifetime.start", &.{.ptr}, &.{slot}, "");
    _ = try wip.store(.normal, try b.intValue(.i64, 1), slot, .fromByteUnits(8));
    _ = try wip.callIntrinsic(.normal, .none, .@"lifetime.end", &.{.ptr}, &.{slot}, "");
    const copy = try wip.alloca(.normal, .ptr, .none, .fromByteUnits(8), .default, "copy");
    _ = try wip.callIntrinsic(.normal, .none, .va_copy, &.{.ptr}, &.{ copy, wip.arg(1) }, "");
    _ = try wip.brCond(wip.arg(0), cold, hot, .none);
    wip.cursor = .{ .block = cold };
    _ = try wip.callIntrinsicAssumeCold();
    _ = try wip.callIntrinsic(.normal, .none, .trap, &.{}, &.{}, "");
    _ = try wip.@"unreachable"();
    wip.cursor = .{ .block = hot };
    _ = try wip.callIntrinsic(.normal, .none, .assume, &.{}, &.{wip.arg(0)}, "");
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

/// Intrinsics with metadata parameters: `type.test`, `type.checked.load`
/// and `codeview.annotation`. (`dbg.declare` and `dbg.value` are covered in
/// the debug cases.) The type id is a tuple node; a bare metadata string
/// operand is `intrinsics_metadata_string_operand`.
pub fn intrinsics_metadata_params(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "intrinsics_metadata_params");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.i1, &.{.ptr}, .normal), try b.strtabString("metadata_args"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const type_id = try b.metadataTuple(&.{(try b.metadataString("_ZTS1A")).toMetadata()});
    const ok = try wip.callIntrinsic(.normal, .none, .@"type.test", &.{}, &.{ wip.arg(0), type_id.toValue() }, "ok");
    const loaded = try wip.callIntrinsic(.normal, .none, .@"type.checked.load", &.{}, &.{ wip.arg(0), try b.intValue(.i32, 8), type_id.toValue() }, "loaded");
    _ = try wip.extractValue(loaded, &.{0}, "fn_ptr");
    const annotation = try b.metadataTuple(&.{(try b.metadataString("annotation text")).toMetadata()});
    _ = try wip.callIntrinsic(.normal, .none, .@"codeview.annotation", &.{}, &.{annotation.toValue()}, "");
    _ = try wip.ret(ok);
    try wip.finish();
    return b;
}

/// A bare metadata string as a call operand, the usual form of a type id:
/// `call i1 @llvm.type.test(ptr %0, metadata !"_ZTS1A")`. (gleamx fix:
/// upstream `print` asserted on it; only tuples worked.)
pub fn intrinsics_metadata_string_operand(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "intrinsics_metadata_string_operand");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.i1, &.{.ptr}, .normal), try b.strtabString("type_test"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const type_id = try b.metadataString("_ZTS1A");
    const ok = try wip.callIntrinsic(.normal, .none, .@"type.test", &.{}, &.{ wip.arg(0), type_id.toMetadata().toValue() }, "ok");
    _ = try wip.ret(ok);
    try wip.finish();
    return b;
}
