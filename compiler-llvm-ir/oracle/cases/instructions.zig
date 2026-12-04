//! Every `WipFunction` instruction and flag variant.
//!
//! Not covered: `invoke`/`landingpad`/`callbr` and the other instructions
//! the builder has no constructor for.

const std = @import("std");
const Allocator = std.mem.Allocator;
const Builder = @import("../reference/Builder.zig");
const common = @import("common.zig");

/// `ret` with a value, `ret void`, and `unreachable`.
pub fn inst_ret_unreachable(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_ret_unreachable");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.i64, &.{.i64}, .normal), try b.strtabString("ret_value"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    _ = try wip.ret(wip.arg(0));
    try wip.finish();

    const g = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("ret_void"), .default);
    var wip_g = try Builder.WipFunction.init(&b, .{ .function = g, .strip = false });
    defer wip_g.deinit();
    wip_g.cursor = .{ .block = try wip_g.block(0, "entry") };
    _ = try wip_g.retVoid();
    try wip_g.finish();

    const h = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("never_returns"), .default);
    var wip_h = try Builder.WipFunction.init(&b, .{ .function = h, .strip = false });
    defer wip_h.deinit();
    wip_h.cursor = .{ .block = try wip_h.block(0, "entry") };
    _ = try wip_h.@"unreachable"();
    try wip_h.finish();

    const s = try b.addFunction(try b.fnType(try b.structType(.normal, &.{ .i32, .float }), &.{}, .normal), try b.strtabString("ret_struct"), .default);
    var wip_s = try Builder.WipFunction.init(&b, .{ .function = s, .strip = false });
    defer wip_s.deinit();
    wip_s.cursor = .{ .block = try wip_s.block(0, "entry") };
    _ = try wip_s.ret(try b.structValue(try b.structType(.normal, &.{ .i32, .float }), &.{ try b.intConst(.i32, 1), try b.floatConst(2.0) }));
    try wip_s.finish();
    return b;
}

/// Unconditional branches and conditional branches with no weights and
/// with `unpredictable`.
pub fn inst_br(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_br");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.i32, &.{ .i1, .i1 }, .normal), try b.strtabString("branches"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    const entry = try wip.block(0, "entry");
    const b1 = try wip.block(2, "b1");
    const b2 = try wip.block(2, "b2");
    const exit = try wip.block(1, "exit");
    wip.cursor = .{ .block = entry };
    _ = try wip.brCond(wip.arg(0), b1, b2, .none);
    wip.cursor = .{ .block = b1 };
    _ = try wip.brCond(wip.arg(1), b2, exit, .unpredictable);
    wip.cursor = .{ .block = b2 };
    _ = try wip.br(b1);
    wip.cursor = .{ .block = exit };
    _ = try wip.ret(try b.intValue(.i32, 0));
    try wip.finish();
    return b;
}

/// Conditional branches with `then_likely` and `else_likely` weights.
/// (gleamx fix: upstream printed the `!prof` attachment after a doubled comma,
/// `label %exit, , !prof !0`.)
pub fn inst_br_weights(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_br_weights");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.i32, &.{ .i1, .i1 }, .normal), try b.strtabString("weighted"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    const entry = try wip.block(0, "entry");
    const b1 = try wip.block(1, "b1");
    const exit = try wip.block(2, "exit");
    const other = try wip.block(1, "other");
    wip.cursor = .{ .block = entry };
    _ = try wip.brCond(wip.arg(0), b1, exit, .then_likely);
    wip.cursor = .{ .block = b1 };
    _ = try wip.brCond(wip.arg(1), other, exit, .else_likely);
    wip.cursor = .{ .block = other };
    _ = try wip.ret(try b.intValue(.i32, 1));
    wip.cursor = .{ .block = exit };
    _ = try wip.ret(try b.intValue(.i32, 0));
    try wip.finish();
    return b;
}

/// `switch` with no weights, explicit `!prof` weights, and one case.
pub fn inst_switch(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_switch");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.i32, &.{ .i32, .i8, .i64 }, .normal), try b.strtabString("switches"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    const entry = try wip.block(0, "entry");
    const s2 = try wip.block(1, "s2");
    const case_a = try wip.block(3, "case_a");
    const case_b = try wip.block(2, "case_b");
    const default = try wip.block(1, "default");

    wip.cursor = .{ .block = entry };
    var sw1 = try wip.@"switch"(wip.arg(0), s2, 3, .none);
    try sw1.addCase(try b.intConst(.i32, 1), case_a, &wip);
    try sw1.addCase(try b.intConst(.i32, 2), case_b, &wip);
    try sw1.addCase(try b.intConst(.i32, -7), case_a, &wip);
    sw1.finish(&wip);

    wip.cursor = .{ .block = s2 };
    const weights = try b.metadataTuple(&.{
        (try b.metadataString("branch_weights")).toMetadata(),
        try b.metadataConstant(try b.intConst(.i32, 10)),
        try b.metadataConstant(try b.intConst(.i32, 90)),
        try b.metadataConstant(try b.intConst(.i32, 5)),
    });
    var sw2 = try wip.@"switch"(wip.arg(1), default, 2, .fromMetadata(weights));
    try sw2.addCase(try b.intConst(.i8, 0), case_a, &wip);
    try sw2.addCase(try b.intConst(.i8, -1), case_b, &wip);
    sw2.finish(&wip);

    wip.cursor = .{ .block = case_a };
    _ = try wip.ret(try b.intValue(.i32, 1));
    wip.cursor = .{ .block = case_b };
    _ = try wip.ret(try b.intValue(.i32, 2));
    wip.cursor = .{ .block = default };
    _ = try wip.ret(try b.intValue(.i32, 0));
    try wip.finish();
    return b;
}

/// `switch` with `unpredictable` weights and no cases. (gleamx fix: upstream
/// printed the attachment without its separating comma, `]!unpredictable !{}`.)
pub fn inst_switch_unpredictable(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_switch_unpredictable");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.i32, &.{ .i64, .i64 }, .normal), try b.strtabString("unpredictable_switch"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    const entry = try wip.block(0, "entry");
    const next = try wip.block(1, "next");
    const one = try wip.block(1, "one");
    const default = try wip.block(2, "default");
    wip.cursor = .{ .block = entry };
    var empty = try wip.@"switch"(wip.arg(0), next, 0, .unpredictable);
    empty.finish(&wip);
    wip.cursor = .{ .block = next };
    var sw = try wip.@"switch"(wip.arg(1), default, 2, .unpredictable);
    try sw.addCase(try b.intConst(.i64, 1), one, &wip);
    try sw.addCase(try b.intConst(.i64, 2), default, &wip);
    sw.finish(&wip);
    wip.cursor = .{ .block = one };
    _ = try wip.ret(try b.intValue(.i32, 1));
    wip.cursor = .{ .block = default };
    _ = try wip.ret(try b.intValue(.i32, 0));
    try wip.finish();
    return b;
}

/// `indirectbr` to `blockaddress` targets.
pub fn inst_indirectbr(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_indirectbr");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.i32, &.{.i1}, .normal), try b.strtabString("computed_goto"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    const entry = try wip.block(0, "entry");
    const first = try wip.block(1, "first");
    const second = try wip.block(1, "second");
    wip.cursor = .{ .block = entry };
    const target = try wip.select(
        .normal,
        wip.arg(0),
        try b.blockAddrValue(f, @fromBackingInt(1)),
        try b.blockAddrValue(f, @fromBackingInt(2)),
        "target",
    );
    _ = try wip.indirectbr(target, &.{ first, second });
    wip.cursor = .{ .block = first };
    _ = try wip.ret(try b.intValue(.i32, 1));
    wip.cursor = .{ .block = second };
    _ = try wip.ret(try b.intValue(.i32, 2));
    try wip.finish();
    return b;
}

