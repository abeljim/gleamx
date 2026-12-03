//! Extra cases for toBitcode branches the oracle cases miss. Copied next to
//! the oracle cases by `run.sh diff`, so `common.zig` is the oracle's.

const std = @import("std");
const Allocator = std.mem.Allocator;
const Builder = @import("../reference/Builder.zig");
const common = @import("common.zig");

fn global(b: *Builder, name: []const u8, init: Builder.Constant) !void {
    const v = try b.addVariable(try b.strtabString(name), init.typeOf(b), .default);
    try v.setInitializer(init, b);
}

pub fn extra_float_consts(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "extra_float_consts");
    errdefer b.deinit();
    try global(&b, "h", try b.halfConst(@bitCast(@as(u16, 0x3c00))));
    try global(&b, "h_nan", try b.halfConst(@bitCast(@as(u16, 0x7e01))));
    try global(&b, "bf", try b.bfloatConst(1.5));
    try global(&b, "ppc", try b.ppc_fp128Const(.{ 1.0, 0x1p-60 }));
    try global(&b, "ppc_zero", try b.ppc_fp128Const(.{ 0.0, -0.0 }));
    const v = try b.vectorType(.normal, 4, .half);
    try global(&b, "splat_half", try b.splatConst(v, try b.halfConst(@bitCast(@as(u16, 0x4000)))));
    return b;
}

pub fn extra_insts(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "extra_insts");
    errdefer b.deinit();
    const f = try b.addFunction(
        try b.fnType(.void, &.{ .i32, .i32, .float, .float, .ptr }, .normal),
        try b.strtabString("extra"),
        .default,
    );
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    const entry = try wip.block(0, "entry");
    const left = try wip.block(1, "left");
    const right = try wip.block(1, "right");
    const join = try wip.block(2, "join");

    wip.cursor = .{ .block = entry };
    const w = try wip.bin(.@"add nsw", wip.arg(0), wip.arg(1), "w");
    const c1 = try wip.fcmp(.normal, .ord, wip.arg(2), wip.arg(3), "c1");
    _ = try wip.fcmp(.fast, .uno, wip.arg(2), wip.arg(3), "c3");
    const p = try wip.alloca(.inalloca, .i32, .none, .fromByteUnits(4), .default, "p");
    const q = try wip.alloca(.normal, .i64, try b.intValue(.i32, 3), .fromByteUnits(64), .default, "q");
    _ = try wip.store(.normal, w, p, .default);
    _ = try wip.store(.@"volatile", try b.intValue(.i64, -1), q, .fromByteUnits(8));
    _ = try wip.callIntrinsicAssumeCold();
    _ = try wip.brCond(c1, left, right, .none);

    wip.cursor = .{ .block = left };
    const fl = try wip.bin(.fadd, wip.arg(2), wip.arg(3), "fl");
    _ = try wip.br(join);

    wip.cursor = .{ .block = right };
    _ = try wip.br(join);

    wip.cursor = .{ .block = join };
    const phi = try wip.phiFast(.float, "phi");
    phi.finish(&.{ fl, wip.arg(3) }, &.{ left, right }, &wip);
    _ = try wip.store(.normal, phi.toValue(), wip.arg(4), .default);
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

pub fn extra_subprograms(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "extra_subprograms");
    errdefer b.deinit();
    const file = try b.debugFile(try b.metadataString("x.gleam"), try b.metadataString("/src"));
    const cu = try b.debugCompileUnit(file, try b.metadataString("gleam"), null, null, .{ .optimized = false });
    try b.addNamedMetadata(try b.string("llvm.dbg.cu"), &.{cu});
    const fn_ty = try b.debugSubroutineType(null);
    const names = [_][]const u8{ "a", "b", "c", "d" };
    const flags = [_]Builder.Metadata.Subprogram.DISPFlags{
        .{ .LocalToUnit = true },
        .{ .Optimized = true },
        .{ .Optimized = true, .LocalToUnit = true },
        .{ .Optimized = true, .LocalToUnit = true, .Definition = true },
    };
    for (names, flags) |name, sp_flags| {
        const f = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString(name), .default);
        const sp = try b.debugSubprogram(file, try b.metadataString(name), null, 1, 2, fn_ty, .{
            .di_flags = .{},
            .sp_flags = sp_flags,
        }, cu);
        f.setSubprogram(sp, &b);
    }
    var big: std.math.big.int.Managed = try .init(gpa);
    defer big.deinit();
    try big.set(@as(u64, std.math.maxInt(u64)));
    const e1 = try b.debugEnumerator(try b.metadataString("Max"), true, 64, big.toConst());
    try big.set(@as(i128, std.math.minInt(i128)));
    const e2 = try b.debugEnumerator(try b.metadataString("Min"), false, 128, big.toConst());
    try big.set(@as(u200, 1) << 150);
    const e3 = try b.debugEnumerator(null, true, 200, big.toConst());
    try b.addNamedMetadata(try b.string("enums"), &.{ e1, e2, e3 });
    return b;
}
