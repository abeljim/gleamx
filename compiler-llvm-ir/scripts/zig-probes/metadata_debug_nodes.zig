//! Probe: builds the debug-info metadata nodes that `compiler-llvm-ir`'s
//! `builder::metadata::tests::debug_nodes_match_zig` builds, and dumps the
//! metadata tables so the Rust test can compare them exactly.
//!
//! `../tools/upstream/Builder.zig` is byte-identical to the toolchain's
//! `std.zig.llvm.Builder`, so the probe uses the std copy. Run from the
//! repository root:
//!
//!   ../tools/zig/zig run compiler-llvm-ir/scripts/zig-probes/metadata_debug_nodes.zig
const std = @import("std");
const Builder = @import("llvm_builder");
const Metadata = Builder.Metadata;

fn bigConst(limbs: []std.math.big.Limb, value: anytype) std.math.big.int.Const {
    return std.math.big.int.Mutable.init(limbs, value).toConst();
}

pub fn main() !void {
    var gpa_state: std.heap.DebugAllocator(.{}) = .init;
    defer _ = gpa_state.deinit();
    const gpa = gpa_state.allocator();

    var b = try Builder.init(.{ .allocator = gpa, .strip = false, .name = "probe" });
    defer b.deinit();

    const s_file = try b.metadataString("a.zig");
    const s_dir = try b.metadataString("/tmp");
    const s_zig = try b.metadataString("zig");
    const s_u32 = try b.metadataString("u32");
    const s_s = try b.metadataString("S");
    const s_x = try b.metadataString("x");
    const s_f = try b.metadataString("f");
    const s_g = try b.metadataString("g");
    const s_e = try b.metadataString("E");

    const file = try b.debugFile(s_file, s_dir);
    const cu = try b.debugCompileUnit(file, s_zig, .empty_tuple, .empty_tuple, .{ .optimized = true });
    _ = try b.debugCompileUnit(file, s_zig, .empty_tuple, .empty_tuple, .{ .optimized = true });
    _ = try b.debugCompileUnit(null, null, null, null, .{ .optimized = false });

    const u32_ty = try b.debugUnsignedType(s_u32, 32);
    const fwd = try b.debugForwardReference();
    const big: u64 = (1 << 32) | 64;
    const st = try b.debugStructType(s_s, file, cu, 3, null, big, 8, fwd);
    _ = try b.debugStructType(s_s, file, cu, 3, null, big, 8, fwd);
    _ = try b.debugUnionType(s_s, file, cu, 3, null, big, 8, fwd);
    _ = try b.debugEnumerationType(s_e, file, cu, 5, u32_ty, 32, 32, .empty_tuple);
    _ = try b.debugArrayType(null, null, null, 0, u32_ty, 96, 32, .empty_tuple);
    _ = try b.debugVectorType(null, null, null, 0, u32_ty, 128, 128, .empty_tuple);
    const ptr = try b.debugPointerType(null, null, null, 0, u32_ty, 64, 64, 0);
    _ = try b.debugPointerType(null, null, null, 0, u32_ty, 64, 64, 0);
    const member = try b.debugMemberType(s_x, file, st, 4, u32_ty, 32, 32, (1 << 33) | 16);
    _ = try b.debugTypedefType(s_x, file, st, 4, ptr, 64, 64, 0);
    const fields = try b.metadataTuple(&.{member});
    b.resolveDebugForwardReference(fwd, fields);

    const sub_ty = try b.debugSubroutineType(try b.metadataTuple(&.{u32_ty}));
    _ = try b.debugSubprogram(file, s_f, s_f, 7, 8, sub_ty, .{
        .di_flags = .{},
        .sp_flags = .{},
    }, cu);
    _ = try b.debugSubprogram(file, s_f, s_f, 7, 8, sub_ty, .{
        .di_flags = .{},
        .sp_flags = .{},
    }, cu);
    _ = try b.debugSubprogram(file, s_f, null, 7, 8, sub_ty, .{
        .di_flags = .{ .Prototyped = true },
        .sp_flags = .{ .LocalToUnit = true },
    }, cu);
    _ = try b.debugSubprogram(null, null, null, 0, 0, null, .{
        .di_flags = .{ .Visibility = .Public, .NoReturn = true },
        .sp_flags = .{ .Definition = true, .Optimized = true },
    }, null);
    _ = try b.debugSubprogram(null, null, null, 0, 0, null, .{
        .di_flags = .{},
        .sp_flags = .{
            .Virtuality = .PureVirtual,
            .LocalToUnit = true,
            .Definition = true,
            .Optimized = true,
            .MainSubprogram = true,
        },
    }, null);

    var limbs: [4]std.math.big.Limb = undefined;
    _ = try b.debugEnumerator(s_x, true, 8, bigConst(&limbs, 0));
    _ = try b.debugEnumerator(s_x, true, 8, bigConst(&limbs, 0));
    _ = try b.debugEnumerator(s_x, false, 8, bigConst(&limbs, 0));
    _ = try b.debugEnumerator(s_x, false, 8, bigConst(&limbs, 5));
    _ = try b.debugEnumerator(s_x, false, 8, bigConst(&limbs, -5));
    _ = try b.debugEnumerator(s_x, false, 8, bigConst(&limbs, -5));
    _ = try b.debugEnumerator(s_x, false, 16, bigConst(&limbs, 5));
    _ = try b.debugEnumerator(null, false, 16, bigConst(&limbs, 5));
    _ = try b.debugEnumerator(s_x, true, 128, bigConst(&limbs, (1 << 64) | 5));
    _ = try b.debugEnumerator(s_x, false, 128, bigConst(&limbs, -((1 << 64) | 5)));
    _ = try b.debugEnumerator(s_x, true, 128, bigConst(&limbs, (1 << 64) | 5));

    _ = try b.debugExpression(&.{});
    _ = try b.debugExpression(&.{ 0x10, 3 });
    _ = try b.debugExpression(&.{ 0x10, 3 });
    _ = try b.debugExpression(&.{0x10});

    _ = try b.debugLocalVar(s_x, file, st, 9, u32_ty);
    _ = try b.debugLocalVar(s_x, file, st, 9, u32_ty);
    _ = try b.debugParameter(s_x, file, st, 9, u32_ty, 1);
    _ = try b.debugParameter(s_x, file, st, 9, u32_ty, 1);
    _ = try b.debugParameter(s_x, file, st, 9, u32_ty, 2);

    _ = try b.debugGlobalVar(s_g, s_g, file, cu, 10, u32_ty, @enumFromInt(7), .{ .local = false });
    _ = try b.debugGlobalVar(s_g, s_g, file, cu, 10, u32_ty, @enumFromInt(7), .{ .local = false });
    _ = try b.debugGlobalVar(s_g, null, null, null, 10, null, .none, .{ .local = true });

    const c42 = try b.intConst(.i32, 42);
    _ = try b.metadataConstant(c42);
    _ = try b.metadataConstant(c42);
    _ = try b.metadataConstant(.true);

    var out: std.Io.Writer.Allocating = .init(gpa);
    defer out.deinit();
    const w = &out.writer;
    try w.print("map {d}\n", .{b.metadata_map.count()});
    for (b.metadata_items.items(.tag), b.metadata_items.items(.data), 0..) |tag, data, i|
        try w.print("item {d} {s} {d}\n", .{ i, @tagName(tag), data });
    try w.writeAll("extra");
    for (b.metadata_extra.items) |word| try w.print(" {d}", .{word});
    try w.writeAll("\nlimbs");
    for (b.metadata_limbs.items) |limb| try w.print(" {d}", .{limb});
    try w.writeAll("\nforward");
    for (b.metadata_forward_references.items) |fwd_ref|
        try w.print(" {d}", .{@as(u32, @bitCast(fwd_ref))});
    try w.writeAll("\n");
    // Printed to stderr: `std.debug.print` needs no `Io` instance.
    std.debug.print("{s}", .{out.written()});
}
