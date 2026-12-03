//! Goldens for the `bc_*` unit tests of `toBitcode`, built with the reference
//! builder (`oracle/reference/Builder.zig`: Zig 0.17.1 plus Roc's additions).
//! Writes `<name>.bc` and `<name>.ll`.

const std = @import("std");
const Builder = @import("reference/Builder.zig");
const Allocator = std.mem.Allocator;

pub const producer: Builder.Producer = .{
    .name = "gleam-llvm-ir-test",
    .version = .{ .major = 1, .minor = 2, .patch = 3 },
};

fn target() std.Target {
    const os = std.Target.Os.Tag.linux.defaultVersionRange(.x86_64, .gnu);
    return .{
        .cpu = .baseline(.x86_64, os),
        .os = os,
        .abi = .gnu,
        .ofmt = .elf,
    };
}

var the_target: std.Target = undefined;

fn init(gpa: Allocator, name: []const u8, strip: bool) !Builder {
    return Builder.init(.{ .allocator = gpa, .name = name, .target = &the_target, .strip = strip });
}

fn bc_empty(gpa: Allocator) !Builder {
    return init(gpa, "bc_empty", true);
}

fn bc_empty_no_strip(gpa: Allocator) !Builder {
    return init(gpa, "", false);
}

fn bc_types(gpa: Allocator) !Builder {
    var b = try init(gpa, "bc_types", true);
    _ = try b.intType(7);
    _ = try b.intType(256);
    _ = try b.arrayType(4, .i32);
    _ = try b.arrayType(1 << 33, .i8);
    _ = try b.vectorType(.normal, 4, .float);
    _ = try b.vectorType(.scalable, 2, .i64);
    _ = try b.structType(.normal, &.{ .i32, .ptr });
    _ = try b.structType(.@"packed", &.{ .i8, .i16 });
    _ = try b.fnType(.i32, &.{ .i32, .ptr }, .normal);
    _ = try b.fnType(.void, &.{.ptr}, .vararg);
    _ = try b.ptrType(@enumFromInt(3));
    try b.module_asm.appendSlice(gpa, "nop\n");
    return b;
}

fn bc_constants(gpa: Allocator) !Builder {
    var b = try init(gpa, "bc_constants", true);
    _ = try b.intConst(.i8, -5);
    _ = try b.intConst(.i32, 42);
    _ = try b.intConst(.i64, std.math.minInt(i64));
    _ = try b.intConst(.i64, std.math.maxInt(i64));
    _ = try b.intConst(.i16, -12345);
    _ = try b.intConst(try b.intType(7), 63);
    var big: std.math.big.int.Managed = try .init(gpa);
    defer big.deinit();
    try big.set(@as(i128, std.math.maxInt(i128)));
    _ = try b.bigIntConst(.i128, big.toConst());
    try big.set(@as(i128, std.math.minInt(i128)));
    _ = try b.bigIntConst(.i128, big.toConst());
    try big.set(@as(u128, 1 << 70));
    _ = try b.bigIntConst(.i128, big.toConst());
    try big.set(5);
    _ = try b.bigIntConst(.i128, big.toConst());
    try big.set(-7);
    _ = try b.bigIntConst(.i128, big.toConst());
    try big.set(@as(i256, -0x0123456789abcdef_fedcba9876543210_0f1e2d3c4b5a6978));
    _ = try b.bigIntConst(try b.intType(256), big.toConst());
    try big.set(1);
    try big.shiftLeft(&big, 1000);
    _ = try b.bigIntConst(try b.intType(1024), big.toConst());
    _ = try b.halfConst(@bitCast(@as(u16, 0x3c00)));
    _ = try b.bfloatConst(1.5);
    _ = try b.floatConst(0.1);
    _ = try b.doubleConst(-0.1);
    _ = try b.fp128Const(@bitCast(@as(u128, 0x4000_9234_5678_9abc_def0_1234_5678_9abc)));
    _ = try b.x86_fp80Const(@bitCast(@as(u80, 0x4000_c90f_daa2_2168_c235)));
    _ = try b.ppc_fp128Const(.{ 1.0, 0x1p-60 });
    _ = try b.nullConst(.ptr);
    _ = try b.undefConst(.i32);
    _ = try b.poisonConst(.i64);
    _ = try b.stringConst(try b.string("hi"));
    _ = try b.stringConst(try b.string("nul\x00"));
    _ = try b.stringConst(try b.string(""));
    const c = try b.intConst(.i64, 4096);
    _ = try b.castConst(.inttoptr, c, .ptr);
    _ = try b.castConst(.trunc, c, .i32);
    _ = try b.binConst(.add, c, try b.intConst(.i64, 1));
    _ = try b.binConst(.@"sub nsw", c, try b.intConst(.i64, 2));
    _ = try b.binConst(.xor, c, c);
    _ = try b.asmConst(try b.fnType(.void, &.{}, .normal), .{ .sideeffect = true }, try b.string("nop"), try b.string("~{memory}"));
    _ = try b.asmConst(try b.fnType(.i32, &.{.i32}, .normal), .{ .alignstack = true, .inteldialect = true }, try b.string("mov $0, $1"), try b.string("=r,r"));
    return b;
}