/// Every integer binary operator and flag variant, on scalars and vectors.
pub fn inst_binary_int(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_binary_int");
    errdefer b.deinit();
    const v4 = try b.vectorType(.normal, 4, .i32);
    const f = try b.addFunction(try b.fnType(.void, &.{ .i32, .i32, v4, v4, .ptr }, .normal), try b.strtabString("int_ops"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const x = wip.arg(0);
    const y = wip.arg(1);
    const out = wip.arg(4);
    // The `nuw nsw` tags: `inst_binary_nuw_nsw`.
    const tags = [_]Builder.Function.Instruction.Tag{
        .add,         .@"add nsw",   .@"add nuw",
        .sub,         .@"sub nsw",   .@"sub nuw",
        .mul,         .@"mul nsw",   .@"mul nuw",
        .sdiv,        .@"sdiv exact", .udiv,
        .@"udiv exact", .srem,       .urem,
        .shl,         .@"shl nsw",   .@"shl nuw",
        .lshr,        .@"lshr exact", .ashr,
        .@"ashr exact", .@"and",     .@"or",
        .xor,
    };
    for (tags) |tag| {
        const r = try wip.bin(tag, x, y, "r");
        _ = try wip.store(.normal, r, out, .default);
    }
    const vr = try wip.bin(.@"add nsw", wip.arg(2), wip.arg(3), "vr");
    const vs = try wip.bin(.xor, vr, wip.arg(3), "vs");
    _ = try wip.store(.normal, vs, out, .default);
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

/// The `nuw nsw` tags of `add`, `sub`, `mul` and `shl`, on scalars and
/// vectors. gleamx fix: upstream's `bin` rejected them.
pub fn inst_binary_nuw_nsw(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_binary_nuw_nsw");
    errdefer b.deinit();
    const v4 = try b.vectorType(.normal, 4, .i32);
    const f = try b.addFunction(try b.fnType(.void, &.{ .i32, .i32, v4, .ptr }, .normal), try b.strtabString("nuw_nsw_ops"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const out = wip.arg(3);
    const tags = [_]Builder.Function.Instruction.Tag{ .@"add nuw nsw", .@"sub nuw nsw", .@"mul nuw nsw", .@"shl nuw nsw" };
    for (tags) |tag| {
        _ = try wip.store(.normal, try wip.bin(tag, wip.arg(0), wip.arg(1), "r"), out, .default);
    }
    const vr = try wip.bin(.@"add nuw nsw", wip.arg(2), wip.arg(2), "vr");
    _ = try wip.store(.normal, vr, out, .default);
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

/// Every floating-point binary operator, plain and `fast`.
pub fn inst_binary_float(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_binary_float");
    errdefer b.deinit();
    const v2 = try b.vectorType(.normal, 2, .double);
    const f = try b.addFunction(try b.fnType(.void, &.{ .double, .double, v2, .ptr }, .normal), try b.strtabString("float_ops"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const x = wip.arg(0);
    const y = wip.arg(1);
    const out = wip.arg(3);
    const tags = [_]Builder.Function.Instruction.Tag{
        .fadd, .@"fadd fast", .fsub, .@"fsub fast",
        .fmul, .@"fmul fast", .fdiv, .@"fdiv fast",
        .frem, .@"frem fast",
    };
    for (tags) |tag| {
        const r = try wip.bin(tag, x, y, "r");
        _ = try wip.store(.normal, r, out, .default);
    }
    const vr = try wip.bin(.@"fmul fast", wip.arg(2), wip.arg(2), "vr");
    _ = try wip.store(.normal, vr, out, .default);
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

/// `fneg` (plain and fast), `not` and `neg`.
pub fn inst_unary(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_unary");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.void, &.{ .float, .i64, .ptr }, .normal), try b.strtabString("unary_ops"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const out = wip.arg(2);
    _ = try wip.store(.normal, try wip.un(.fneg, wip.arg(0), "fneg"), out, .default);
    _ = try wip.store(.normal, try wip.un(.@"fneg fast", wip.arg(0), "fneg_fast"), out, .default);
    _ = try wip.store(.normal, try wip.not(wip.arg(1), "not"), out, .default);
    _ = try wip.store(.normal, try wip.neg(wip.arg(1), "neg"), out, .default);
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

/// Every `icmp` predicate on integers, plus pointer and vector compares.
pub fn inst_icmp(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_icmp");
    errdefer b.deinit();
    const v4 = try b.vectorType(.normal, 4, .i16);
    const f = try b.addFunction(try b.fnType(.void, &.{ .i32, .i32, .ptr, v4, .ptr }, .normal), try b.strtabString("icmps"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const out = wip.arg(4);
    const conds = [_]Builder.IntegerCondition{ .eq, .ne, .ugt, .uge, .ult, .ule, .sgt, .sge, .slt, .sle };
    for (conds) |cond| {
        _ = try wip.store(.normal, try wip.icmp(cond, wip.arg(0), wip.arg(1), "c"), out, .default);
    }
    _ = try wip.store(.normal, try wip.icmp(.eq, wip.arg(2), try b.nullValue(.ptr), "is_null"), out, .default);
    _ = try wip.store(.normal, try wip.icmp(.slt, wip.arg(3), try b.zeroInitValue(v4), "neg_lanes"), out, .default);
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

/// Every `fcmp` predicate, plain and `fast`, plus a vector compare.
pub fn inst_fcmp(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_fcmp");
    errdefer b.deinit();
    const v2 = try b.vectorType(.normal, 2, .float);
    const f = try b.addFunction(try b.fnType(.void, &.{ .double, .double, v2, .ptr }, .normal), try b.strtabString("fcmps"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const out = wip.arg(3);
    const conds = [_]Builder.FloatCondition{ .oeq, .ogt, .oge, .olt, .ole, .one, .ord, .uno, .ueq, .ugt, .uge, .ult, .ule, .une };
    for (conds) |cond| {
        _ = try wip.store(.normal, try wip.fcmp(.normal, cond, wip.arg(0), wip.arg(1), "c"), out, .default);
    }
    for (conds) |cond| {
        _ = try wip.store(.normal, try wip.fcmp(.fast, cond, wip.arg(0), wip.arg(1), "cf"), out, .default);
    }
    _ = try wip.store(.normal, try wip.fcmp(.normal, .olt, wip.arg(2), wip.arg(2), "vc"), out, .default);
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

/// `fcmp false` and `fcmp true` (predicates 0 and 15), plain and `fast`, on
/// scalars and vectors. gleamx fix: no upstream `FloatCondition` reached them.
pub fn inst_fcmp_false_true(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_fcmp_false_true");
    errdefer b.deinit();
    const v2 = try b.vectorType(.normal, 2, .float);
    const f = try b.addFunction(try b.fnType(.void, &.{ .double, .double, v2, .ptr }, .normal), try b.strtabString("fcmp_constant"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const out = wip.arg(3);
    for ([_]Builder.FloatCondition{ .@"false", .@"true" }) |cond| {
        _ = try wip.store(.normal, try wip.fcmp(.normal, cond, wip.arg(0), wip.arg(1), "c"), out, .default);
        _ = try wip.store(.normal, try wip.fcmp(.fast, cond, wip.arg(0), wip.arg(1), "cf"), out, .default);
        _ = try wip.store(.normal, try wip.fcmp(.normal, cond, wip.arg(2), wip.arg(2), "vc"), out, .default);
    }
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

/// `freeze` on an integer, a float, a pointer, a vector, an aggregate and a
/// constant, and on a value defined later in layout order (in unreachable
/// blocks), whose bitcode record then also holds the operand type.
/// gleamx fix: upstream had no `freeze`.
pub fn inst_freeze(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_freeze");
    errdefer b.deinit();
    const v4 = try b.vectorType(.normal, 4, .i32);
    const s_ty = try b.structType(.normal, &.{ .i32, .double });
    const f = try b.addFunction(try b.fnType(.i32, &.{ .i32, .double, .ptr, v4, s_ty }, .normal), try b.strtabString("freezes"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const out = wip.arg(2);
    const i = try wip.freeze(wip.arg(0), "i");
    _ = try wip.store(.normal, try wip.freeze(wip.arg(1), "d"), out, .default);
    _ = try wip.store(.normal, try wip.freeze(wip.arg(2), "p"), out, .default);
    _ = try wip.store(.normal, try wip.freeze(wip.arg(3), "v"), out, .default);
    _ = try wip.store(.normal, try wip.freeze(wip.arg(4), "s"), out, .default);
    const u = try wip.freeze(try b.undefValue(.i32), "u");
    _ = try wip.ret(try wip.bin(.add, i, u, "sum"));

    // Unreachable: `uses` (laid out first) freezes `later`'s value.
    const uses = try wip.block(1, "uses");
    const later = try wip.block(1, "later");
    wip.cursor = .{ .block = later };
    const y = try wip.bin(.add, wip.arg(0), try b.intValue(.i32, 1), "y");
    _ = try wip.br(uses);
    wip.cursor = .{ .block = uses };
    const fy = try wip.freeze(y, "fy");
    _ = try wip.store(.normal, fy, out, .default);
    _ = try wip.br(later);
    try wip.finish();
    return b;
}

/// Forward references (operands laid out after their use) in the arithmetic
/// instructions: every binary, cast, compare, `fneg` and `select` record
/// variant. The uses are in an unreachable block laid out before the
/// unreachable block that defines their operands. LLVM 22 writes an operand
/// with `pushValueAndType`, which adds the type of a forward reference, or
/// with `pushValue`, which never does (a binary's or compare's right operand,
/// a select's false value). gleamx fix: the records lacked the types.
pub fn inst_forward_ref_arith(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_forward_ref_arith");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.void, &.{ .i32, .double, .i1 }, .normal), try b.strtabString("arith"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    _ = try wip.retVoid();
    const uses = try wip.block(0, "uses");
    const defs = try wip.block(0, "defs");
    wip.cursor = .{ .block = defs };
    const x = try wip.bin(.add, wip.arg(0), try b.intValue(.i32, 1), "x");
    const d = try wip.bin(.fadd, wip.arg(1), try b.doubleValue(1.0), "d");
    const c = try wip.icmp(.eq, wip.arg(0), try b.intValue(.i32, 0), "c");
    _ = try wip.@"unreachable"();
    wip.cursor = .{ .block = uses };
    _ = try wip.bin(.add, x, try b.intValue(.i32, 2), "add");
    _ = try wip.bin(.sub, wip.arg(0), x, "rhs_only");
    _ = try wip.bin(.@"udiv exact", x, try b.intValue(.i32, 3), "exact");
    _ = try wip.bin(.@"add nuw nsw", x, try b.intValue(.i32, 4), "nuw_nsw");
    _ = try wip.bin(.@"fmul fast", d, try b.doubleValue(2.0), "fast");
    _ = try wip.cast(.trunc, x, .i8, "trunc");
    _ = try wip.cast(.@"trunc nuw", x, .i8, "trunc_nuw");
    _ = try wip.cast(.sitofp, x, .float, "sitofp");
    _ = try wip.icmp(.slt, x, try b.intValue(.i32, 5), "icmp");
    _ = try wip.icmp(.ne, wip.arg(0), x, "icmp_rhs_only");
    _ = try wip.fcmp(.fast, .olt, d, try b.doubleValue(0.0), "fcmp_fast");
    _ = try wip.un(.fneg, d, "fneg");
    _ = try wip.un(.@"fneg fast", d, "fneg_fast");
    _ = try wip.select(.normal, c, x, try b.intValue(.i32, 0), "select");
    _ = try wip.select(.normal, wip.arg(2), wip.arg(0), x, "select_false_only");
    _ = try wip.select(.fast, wip.arg(2), d, wip.arg(1), "select_fast");
    _ = try wip.@"unreachable"();
    try wip.finish();
    return b;
}

/// Forward references, as in `inst_forward_ref_arith`, in the vector and
/// aggregate instructions and `getelementptr` (base and indices). The
/// `insertelement` element and the `shufflevector` right operand are
/// `pushValue` operands.
pub fn inst_forward_ref_aggregate(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_forward_ref_aggregate");
    errdefer b.deinit();
    const v4 = try b.vectorType(.normal, 4, .i32);
    const s_ty = try b.structType(.normal, &.{ .i32, .double });
    const f = try b.addFunction(try b.fnType(.void, &.{ v4, s_ty, .ptr, .i64 }, .normal), try b.strtabString("aggregates"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    _ = try wip.retVoid();
    const uses = try wip.block(0, "uses");
    const defs = try wip.block(0, "defs");
    wip.cursor = .{ .block = defs };
    const v = try wip.bin(.add, wip.arg(0), wip.arg(0), "v");
    const agg = try wip.insertValue(wip.arg(1), try b.intValue(.i32, 1), &.{0}, "agg");
    const first = try wip.extractValue(wip.arg(1), &.{0}, "first");
    const elem = try wip.bin(.add, first, try b.intValue(.i32, 1), "elem");
    const idx = try wip.bin(.add, wip.arg(3), try b.intValue(.i64, 1), "idx");
    const p = try wip.gep(.normal, .i8, wip.arg(2), &.{try b.intValue(.i64, 8)}, "p");
    _ = try wip.@"unreachable"();
    wip.cursor = .{ .block = uses };
    _ = try wip.extractValue(agg, &.{1}, "extractvalue");
    _ = try wip.insertValue(agg, elem, &.{0}, "insertvalue");
    _ = try wip.insertValue(wip.arg(1), elem, &.{0}, "insertvalue_elem");
    _ = try wip.extractElement(v, idx, "extractelement");
    _ = try wip.extractElement(wip.arg(0), idx, "extractelement_index");
    _ = try wip.insertElement(v, elem, idx, "insertelement");
    _ = try wip.insertElement(wip.arg(0), elem, try b.intValue(.i64, 0), "insertelement_elem");
    const mask = try b.vectorValue(v4, &.{
        try b.intConst(.i32, 0), try b.intConst(.i32, 4), try b.intConst(.i32, 1), try b.intConst(.i32, 5),
    });
    _ = try wip.shuffleVector(v, wip.arg(0), mask, "shufflevector");
    _ = try wip.shuffleVector(wip.arg(0), v, mask, "shufflevector_rhs");
    _ = try wip.gep(.inbounds, .i32, p, &.{idx}, "gep");
    _ = try wip.gep(.normal, s_ty, wip.arg(2), &.{ idx, try b.intValue(.i32, 1) }, "gep_index");
    _ = try wip.@"unreachable"();
    try wip.finish();
    return b;
}

/// Forward references, as in `inst_forward_ref_arith`, in the memory
/// instructions: plain and atomic `load` and `store`, `atomicrmw`, `cmpxchg`
/// (whose new value is a `pushValue` operand) and an `alloca` size (an
/// absolute value id, so never typed).
pub fn inst_forward_ref_memory(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_forward_ref_memory");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.void, &.{ .ptr, .i32 }, .normal), try b.strtabString("memory"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    _ = try wip.retVoid();
    const uses = try wip.block(0, "uses");
    const defs = try wip.block(0, "defs");
    wip.cursor = .{ .block = defs };
    const p = try wip.gep(.normal, .i8, wip.arg(0), &.{try b.intValue(.i64, 4)}, "p");
    const v = try wip.bin(.add, wip.arg(1), try b.intValue(.i32, 1), "v");
    _ = try wip.@"unreachable"();
    wip.cursor = .{ .block = uses };
    _ = try wip.load(.normal, .i32, p, .default, "load");
    _ = try wip.loadAtomic(.@"volatile", .i32, p, .singlethread, .acquire, .fromByteUnits(4), "load_atomic");
    _ = try wip.store(.normal, v, wip.arg(0), .default);
    _ = try wip.store(.normal, wip.arg(1), p, .default);
    _ = try wip.storeAtomic(.normal, v, p, .system, .release, .fromByteUnits(4));
    _ = try wip.atomicrmw(.normal, .add, p, v, .system, .seq_cst, .fromByteUnits(4), "rmw");
    _ = try wip.atomicrmw(.normal, .xchg, wip.arg(0), v, .system, .monotonic, .fromByteUnits(4), "rmw_val");
    _ = try wip.cmpxchg(.strong, .normal, p, v, v, .system, .seq_cst, .seq_cst, .fromByteUnits(4), "cmpxchg");
    _ = try wip.cmpxchg(.weak, .normal, wip.arg(0), wip.arg(1), v, .system, .acquire, .monotonic, .fromByteUnits(4), "cmpxchg_new");
    _ = try wip.alloca(.normal, .i64, v, .default, .default, "alloca");
    _ = try wip.@"unreachable"();
    try wip.finish();
    return b;
}

/// Forward references, as in `inst_forward_ref_arith`, in calls (the callee,
/// fixed arguments, which are `pushValue` operands, and variadic arguments),
/// `ret`, the `br`, `switch` and `indirectbr` operands (`pushValue`) and
/// `va_arg` (`pushValue`); and within one unreachable block, where moving the
/// cursor back puts uses before their definition. The `store` there uses the
/// value defined right after it, whose id is the store's own (`ValID ==
/// InstID`, a forward reference).
pub fn inst_forward_ref_control(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_forward_ref_control");
    errdefer b.deinit();
    const int_fn = try b.fnType(.i32, &.{.i32}, .normal);
    const float_fn = try b.fnType(.double, &.{.double}, .normal);
    const callee = try b.addFunction(int_fn, try b.strtabString("callee"), .default);
    const fcallee = try b.addFunction(float_fn, try b.strtabString("fcallee"), .default);
    const vararg_ty = try b.fnType(.i32, &.{.ptr}, .vararg);
    const printf = try b.addFunction(vararg_ty, try b.strtabString("printf"), .default);

    const f = try b.addFunction(try b.fnType(.i32, &.{ .i32, .ptr }, .normal), try b.strtabString("calls"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    _ = try wip.ret(wip.arg(0));
    const uses = try wip.block(1, "uses");
    const defs = try wip.block(0, "defs");
    wip.cursor = .{ .block = defs };
    const x = try wip.bin(.add, wip.arg(0), try b.intValue(.i32, 1), "x");
    const fp = try wip.load(.normal, .ptr, wip.arg(1), .default, "fp");
    const d = try wip.cast(.sitofp, wip.arg(0), .double, "d");
    const list = try wip.alloca(.normal, .ptr, .none, .default, .default, "list");
    _ = try wip.br(uses);
    wip.cursor = .{ .block = uses };
    _ = try wip.call(.normal, .ccc, .none, int_fn, callee.toValue(&b), &.{x}, "fixed_arg");
    _ = try wip.call(.normal, .ccc, .none, int_fn, fp, &.{wip.arg(0)}, "callee");
    _ = try wip.call(.tail_fast, .ccc, .none, float_fn, fp, &.{d}, "callee_fast");
    _ = try wip.call(.fast, .ccc, .none, float_fn, fcallee.toValue(&b), &.{d}, "fixed_arg_fast");
    _ = try wip.call(.normal, .ccc, .none, vararg_ty, printf.toValue(&b), &.{ wip.arg(1), x, d }, "varargs");
    _ = try wip.vaArg(list, .i32, "va_arg");
    _ = try wip.ret(x);
    try wip.finish();

    const g = try b.addFunction(try b.fnType(.void, &.{ .i32, .i1 }, .normal), try b.strtabString("terminators"), .default);
    var wip_g = try Builder.WipFunction.init(&b, .{ .function = g, .strip = false });
    defer wip_g.deinit();
    wip_g.cursor = .{ .block = try wip_g.block(0, "entry") };
    _ = try wip_g.retVoid();
    const cond_br = try wip_g.block(0, "cond_br");
    const switch_block = try wip_g.block(1, "switch");
    const indirect = try wip_g.block(2, "indirect");
    const defs_g = try wip_g.block(2, "defs");
    wip_g.cursor = .{ .block = defs_g };
    const y = try wip_g.bin(.add, wip_g.arg(0), try b.intValue(.i32, 1), "y");
    const c = try wip_g.icmp(.eq, y, try b.intValue(.i32, 0), "c");
    const addr = try wip_g.select(
        .normal,
        wip_g.arg(1),
        try b.blockAddrValue(g, @fromBackingInt(4)),
        try b.nullValue(.ptr),
        "addr",
    );
    _ = try wip_g.retVoid();
    wip_g.cursor = .{ .block = cond_br };
    _ = try wip_g.brCond(c, switch_block, indirect, .none);
    wip_g.cursor = .{ .block = switch_block };
    var sw = try wip_g.@"switch"(y, indirect, 1, .none);
    try sw.addCase(try b.intConst(.i32, 0), defs_g, &wip_g);
    sw.finish(&wip_g);
    wip_g.cursor = .{ .block = indirect };
    _ = try wip_g.indirectbr(addr, &.{defs_g});
    try wip_g.finish();

    const h = try b.addFunction(try b.fnType(.i32, &.{ .i32, .ptr }, .normal), try b.strtabString("same_block"), .default);
    var wip_h = try Builder.WipFunction.init(&b, .{ .function = h, .strip = false });
    defer wip_h.deinit();
    wip_h.cursor = .{ .block = try wip_h.block(0, "entry") };
    _ = try wip_h.ret(wip_h.arg(0));
    wip_h.cursor = .{ .block = try wip_h.block(0, "backwards") };
    const z = try wip_h.bin(.add, wip_h.arg(0), try b.intValue(.i32, 1), "z");
    _ = try wip_h.ret(z);
    wip_h.cursor.instruction = 0;
    _ = try wip_h.bin(.mul, z, try b.intValue(.i32, 2), "before");
    _ = try wip_h.store(.normal, z, wip_h.arg(1), .default);
    try wip_h.finish();
    return b;
}

/// Every cast instruction via `cast`.
pub fn inst_cast(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_cast");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.void, &.{ .i32, .double, .ptr, .ptr }, .normal), try b.strtabString("casts"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const i = wip.arg(0);
    const d = wip.arg(1);
    const p = wip.arg(2);
    const out = wip.arg(3);
    _ = try wip.store(.normal, try wip.cast(.trunc, i, .i8, "trunc"), out, .default);
    _ = try wip.store(.normal, try wip.cast(.@"trunc nuw", i, .i8, "trunc_nuw"), out, .default);
    _ = try wip.store(.normal, try wip.cast(.@"trunc nsw", i, .i8, "trunc_nsw"), out, .default);
    _ = try wip.store(.normal, try wip.cast(.@"trunc nuw nsw", i, .i8, "trunc_nuw_nsw"), out, .default);
    _ = try wip.store(.normal, try wip.cast(.zext, i, .i64, "zext"), out, .default);
    _ = try wip.store(.normal, try wip.cast(.sext, i, .i64, "sext"), out, .default);
    _ = try wip.store(.normal, try wip.cast(.fptrunc, d, .float, "fptrunc"), out, .default);
    _ = try wip.store(.normal, try wip.cast(.fpext, d, .fp128, "fpext"), out, .default);
    _ = try wip.store(.normal, try wip.cast(.fptoui, d, .i32, "fptoui"), out, .default);
    _ = try wip.store(.normal, try wip.cast(.fptosi, d, .i32, "fptosi"), out, .default);
    _ = try wip.store(.normal, try wip.cast(.uitofp, i, .float, "uitofp"), out, .default);
    _ = try wip.store(.normal, try wip.cast(.sitofp, i, .float, "sitofp"), out, .default);
    _ = try wip.store(.normal, try wip.cast(.ptrtoint, p, .i64, "ptrtoint"), out, .default);
    _ = try wip.store(.normal, try wip.cast(.inttoptr, i, .ptr, "inttoptr"), out, .default);
    _ = try wip.store(.normal, try wip.cast(.bitcast, d, .i64, "bitcast"), out, .default);
    _ = try wip.store(.normal, try wip.cast(.addrspacecast, p, try b.ptrType(@fromBackingInt(1)), "addrspacecast"), out, .default);
    _ = try wip.store(.normal, try wip.cast(.bitcast, i, .i32, "bitcast_same"), out, .default);
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

/// `conv` with every signedness combination it accepts.
pub fn inst_conv(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_conv");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.void, &.{ .i32, .float, .ptr, .ptr }, .normal), try b.strtabString("convs"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const i = wip.arg(0);
    const fl = wip.arg(1);
    const p = wip.arg(2);
    const out = wip.arg(3);
    _ = try wip.store(.normal, try wip.conv(.unsigned, i, .unneeded, .i64, "zext"), out, .default);
    _ = try wip.store(.normal, try wip.conv(.signed, i, .unneeded, .i64, "sext"), out, .default);
    _ = try wip.store(.normal, try wip.conv(.unneeded, i, .unneeded, .i8, "trunc"), out, .default);
    _ = try wip.store(.normal, try wip.conv(.unsigned, i, .unsigned, .i8, "trunc_nuw"), out, .default);
    _ = try wip.store(.normal, try wip.conv(.signed, i, .signed, .i8, "trunc_nsw"), out, .default);
    _ = try wip.store(.normal, try wip.conv(.unsigned, i, .signed, .i8, "trunc_nuw_nsw"), out, .default);
    _ = try wip.store(.normal, try wip.conv(.unneeded, i, .signed, .i8, "trunc_nsw_unneeded"), out, .default);
    _ = try wip.store(.normal, try wip.conv(.unsigned, i, .unneeded, .double, "uitofp"), out, .default);
    _ = try wip.store(.normal, try wip.conv(.signed, i, .unneeded, .double, "sitofp"), out, .default);
    _ = try wip.store(.normal, try wip.conv(.unneeded, fl, .unsigned, .i16, "fptoui"), out, .default);
    _ = try wip.store(.normal, try wip.conv(.unneeded, fl, .signed, .i16, "fptosi"), out, .default);
    _ = try wip.store(.normal, try wip.conv(.unneeded, fl, .unneeded, .double, "fpext"), out, .default);
    _ = try wip.store(.normal, try wip.conv(.unneeded, fl, .unneeded, .half, "fptrunc"), out, .default);
    _ = try wip.store(.normal, try wip.conv(.unneeded, p, .unneeded, .i64, "ptrtoint"), out, .default);
    _ = try wip.store(.normal, try wip.conv(.unneeded, i, .unneeded, .ptr, "inttoptr"), out, .default);
    _ = try wip.store(.normal, try wip.conv(.unneeded, p, .unneeded, try b.ptrType(@fromBackingInt(3)), "addrspacecast"), out, .default);
    _ = try wip.store(.normal, try wip.conv(.signed, i, .signed, .i32, "same"), out, .default);
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

/// `alloca`: plain, `inalloca`, with an element count, with alignment.
pub fn inst_alloca(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_alloca");
    errdefer b.deinit();
    const callee = try b.addFunction(try b.fnType(.void, &.{.ptr}, .normal), try b.strtabString("takes_inalloca"), .default);
    var callee_attrs = [_]Builder.Attribute.Index{try b.attr(.{ .inalloca = .i64 })};
    callee.setAttributes(try b.fnAttrs(&.{ .none, .none, try b.attrs(&callee_attrs) }), &b);
    const f = try b.addFunction(try b.fnType(.void, &.{.i32}, .normal), try b.strtabString("allocas"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const plain = try wip.alloca(.normal, .i32, .none, .default, .default, "plain");
    const aligned = try wip.alloca(.normal, .i64, .none, .fromByteUnits(32), .default, "aligned");
    const counted = try wip.alloca(.normal, .i8, try b.intValue(.i32, 16), .fromByteUnits(1), .default, "counted");
    const dynamic = try wip.alloca(.normal, .double, wip.arg(0), .default, .default, "dynamic");
    const in_alloca = try wip.alloca(.inalloca, .i64, .none, .fromByteUnits(8), .default, "args");
    _ = try wip.store(.normal, try b.intValue(.i32, 0), plain, .default);
    _ = try wip.store(.normal, try b.intValue(.i64, 0), aligned, .default);
    _ = try wip.store(.normal, try b.intValue(.i8, 0), counted, .default);
    _ = try wip.store(.normal, try b.doubleValue(0.0), dynamic, .default);
    _ = try wip.call(.normal, .ccc, callee.ptrConst(&b).attributes, callee.typeOf(&b), callee.toValue(&b), &.{in_alloca}, "");
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

/// Roc's `allocaInEntry`: fixed allocations requested from later blocks are
/// placed, in reverse creation order, at the start of the entry block; and
/// an explicit `flushEntryAllocas` while the cursor is in the entry block.
pub fn inst_alloca_in_entry(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_alloca_in_entry");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.i32, &.{.i1}, .normal), try b.strtabString("entry_allocas"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    const entry = try wip.block(0, "entry");
    const then = try wip.block(1, "then");
    const join = try wip.block(2, "join");
    wip.cursor = .{ .block = entry };
    const first = try wip.allocaInEntry(.i32, .none, .fromByteUnits(4), .default, "first");
    _ = try wip.store(.normal, try b.intValue(.i32, 1), first, .default);
    try wip.flushEntryAllocas();
    const second = try wip.allocaInEntry(.i64, .none, .fromByteUnits(8), .default, "second");
    _ = try wip.brCond(wip.arg(0), then, join, .none);
    wip.cursor = .{ .block = then };
    const third = try wip.allocaInEntry(.i8, try b.intValue(.i32, 4), .default, .default, "third");
    _ = try wip.store(.normal, try b.intValue(.i8, 3), third, .default);
    _ = try wip.store(.normal, try b.intValue(.i64, 2), second, .default);
    _ = try wip.br(join);
    wip.cursor = .{ .block = join };
    const fourth = try wip.allocaInEntry(.i16, .none, .fromByteUnits(2), .default, "fourth");
    _ = try wip.store(.normal, try b.intValue(.i16, 4), fourth, .default);
    const r = try wip.load(.normal, .i32, first, .fromByteUnits(4), "r");
    _ = try wip.ret(r);
    try wip.finish();
    return b;
}

/// `load` and `store`: plain, volatile, with alignment.
pub fn inst_load_store(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_load_store");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.void, &.{ .ptr, .ptr }, .normal), try b.strtabString("memory"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const src = wip.arg(0);
    const dst = wip.arg(1);
    const a = try wip.load(.normal, .i32, src, .default, "a");
    const v = try wip.load(.@"volatile", .i64, src, .fromByteUnits(8), "v");
    const s = try wip.load(.normal, try b.structType(.normal, &.{ .i8, .double }), src, .fromByteUnits(16), "s");
    _ = try wip.store(.normal, a, dst, .default);
    _ = try wip.store(.@"volatile", v, dst, .fromByteUnits(8));
    _ = try wip.store(.normal, s, dst, .fromByteUnits(1));
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

/// Atomic `load` and `store` with every valid ordering and both sync scopes.
pub fn inst_atomic_load_store(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_atomic_load_store");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.void, &.{.ptr}, .normal), try b.strtabString("atomics"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const p = wip.arg(0);
    const load_orderings = [_]Builder.AtomicOrdering{ .unordered, .monotonic, .acquire, .seq_cst };
    for (load_orderings) |ordering| {
        _ = try wip.loadAtomic(.normal, .i32, p, .system, ordering, .fromByteUnits(4), "l");
        _ = try wip.loadAtomic(.normal, .i32, p, .singlethread, ordering, .fromByteUnits(4), "ls");
    }
    _ = try wip.loadAtomic(.@"volatile", .i64, p, .system, .seq_cst, .fromByteUnits(8), "lv");
    _ = try wip.loadAtomic(.normal, .i32, p, .system, .none, .fromByteUnits(4), "not_atomic");
    const store_orderings = [_]Builder.AtomicOrdering{ .unordered, .monotonic, .release, .seq_cst };
    for (store_orderings) |ordering| {
        _ = try wip.storeAtomic(.normal, try b.intValue(.i32, 1), p, .system, ordering, .fromByteUnits(4));
        _ = try wip.storeAtomic(.normal, try b.intValue(.i32, 2), p, .singlethread, ordering, .fromByteUnits(4));
    }
    _ = try wip.storeAtomic(.@"volatile", try b.intValue(.i64, 3), p, .system, .release, .fromByteUnits(8));
    _ = try wip.storeAtomic(.normal, try b.intValue(.i32, 4), p, .system, .none, .fromByteUnits(4));
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

/// `fence` with every valid ordering and both sync scopes.
pub fn inst_fence(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_fence");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("fences"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const orderings = [_]Builder.AtomicOrdering{ .acquire, .release, .acq_rel, .seq_cst };
    for (orderings) |ordering| {
        _ = try wip.fence(.system, ordering);
        _ = try wip.fence(.singlethread, ordering);
    }
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

/// `cmpxchg` strong and weak, volatile, every valid ordering pair, both
/// scopes, and extracting its results.
pub fn inst_cmpxchg(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_cmpxchg");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.i1, &.{ .ptr, .i32, .i32 }, .normal), try b.strtabString("cas"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const p = wip.arg(0);
    const cmp = wip.arg(1);
    const new = wip.arg(2);
    const successes = [_]Builder.AtomicOrdering{ .monotonic, .acquire, .release, .acq_rel, .seq_cst };
    const failures = [_]Builder.AtomicOrdering{ .monotonic, .acquire, .seq_cst };
    for (successes) |success| {
        for (failures) |failure| {
            _ = try wip.cmpxchg(.strong, .normal, p, cmp, new, .system, success, failure, .fromByteUnits(4), "cx");
        }
    }
    _ = try wip.cmpxchg(.weak, .normal, p, cmp, new, .system, .seq_cst, .monotonic, .fromByteUnits(4), "weak");
    _ = try wip.cmpxchg(.strong, .@"volatile", p, cmp, new, .singlethread, .acquire, .acquire, .fromByteUnits(8), "vol");
    const pair = try wip.cmpxchg(.weak, .@"volatile", p, try b.nullValue(.ptr), p, .singlethread, .acq_rel, .monotonic, .fromByteUnits(8), "ptr_cas");
    _ = try wip.extractValue(pair, &.{0}, "old");
    const ok = try wip.extractValue(pair, &.{1}, "ok");
    _ = try wip.ret(ok);
    try wip.finish();
    return b;
}

/// `atomicrmw` with every operation, ordering, volatility and scope.
pub fn inst_atomicrmw(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_atomicrmw");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.void, &.{ .ptr, .i32, .float }, .normal), try b.strtabString("rmw"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const p = wip.arg(0);
    const int_ops = [_]Builder.Function.Instruction.AtomicRmw.Operation{
        .xchg, .add, .sub, .@"and", .nand, .@"or", .xor, .max, .min, .umax, .umin,
    };
    for (int_ops) |op| {
        _ = try wip.atomicrmw(.normal, op, p, wip.arg(1), .system, .seq_cst, .fromByteUnits(4), "i");
    }
    const float_ops = [_]Builder.Function.Instruction.AtomicRmw.Operation{ .xchg, .fadd, .fsub, .fmax, .fmin };
    for (float_ops) |op| {
        _ = try wip.atomicrmw(.normal, op, p, wip.arg(2), .system, .monotonic, .fromByteUnits(4), "f");
    }
    const orderings = [_]Builder.AtomicOrdering{ .monotonic, .acquire, .release, .acq_rel, .seq_cst };
    for (orderings) |ordering| {
        _ = try wip.atomicrmw(.normal, .add, p, wip.arg(1), .singlethread, ordering, .fromByteUnits(4), "o");
    }
    _ = try wip.atomicrmw(.@"volatile", .xchg, p, try b.nullValue(.ptr), .system, .acq_rel, .fromByteUnits(8), "vol");
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

/// `getelementptr`: plain, inbounds, `gepStruct`, and vector indices.
pub fn inst_gep(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_gep");
    errdefer b.deinit();
    const s_ty = try b.structType(.normal, &.{ .i8, .i64, try b.arrayType(4, .i32) });
    const v2 = try b.vectorType(.normal, 2, .i64);
    const f = try b.addFunction(try b.fnType(.void, &.{ .ptr, .i64, v2, .ptr }, .normal), try b.strtabString("geps"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const base = wip.arg(0);
    const out = wip.arg(3);
    _ = try wip.store(.normal, try wip.gep(.normal, .i8, base, &.{wip.arg(1)}, "byte"), out, .default);
    _ = try wip.store(.normal, try wip.gep(.inbounds, s_ty, base, &.{
        try b.intValue(.i64, 0),
        try b.intValue(.i32, 2),
        wip.arg(1),
    }, "elem"), out, .default);
    _ = try wip.store(.normal, try wip.gepStruct(s_ty, base, 1, "field"), out, .default);
    _ = try wip.store(.normal, try wip.gep(.inbounds, .i32, base, &.{wip.arg(2)}, "lanes"), out, .default);
    _ = try wip.store(.normal, try wip.gep(.normal, .i8, base, &.{}, "no_indices"), out, .default);
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

/// Vector operations: `extractelement`, `insertelement`, `shufflevector`
/// (Roc's interned result type with a different mask length) and
/// `splatVector`.
pub fn inst_vector(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_vector");
    errdefer b.deinit();
    const v4 = try b.vectorType(.normal, 4, .float);
    const f = try b.addFunction(try b.fnType(.void, &.{ v4, v4, .float, .i32, .ptr }, .normal), try b.strtabString("vectors"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const out = wip.arg(4);
    const elem = try wip.extractElement(wip.arg(0), wip.arg(3), "elem");
    const elem_const = try wip.extractElement(wip.arg(0), try b.intValue(.i64, 2), "elem2");
    _ = try wip.store(.normal, elem, out, .default);
    _ = try wip.store(.normal, elem_const, out, .default);
    const inserted = try wip.insertElement(wip.arg(0), wip.arg(2), try b.intValue(.i32, 1), "inserted");
    _ = try wip.store(.normal, inserted, out, .default);
    const mask8 = try b.vectorValue(try b.vectorType(.normal, 8, .i32), &.{
        try b.intConst(.i32, 0), try b.intConst(.i32, 4), try b.intConst(.i32, 1), try b.intConst(.i32, 5),
        try b.intConst(.i32, 2), try b.intConst(.i32, 6), try b.intConst(.i32, 3), try b.intConst(.i32, 7),
    });
    const interleaved = try wip.shuffleVector(wip.arg(0), wip.arg(1), mask8, "interleaved");
    _ = try wip.store(.normal, interleaved, out, .default);
    const mask2 = try b.vectorValue(try b.vectorType(.normal, 2, .i32), &.{ try b.intConst(.i32, 3), try b.poisonConst(.i32) });
    const narrowed = try wip.shuffleVector(wip.arg(0), try b.poisonValue(v4), mask2, "narrowed");
    _ = try wip.store(.normal, narrowed, out, .default);
    const splat = try wip.splatVector(try b.vectorType(.normal, 3, .float), wip.arg(2), "splat");
    _ = try wip.store(.normal, splat, out, .default);
    const splat_const = try wip.splatVector(v4, try b.floatValue(1.0), "splat_const");
    _ = try wip.store(.normal, splat_const, out, .default);
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

/// Aggregate operations: `extractvalue`, `insertvalue` (nested indices) and
/// `buildAggregate` for structs and arrays.
pub fn inst_aggregate(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_aggregate");
    errdefer b.deinit();
    const inner = try b.structType(.normal, &.{ .i32, .i8 });
    const outer = try b.structType(.normal, &.{ inner, try b.arrayType(2, .double) });
    const f = try b.addFunction(try b.fnType(outer, &.{ outer, .i32, .double }, .normal), try b.strtabString("aggregates"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const nested = try wip.extractValue(wip.arg(0), &.{ 0, 1 }, "nested");
    const arr_elem = try wip.extractValue(wip.arg(0), &.{ 1, 0 }, "arr_elem");
    const updated = try wip.insertValue(wip.arg(0), wip.arg(1), &.{ 0, 0 }, "updated");
    const updated2 = try wip.insertValue(updated, arr_elem, &.{ 1, 1 }, "updated2");
    const built_inner = try wip.buildAggregate(inner, &.{ wip.arg(1), nested }, "built_inner");
    const built_array = try wip.buildAggregate(try b.arrayType(2, .double), &.{ wip.arg(2), arr_elem }, "built_array");
    const built = try wip.buildAggregate(outer, &.{ built_inner, built_array }, "built");
    const all_const = try wip.buildAggregate(inner, &.{ try b.intValue(.i32, 1), try b.intValue(.i8, 2) }, "all_const");
    _ = all_const;
    const merged = try wip.insertValue(updated2, try wip.extractValue(built, &.{0}, "first"), &.{0}, "merged");
    _ = try wip.ret(merged);
    try wip.finish();
    return b;
}

/// `phi` with several incoming edges, including a constant.
pub fn inst_phi(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_phi");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.double, &.{ .i1, .i32, .double }, .normal), try b.strtabString("phis"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    const entry = try wip.block(0, "entry");
    const then = try wip.block(1, "then");
    const join = try wip.block(2, "join");
    wip.cursor = .{ .block = entry };
    _ = try wip.brCond(wip.arg(0), then, join, .none);
    wip.cursor = .{ .block = then };
    const doubled = try wip.bin(.fadd, wip.arg(2), wip.arg(2), "doubled");
    const plus_one = try wip.bin(.add, wip.arg(1), try b.intValue(.i32, 1), "plus_one");
    _ = try wip.br(join);
    wip.cursor = .{ .block = join };
    const int_phi = try wip.phi(.i32, "int_phi");
    int_phi.finish(&.{ try b.intValue(.i32, 0), plus_one }, &.{ entry, then }, &wip);
    const float_phi = try wip.phi(.double, "float_phi");
    float_phi.finish(&.{ wip.arg(2), doubled }, &.{ entry, then }, &wip);
    const as_float = try wip.cast(.sitofp, int_phi.toValue(), .double, "as_float");
    const sum = try wip.bin(.@"fadd fast", float_phi.toValue(), as_float, "sum");
    _ = try wip.ret(sum);
    try wip.finish();
    return b;
}

/// `phi fast`. gleamx fix: the bitcode phi record always carried empty
/// fast-math flags, so the `fast` flags were lost.
pub fn inst_phi_fast(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_phi_fast");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.double, &.{ .i1, .double }, .normal), try b.strtabString("fast_phi"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    const entry = try wip.block(0, "entry");
    const then = try wip.block(1, "then");
    const join = try wip.block(2, "join");
    wip.cursor = .{ .block = entry };
    _ = try wip.brCond(wip.arg(0), then, join, .none);
    wip.cursor = .{ .block = then };
    const doubled = try wip.bin(.@"fadd fast", wip.arg(1), wip.arg(1), "doubled");
    _ = try wip.br(join);
    wip.cursor = .{ .block = join };
    const merged = try wip.phiFast(.double, "merged");
    merged.finish(&.{ wip.arg(1), doubled }, &.{ entry, then }, &wip);
    _ = try wip.ret(merged.toValue());
    try wip.finish();
    return b;
}

/// A `phi` and an `openPhi` of `{ { i8 }, { i8 } }`, a struct that contains
/// the same struct type twice. gleamx fix: `Type.isSized` never removed a
/// struct from its `visited` set, so it called the second `{ i8 }` (and the
/// pair) unsized, and `phi` and `openPhi` asserted on this valid type.
pub fn inst_phi_repeated_struct(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_phi_repeated_struct");
    errdefer b.deinit();
    const inner = try b.structType(.normal, &.{.i8});
    const pair = try b.structType(.normal, &.{ inner, inner });
    const f = try b.addFunction(try b.fnType(pair, &.{ .i1, pair }, .normal), try b.strtabString("pick_pair"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    const entry = try wip.block(0, "entry");
    const swap = try wip.block(1, "swap");
    const join = try wip.block(2, "join");
    const loop = try wip.block(1, "loop");
    const exit = try wip.block(1, "exit");
    wip.cursor = .{ .block = entry };
    _ = try wip.brCond(wip.arg(0), swap, join, .none);
    wip.cursor = .{ .block = swap };
    const first = try wip.extractValue(wip.arg(1), &.{0}, "first");
    const second = try wip.extractValue(wip.arg(1), &.{1}, "second");
    const half = try wip.insertValue(wip.arg(1), second, &.{0}, "half");
    const swapped = try wip.insertValue(half, first, &.{1}, "swapped");
    _ = try wip.br(join);
    wip.cursor = .{ .block = join };
    const merged = try wip.phi(pair, "merged");
    merged.finish(&.{ wip.arg(1), swapped }, &.{ entry, swap }, &wip);
    _ = try wip.br(loop);
    wip.cursor = .{ .block = loop };
    const current = try wip.openPhi(pair, "current");
    _ = try wip.brCond(wip.arg(0), loop, exit, .none);
    try current.finishOpen(&.{ merged.toValue(), current.toValue() }, &.{ join, loop }, &wip);
    wip.cursor = .{ .block = exit };
    _ = try wip.ret(current.toValue());
    try wip.finish();
    return b;
}

/// Roc's open phis: `openPhi` in a block whose predecessors are not all
/// known yet, completed with `WipPhi.finishOpen` (including a self edge).
pub fn inst_open_phi(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_open_phi");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.i32, &.{.i32}, .normal), try b.strtabString("count_down"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    const entry = try wip.block(0, "entry");
    const loop = try wip.block(0, "loop");
    const exit = try wip.block(1, "exit");
    wip.cursor = .{ .block = entry };
    _ = try wip.br(loop);
    wip.cursor = .{ .block = loop };
    const counter = try wip.openPhi(.i32, "counter");
    const acc = try wip.openPhi(.i32, "acc");
    const next = try wip.bin(.sub, counter.toValue(), try b.intValue(.i32, 1), "next");
    const acc_next = try wip.bin(.add, acc.toValue(), counter.toValue(), "acc_next");
    const done = try wip.icmp(.eq, next, try b.intValue(.i32, 0), "done");
    _ = try wip.brCond(done, exit, loop, .none);
    try counter.finishOpen(&.{ wip.arg(0), next }, &.{ entry, loop }, &wip);
    try acc.finishOpen(&.{ try b.intValue(.i32, 0), acc_next }, &.{ entry, loop }, &wip);
    wip.cursor = .{ .block = exit };
    _ = try wip.ret(acc_next);
    try wip.finish();
    return b;
}

/// A phi that names itself on its back edge (Roc's fix for the zero
/// relative offset in the bitcode phi record).
pub fn inst_phi_self_reference(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_phi_self_reference");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.i32, &.{ .i32, .i1 }, .normal), try b.strtabString("self_phi"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    const entry = try wip.block(0, "entry");
    const loop = try wip.block(2, "loop");
    const exit = try wip.block(1, "exit");
    wip.cursor = .{ .block = entry };
    _ = try wip.br(loop);
    wip.cursor = .{ .block = loop };
    const same = try wip.phi(.i32, "same");
    same.finish(&.{ wip.arg(0), same.toValue() }, &.{ entry, loop }, &wip);
    _ = try wip.brCond(wip.arg(1), loop, exit, .none);
    wip.cursor = .{ .block = exit };
    _ = try wip.ret(same.toValue());
    try wip.finish();
    return b;
}

/// `select`, plain and `fast`, on scalars and vectors.
pub fn inst_select(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_select");
    errdefer b.deinit();
    const v2 = try b.vectorType(.normal, 2, .i1);
    const vf = try b.vectorType(.normal, 2, .float);
    const f = try b.addFunction(try b.fnType(.void, &.{ .i1, v2, .i32, .float, vf, .ptr }, .normal), try b.strtabString("selects"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const out = wip.arg(5);
    _ = try wip.store(.normal, try wip.select(.normal, wip.arg(0), wip.arg(2), try b.intValue(.i32, 0), "s"), out, .default);
    _ = try wip.store(.normal, try wip.select(.fast, wip.arg(0), wip.arg(3), try b.floatValue(0.0), "sf"), out, .default);
    _ = try wip.store(.normal, try wip.select(.normal, wip.arg(1), wip.arg(4), try b.zeroInitValue(vf), "sv"), out, .default);
    _ = try wip.store(.normal, try wip.select(.fast, wip.arg(1), wip.arg(4), wip.arg(4), "svf"), out, .default);
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

/// Every `Call.Kind` (normal, fast, tail, musttail, notail, and their fast
/// variants), a non-default calling convention, an indirect call, a vararg
/// call and an unnamed (void) result.
pub fn inst_call(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_call");
    errdefer b.deinit();
    const int_fn = try b.fnType(.i32, &.{.i32}, .normal);
    const float_fn = try b.fnType(.double, &.{.double}, .normal);
    const callee = try b.addFunction(int_fn, try b.strtabString("callee"), .default);
    const fcallee = try b.addFunction(float_fn, try b.strtabString("fcallee"), .default);
    const fast_cc = try b.addFunction(int_fn, try b.strtabString("fast_callee"), .default);
    fast_cc.setCallConv(.fastcc, &b);
    const vararg_ty = try b.fnType(.i32, &.{.ptr}, .vararg);
    const printf = try b.addFunction(vararg_ty, try b.strtabString("printf"), .default);
    const void_fn = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("side_effect"), .default);

    const f = try b.addFunction(int_fn, try b.strtabString("calls"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const x = wip.arg(0);
    const r1 = try wip.call(.normal, .ccc, .none, int_fn, callee.toValue(&b), &.{x}, "normal");
    const r2 = try wip.call(.tail, .ccc, .none, int_fn, callee.toValue(&b), &.{r1}, "tail");
    const r3 = try wip.call(.notail, .ccc, .none, int_fn, callee.toValue(&b), &.{r2}, "notail");
    const d = try wip.cast(.sitofp, r3, .double, "d");
    const d1 = try wip.call(.fast, .ccc, .none, float_fn, fcallee.toValue(&b), &.{d}, "fast");
    const d2 = try wip.call(.tail_fast, .ccc, .none, float_fn, fcallee.toValue(&b), &.{d1}, "tail_fast");
    const d3 = try wip.call(.notail_fast, .ccc, .none, float_fn, fcallee.toValue(&b), &.{d2}, "notail_fast");
    const back = try wip.cast(.fptosi, d3, .i32, "back");
    const r4 = try wip.call(.normal, .fastcc, .none, int_fn, fast_cc.toValue(&b), &.{back}, "fastcc");
    const fmt = try b.addVariable(try b.strtabString("fmt"), try b.arrayType(4, .i8), .default);
    try fmt.setInitializer(try b.stringConst(try b.string("%d\n\x00")), &b);
    fmt.setMutability(.constant, &b);
    fmt.ptrConst(&b).global.setLinkage(.private, &b);
    _ = try wip.call(.normal, .ccc, .none, vararg_ty, printf.toValue(&b), &.{ fmt.toValue(&b), r4, d3 }, "printed");
    _ = try wip.call(.normal, .ccc, .none, try b.fnType(.void, &.{}, .normal), void_fn.toValue(&b), &.{}, "ignored_name");
    const r5 = try wip.call(.musttail, .ccc, .none, int_fn, callee.toValue(&b), &.{r4}, "musttail");
    _ = try wip.ret(r5);
    try wip.finish();

    const g = try b.addFunction(float_fn, try b.strtabString("musttail_fast_caller"), .default);
    var wip_g = try Builder.WipFunction.init(&b, .{ .function = g, .strip = false });
    defer wip_g.deinit();
    wip_g.cursor = .{ .block = try wip_g.block(0, "entry") };
    const m = try wip_g.call(.musttail_fast, .ccc, .none, float_fn, fcallee.toValue(&b), &.{wip_g.arg(0)}, "m");
    _ = try wip_g.ret(m);
    try wip_g.finish();
    return b;
}

/// `va_arg` in a vararg function, with `llvm.va_start`/`llvm.va_end`.
pub fn inst_va_arg(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_va_arg");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.i32, &.{.i32}, .vararg), try b.strtabString("sum_varargs"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const va_list_ty = try b.structType(.normal, &.{ .i32, .i32, .ptr, .ptr });
    const list = try wip.alloca(.normal, try b.arrayType(1, va_list_ty), .none, .fromByteUnits(16), .default, "list");
    _ = try wip.callIntrinsic(.normal, .none, .va_start, &.{.ptr}, &.{list}, "");
    const first = try wip.vaArg(list, .i32, "first");
    const second = try wip.vaArg(list, .double, "second");
    const as_int = try wip.cast(.fptosi, second, .i32, "as_int");
    const sum = try wip.bin(.add, first, as_int, "sum");
    _ = try wip.callIntrinsic(.normal, .none, .va_end, &.{.ptr}, &.{list}, "");
    _ = try wip.ret(sum);
    try wip.finish();
    return b;
}

/// Blocks created in an order that is not a reverse postorder, which Roc's
/// `layoutBlocksInReversePostorder` fixes up in `finish`, including an
/// unreachable block and a phi whose incoming blocks move.
pub fn inst_block_order(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_block_order");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.i32, &.{ .i1, .i32 }, .normal), try b.strtabString("reordered"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    const entry = try wip.block(0, "entry");
    const exit = try wip.block(2, "exit");
    const orphan = try wip.block(0, "orphan");
    const right = try wip.block(1, "right");
    const left = try wip.block(1, "left");
    wip.cursor = .{ .block = entry };
    _ = try wip.brCond(wip.arg(0), left, right, .none);
    wip.cursor = .{ .block = left };
    const l = try wip.bin(.add, wip.arg(1), try b.intValue(.i32, 1), "l");
    _ = try wip.br(exit);
    wip.cursor = .{ .block = right };
    const r = try wip.bin(.sub, wip.arg(1), try b.intValue(.i32, 1), "r");
    _ = try wip.br(exit);
    wip.cursor = .{ .block = orphan };
    _ = try wip.@"unreachable"();
    wip.cursor = .{ .block = exit };
    const merged = try wip.phi(.i32, "merged");
    merged.finish(&.{ l, r }, &.{ left, right }, &wip);
    _ = try wip.ret(merged.toValue());
    try wip.finish();
    return b;
}

/// Instructions with empty names (numbered values) next to named ones.
/// (Blocks with empty names are `inst_unnamed_blocks`.)
pub fn inst_unnamed_values(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_unnamed_values");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.i32, &.{ .i32, .i32 }, .normal), try b.strtabString("numbered"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    const entry = try wip.block(0, "entry");
    const next = try wip.block(1, "next");
    wip.cursor = .{ .block = entry };
    const a = try wip.bin(.add, wip.arg(0), wip.arg(1), "");
    const named = try wip.bin(.mul, a, a, "named");
    _ = try wip.br(next);
    wip.cursor = .{ .block = next };
    const c = try wip.bin(.sub, named, wip.arg(0), "");
    _ = try wip.ret(c);
    try wip.finish();
    return b;
}

/// Blocks with empty names (numbered labels) next to named ones in a
/// function that is not stripped, with numbered values in them. gleamx fix:
/// `toBitcode` unwrapped the missing name of an unnamed block in the value
/// symbol table.
pub fn inst_unnamed_blocks(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_unnamed_blocks");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.i32, &.{ .i1, .i32 }, .normal), try b.strtabString("unnamed_blocks"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    const entry = try wip.block(0, "entry");
    const unnamed_then = try wip.block(1, "");
    const named_else = try wip.block(1, "else");
    const unnamed_join = try wip.block(2, "");
    wip.cursor = .{ .block = entry };
    _ = try wip.brCond(wip.arg(0), unnamed_then, named_else, .none);
    wip.cursor = .{ .block = unnamed_then };
    const doubled = try wip.bin(.add, wip.arg(1), wip.arg(1), "");
    _ = try wip.br(unnamed_join);
    wip.cursor = .{ .block = named_else };
    const negated = try wip.bin(.sub, try b.intValue(.i32, 0), wip.arg(1), "negated");
    _ = try wip.br(unnamed_join);
    wip.cursor = .{ .block = unnamed_join };
    const merged = try wip.phi(.i32, "");
    merged.finish(&.{ doubled, negated }, &.{ unnamed_then, named_else }, &wip);
    _ = try wip.ret(merged.toValue());
    try wip.finish();
    return b;
}

/// Names of arguments and instructions, which the bitcode records in the
/// function's value symbol table (gleamx fix: the reference recorded only
/// block names, so LLVM read every other value as unnamed). Arguments are
/// named through `WipFunction.names`, which has no setter; the third stays
/// numbered. Instruction names repeat (uniqued as `x.1`), clash with a block
/// name, need quoting, are not ASCII, or are empty (numbered).
pub fn inst_value_names(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "inst_value_names");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.i32, &.{ .i32, .i32, .i32 }, .normal), try b.strtabString("value_names"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.names.items[0] = try b.string("lhs");
    wip.names.items[1] = try b.string("needs quoting");
    const entry = try wip.block(0, "entry");
    const exit = try wip.block(1, "x");
    wip.cursor = .{ .block = entry };
    const x = try wip.bin(.add, wip.arg(0), wip.arg(1), "x");
    const x_again = try wip.bin(.mul, x, x, "x");
    const unnamed = try wip.bin(.sub, x_again, wip.arg(2), "");
    const quoted = try wip.bin(.xor, unnamed, x, "with \"quotes\" and space");
    const non_ascii = try wip.bin(.@"and", quoted, wip.arg(0), "caf\xc3\xa9");
    _ = try wip.br(exit);
    wip.cursor = .{ .block = exit };
    _ = try wip.ret(non_ascii);
    try wip.finish();
    return b;
}