fn bc_globals(gpa: Allocator) !Builder {
    var b = try init(gpa, "bc_globals", false);
    const one = try b.intConst(.i32, 1);

    const a = try b.addVariable(try b.strtabString("a"), .i32, .default);
    try a.setInitializer(one, &b);

    const s = try b.addVariable(try b.strtabString("s"), .i64, .default);
    try s.setInitializer(try b.intConst(.i64, -3), &b);
    s.setSection(try b.string(".data.s"), &b);
    s.setAlignment(.fromByteUnits(16), &b);
    s.setMutability(.constant, &b);
    s.ptrConst(&b).global.setLinkage(.internal, &b);
    s.ptrConst(&b).global.setUnnamedAddr(.unnamed_addr, &b);

    const t = try b.addVariable(try b.strtabString("t"), .i8, .default);
    t.setThreadLocal(.generaldynamic, &b);
    t.setSection(try b.string(".data.s"), &b);
    t.ptrConst(&b).global.setVisibility(.hidden, &b);

    const p = try b.addVariable(try b.strtabString("p"), .ptr, .default);
    try p.setInitializer(a.toConst(&b), &b);

    const ext = try b.addVariable(try b.strtabString("ext"), .i32, @enumFromInt(1));
    ext.ptrConst(&b).global.setDllStorageClass(.dllimport, &b);

    const fn_ty = try b.fnType(.i32, &.{ .i32, .ptr }, .normal);
    const f = try b.addFunction(fn_ty, try b.strtabString("f"), .default);
    var fn_attrs = [_]Builder.Attribute.Index{
        try b.attr(.nounwind),
        try b.attr(.{ .uwtable = .async }),
        try b.attr(.{ .memory = .{ .argmem = .read, .inaccessiblemem = .read, .other = .read } }),
        try b.attr(.{ .string = .{ .kind = try b.string("frame-pointer"), .value = try b.string("all") } }),
        try b.attr(.{ .string = .{ .kind = try b.string("no-value"), .value = .none } }),
    };
    var ret_attrs = [_]Builder.Attribute.Index{ try b.attr(.noundef), try b.attr(.signext) };
    var p0_attrs = [_]Builder.Attribute.Index{try b.attr(.zeroext)};
    var p1_attrs = [_]Builder.Attribute.Index{
        try b.attr(.{ .@"align" = .wrap(.fromByteUnits(8)) }),
        try b.attr(.{ .dereferenceable = 16 }),
        try b.attr(.nonnull),
        try b.attr(.{ .byval = .i32 }),
    };
    const fa = try b.fnAttrs(&.{
        try b.attrs(&fn_attrs),
        try b.attrs(&ret_attrs),
        try b.attrs(&p0_attrs),
        try b.attrs(&p1_attrs),
    });
    f.setAttributes(fa, &b);
    f.setCallConv(.fastcc, &b);
    f.setSection(try b.string(".text.f"), &b);
    f.setAlignment(.fromByteUnits(4), &b);

    const g = try b.addFunction(try b.fnType(.void, &.{}, .vararg), try b.strtabString("g"), .default);
    var g_attrs = [_]Builder.Attribute.Index{try b.attr(.nounwind)};
    g.setAttributes(try b.fnAttrs(&.{try b.attrs(&g_attrs)}), &b);
    g.ptrConst(&b).global.setLinkage(.extern_weak, &b);

    _ = try b.addAlias(try b.strtabString("a_alias"), .i32, .default, a.toConst(&b));
    _ = try b.addAlias(try b.strtabString("f_alias"), fn_ty, .default, f.toConst(&b));
    return b;
}

fn bc_metadata(gpa: Allocator) !Builder {
    var b = try init(gpa, "bc_metadata", false);
    const s = try b.metadataString("hello");
    const t1 = try b.metadataTuple(&.{s.toMetadata()});
    const t2 = try b.metadataTuple(&.{ s.toMetadata(), t1 });
    try b.addNamedMetadata(try b.string("my.named"), &.{ t1, t2, .empty_tuple });
    try b.addNamedMetadata(try b.string("empty.named"), &.{});
    const flag = try b.metadataTuple(&.{
        try b.metadataConstant(try b.intConst(.i32, 2)),
        (try b.metadataString("Debug Info Version")).toMetadata(),
        try b.metadataConstant(try b.intConst(.i32, 3)),
    });
    try b.addNamedMetadata(try b.string("llvm.module.flags"), &.{flag});
    return b;
}

const Case = struct { name: []const u8, build: *const fn (Allocator) anyerror!Builder };
const cases = [_]Case{
    .{ .name = "bc_empty", .build = &bc_empty },
    .{ .name = "bc_empty_no_strip", .build = &bc_empty_no_strip },
    .{ .name = "bc_types", .build = &bc_types },
    .{ .name = "bc_constants", .build = &bc_constants },
    .{ .name = "bc_globals", .build = &bc_globals },
    .{ .name = "bc_metadata", .build = &bc_metadata },
};

pub fn main(init_: std.process.Init) !void {
    const io = init_.io;
    const gpa = init_.gpa;
    const args = try init_.minimal.args.toSlice(init_.arena.allocator());
    the_target = target();

    const cwd = std.Io.Dir.cwd();
    try cwd.createDirPath(io, args[1]);
    var out_dir = try cwd.openDir(io, args[1], .{});
    defer out_dir.close(io);

    for (cases) |case| {
        var builder = try case.build(gpa);
        defer builder.deinit();
        var name_buf: [256]u8 = undefined;
        // The upstream printer panics on a string attribute without a value.
        if (!std.mem.eql(u8, case.name, "bc_globals"))
            try builder.printToFilePath(io, out_dir, try std.fmt.bufPrint(&name_buf, "{s}.ll", .{case.name}));
        const words = try builder.toBitcode(gpa, producer);
        defer gpa.free(words);
        const bytes = try gpa.alloc(u8, words.len * 4);
        defer gpa.free(bytes);
        for (words, 0..) |word, i| std.mem.writeInt(u32, bytes[i * 4 ..][0..4], word, .little);
        try out_dir.writeFile(io, .{
            .sub_path = try std.fmt.bufPrint(&name_buf, "{s}.bc", .{case.name}),
            .data = bytes,
        });
    }
}
