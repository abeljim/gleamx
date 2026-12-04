//! Reference values for the phase 2 tests of `Type.bits`/`alignment`/`isSized`/
//! `scalarBits`, `fpConst`, the aggregate/splat/zero-init/GEP/conversion
//! constant helpers, `Constant.typeOf`/`isZeroInit`/`getBase`, global naming
//! (`addGlobal`, `addFunction`, `toNewFunction`) and `opaqueType`.
//!
//! Run from the repository root:
//!   ../tools/zig/zig run compiler-llvm-ir/scripts/zig-probes/types_constants_globals.zig \
//!     2> compiler-llvm-ir/scripts/zig-probes/types_constants_globals.expected
//! (it uses the toolchain's `std.zig.llvm.Builder`, identical to
//! `../tools/upstream/Builder.zig`). The Rust tests rebuild each `== section`
//! of the output and compare it with the `.expected` file.

const std = @import("std");
const Builder = @import("llvm_builder");
const Type = Builder.Type;
const Constant = Builder.Constant;
const print = std.debug.print;

fn mkTarget(arch: std.Target.Cpu.Arch, os_tag: std.Target.Os.Tag, abi: std.Target.Abi) std.Target {
    const os = std.Target.Os.Tag.defaultVersionRange(os_tag, arch, abi);
    return .{
        .cpu = std.Target.Cpu.baseline(arch, os),
        .os = os,
        .abi = abi,
        .ofmt = std.Target.ObjectFormat.default(os_tag, arch),
    };
}

fn layout(b: *Builder, label: []const u8, ty: Type, sized_only: bool) !void {
    const sized = try ty.isSized(b);
    print("layout {s} ty={d} sized={}", .{ label, @backingInt(ty), sized });
    if (!sized_only) {
        switch (ty.bits(b)) {
            .fixed => |v| print(" bits=fixed:{d}", .{v}),
            .scalable => |v| print(" bits=scalable:{d}", .{v}),
        }
        switch (ty.storeSize(b)) {
            .fixed => |v| print(" store=fixed:{d}", .{v}),
            .scalable => |v| print(" store=scalable:{d}", .{v}),
        }
        switch (ty.allocSize(b)) {
            .fixed => |v| print(" alloc=fixed:{d}", .{v}),
            .scalable => |v| print(" alloc=scalable:{d}", .{v}),
        }
        print(" abi={d} pref={d}", .{
            ty.alignment(.abi, b).toByteUnits().?,
            ty.alignment(.pref, b).toByteUnits().?,
        });
    }
    print("\n", .{});
}

fn layouts(gpa: std.mem.Allocator, name: []const u8, target: *const std.Target) !void {
    var b = try Builder.init(.{ .allocator = gpa, .target = target });
    defer b.deinit();
    print("== layouts {s}\n", .{name});
    const simple = [_]struct { []const u8, Type }{
        .{ "label", .label },     .{ "half", .half },       .{ "bfloat", .bfloat },
        .{ "float", .float },     .{ "double", .double },   .{ "fp128", .fp128 },
        .{ "x86_fp80", .x86_fp80 }, .{ "ppc_fp128", .ppc_fp128 }, .{ "x86_amx", .x86_amx },
        .{ "i1", .i1 },           .{ "i8", .i8 },           .{ "i16", .i16 },
        .{ "i29", .i29 },         .{ "i32", .i32 },         .{ "i64", .i64 },
        .{ "i80", .i80 },         .{ "i128", .i128 },       .{ "ptr", .ptr },
        .{ "ptr4", .@"ptr addrspace(4)" },
    };
    for (simple) |s| try layout(&b, s[0], s[1], false);
    for ([_]Type{ .void, .x86_mmx, .token, .metadata }) |ty| try layout(&b, "unsized-or-simple", ty, true);

    try layout(&b, "i7", try b.intType(7), false);
    try layout(&b, "i33", try b.intType(33), false);
    try layout(&b, "i256", try b.intType(256), false);
    try layout(&b, "i1000", try b.intType(1000), false);
    try layout(&b, "ptr3", try b.ptrType(@fromBackingInt(3)), false);
    try layout(&b, "ptr7", try b.ptrType(@fromBackingInt(7)), false);
    try layout(&b, "ptr270", try b.ptrType(@fromBackingInt(270)), false);
    const v4i32 = try b.vectorType(.normal, 4, .i32);
    try layout(&b, "v4i32", v4i32, false);
    try layout(&b, "v3f32", try b.vectorType(.normal, 3, .float), false);
    try layout(&b, "v3i8", try b.vectorType(.normal, 3, .i8), false);
    try layout(&b, "v5i64", try b.vectorType(.normal, 5, .i64), false);
    try layout(&b, "v2ptr", try b.vectorType(.normal, 2, .ptr), false);
    const nxv4i32 = try b.vectorType(.scalable, 4, .i32);
    try layout(&b, "nxv4i32", nxv4i32, false);
    try layout(&b, "a3i80", try b.arrayType(3, .i80), false);
    try layout(&b, "a0i32", try b.arrayType(0, .i32), false);
    try layout(&b, "a10v3f32", try b.arrayType(10, try b.vectorType(.normal, 3, .float)), false);
    try layout(&b, "abig", try b.arrayType(1 << 32, .i8), false);
    const s1 = try b.structType(.normal, &.{ .i8, .i32, .i80 });
    try layout(&b, "s_i8_i32_i80", s1, false);
    try layout(&b, "p_i8_i32_i80", try b.structType(.@"packed", &.{ .i8, .i32, .i80 }), false);
    try layout(&b, "s_empty", try b.structType(.normal, &.{}), false);
    try layout(&b, "s_f64_i8", try b.structType(.normal, &.{ .double, .i8 }), false);
    try layout(&b, "s_nested", try b.structType(.normal, &.{ .i8, s1, try b.arrayType(2, .i16) }), false);
    try layout(&b, "s_scalable", try b.structType(.normal, &.{ .i8, nxv4i32 }), true);
    try layout(&b, "fn", try b.fnType(.void, &.{.i32}, .normal), true);
    const named = try b.opaqueType(try b.string("named"));
    try layout(&b, "opaque", named, true);
    b.namedTypeSetBody(named, s1);
    try layout(&b, "named", named, false);
    const rec = try b.opaqueType(try b.string("rec"));
    b.namedTypeSetBody(rec, try b.structType(.normal, &.{ .ptr, rec }));
    try layout(&b, "rec", rec, true);
    const vrec = try b.opaqueType(try b.string("vrec"));
    b.namedTypeSetBody(vrec, try b.structType(.normal, &.{ .i8, try b.arrayType(2, vrec) }));
    try layout(&b, "vrec", vrec, true);

    const scalar = [_]struct { []const u8, Type }{
        .{ "half", .half },   .{ "bfloat", .bfloat }, .{ "float", .float }, .{ "double", .double },
        .{ "fp128", .fp128 }, .{ "x86_fp80", .x86_fp80 }, .{ "ppc_fp128", .ppc_fp128 },
        .{ "x86_mmx", .x86_mmx }, .{ "i1", .i1 }, .{ "i29", .i29 }, .{ "i128", .i128 },
        .{ "ptr", .ptr }, .{ "ptr4", .@"ptr addrspace(4)" },
    };
    for (scalar) |s| print("scalarBits {s} {d}\n", .{ s[0], s[1].scalarBits(&b) });
    print("scalarBits i7 {d}\n", .{(try b.intType(7)).scalarBits(&b)});
    print("scalarBits ptr3 {d}\n", .{(try b.ptrType(@fromBackingInt(3))).scalarBits(&b)});
    print("scalarBits ptr7 {d}\n", .{(try b.ptrType(@fromBackingInt(7))).scalarBits(&b)});
    print("scalarBits v4i32 {d}\n", .{v4i32.scalarBits(&b)});
    print("scalarBits v2ptr4 {d}\n", .{(try b.vectorType(.normal, 2, .@"ptr addrspace(4)")).scalarBits(&b)});
}

fn dumpConst(b: *Builder, label: []const u8, c: Constant) void {
    const index = @backingInt(c);
    const tag = b.constant_items.items(.tag)[index];
    const data = b.constant_items.items(.data)[index];
    print("fp {s} c={d} tag={s} data={d}", .{ label, index, @tagName(tag), data });
    const words: usize = switch (tag) {
        .double => 2,
        .x86_fp80 => 3,
        .fp128, .ppc_fp128 => 4,
        else => 0,
    };
    if (words > 0) for (b.constant_extra.items[data..][0..words]) |w| print(" 0x{x}", .{w});
    print("\n", .{});
}

fn fpConsts(gpa: std.mem.Allocator, target: *const std.Target) !void {
    var b = try Builder.init(.{ .allocator = gpa, .target = target });
    defer b.deinit();
    print("== fpConst\n", .{});
    // Ties are written as hex literals so they are exact; the Rust `f64`
    // model rounds once from the same value.
    const half_vals = .{
        0.0,        -0.0,     1.0,       0.1,
        65504.0,    65519.0,  65520.0,   1e10,
        -1e10,      0x1p-14,  6.0e-05,   0x1p-24,
        0x1p-25,    3.0e-08,  0x1.8p-24, 2049.0,
        2051.0,     1e-30,    0.333333333, -3.140625,
        0x1.ffcp-15,
    };
    inline for (half_vals, 0..) |v, i| {
        var buf: [16]u8 = undefined;
        dumpConst(&b, std.fmt.bufPrint(&buf, "half{d}", .{i}) catch unreachable, try b.fpConst(.half, v));
    }
    // bfloatConstAssumeCapacity asserts the low 16 bits of the f32 are zero.
    inline for (.{ 0.0, 1.0, -2.5, 0.5, 0x1.fep127 }, 0..) |v, i| {
        var buf: [16]u8 = undefined;
        dumpConst(&b, std.fmt.bufPrint(&buf, "bfloat{d}", .{i}) catch unreachable, try b.fpConst(.bfloat, v));
    }
    // Values exactly representable in f64 (hex literals), so the Rust `f64`
    // model of `comptime_float` matches: f64 0.1, the smallest and largest
    // subnormals, the largest normal, and another subnormal.
    const f64_vals = .{
        0.0,                     -0.0,          1.0,         -2.5,
        0x1.999999999999ap-4,    0x1p-1074,     0x1.ffffffffffffep-1023, 0x1.fffffffffffffp1023,
        0x1.234p-1030,
    };
    inline for (f64_vals, 0..) |v, i| {
        var buf: [16]u8 = undefined;
        dumpConst(&b, std.fmt.bufPrint(&buf, "float{d}", .{i}) catch unreachable, try b.fpConst(.float, v));
        dumpConst(&b, std.fmt.bufPrint(&buf, "double{d}", .{i}) catch unreachable, try b.fpConst(.double, v));
        dumpConst(&b, std.fmt.bufPrint(&buf, "fp128_{d}", .{i}) catch unreachable, try b.fpConst(.fp128, v));
        dumpConst(&b, std.fmt.bufPrint(&buf, "fp80_{d}", .{i}) catch unreachable, try b.fpConst(.x86_fp80, v));
        dumpConst(&b, std.fmt.bufPrint(&buf, "ppc{d}", .{i}) catch unreachable, try b.fpConst(.ppc_fp128, v));
    }
    print("fp zero-again {d}\n", .{@backingInt(try b.fpConst(.double, 0.0))});
    print("fp constants {d}\n", .{b.constant_items.len});
}

fn globalName(b: *const Builder, g: Builder.Global.Index) void {
    const name = g.name(b);
    if (name.slice(b)) |s| print("\"{s}\"", .{s}) else print("anon{d}", .{@backingInt(name)});
}

fn globals(gpa: std.mem.Allocator, target: *const std.Target) !void {
    var b = try Builder.init(.{ .allocator = gpa, .target = target });
    defer b.deinit();
    print("== globals\n", .{});
    const foo = try b.strtabString("foo");
    const v0 = try b.addVariable(foo, .i32, .default);
    const v1 = try b.addVariable(foo, .i32, .default);
    const v2 = try b.addVariable(foo, .i32, .default);
    const v3 = try b.addVariable(try b.strtabString("foo.2"), .i32, .default);
    const v4 = try b.addVariable(.empty, .i8, .default);
    const v5 = try b.addVariable(.empty, .i8, @fromBackingInt(5));
    const fty = try b.fnType(.void, &.{}, .normal);
    const f0 = try b.addFunction(fty, try b.strtabString("f"), .default);
    const f1 = try b.addFunction(fty, try b.strtabString("f"), .default);
    const g_internal = try b.addGlobal(try b.strtabString("internal"), .{
        .linkage = .internal,
        .visibility = .hidden,
        .type = .i32,
        .kind = .{ .variable = @fromBackingInt(0) },
    });
    const g_hidden = try b.addGlobal(try b.strtabString("hidden"), .{
        .visibility = .hidden,
        .type = .i32,
        .kind = .{ .variable = @fromBackingInt(0) },
    });
    const g_weak = try b.addGlobal(try b.strtabString("weak"), .{
        .linkage = .extern_weak,
        .preemption = .implicit_dso_local,
        .type = .i32,
        .kind = .{ .variable = @fromBackingInt(0) },
    });
    const vs = [_]Builder.Variable.Index{ v0, v1, v2, v3, v4, v5 };
    for (vs, 0..) |v, i| {
        const g = v.ptrConst(&b).global;
        print("var{d} global={d} name=", .{ i, @backingInt(g) });
        globalName(&b, g);
        print(" addr_space={d} preemption={s}\n", .{ @backingInt(g.ptrConst(&b).addr_space), @tagName(g.ptrConst(&b).preemption) });
    }
    for ([_]Builder.Function.Index{ f0, f1 }, 0..) |f, i| {
        const g = f.ptrConst(&b).global;
        print("fn{d} index={d} global={d} name=", .{ i, @backingInt(f), @backingInt(g) });
        globalName(&b, g);
        print("\n", .{});
    }
    for ([_]Builder.Global.Index{ g_internal, g_hidden, g_weak }) |g| {
        print("global {d} name=", .{@backingInt(g)});
        globalName(&b, g);
        const p = g.ptrConst(&b);
        print(" preemption={s} visibility={s}\n", .{ @tagName(p.preemption), @tagName(p.visibility) });
    }
    print("types {d} next_unnamed_global={d}\n", .{ b.type_items.items.len, @backingInt(b.next_unnamed_global) });
    const v5_global = v5.ptrConst(&b).global;
    print("type ptr5 {d}\n", .{@backingInt(try b.ptrType(@fromBackingInt(5)))});
    print("v5 const type {d}\n", .{@backingInt(v5_global.toConst().typeOf(&b))});
    const v4_global = v4.ptrConst(&b).global;
    const nf = try v4_global.toNewFunction(&b);
    print("toNewFunction index={d} functions={d} kind={s} fn.global={d}\n", .{
        @backingInt(nf),
        b.functions.items.len,
        @tagName(v4_global.ptrConst(&b).kind),
        @backingInt(nf.ptrConst(&b).global),
    });
    // Replace v1 with v0, then add another "foo".
    const v1_global = v1.ptrConst(&b).global;
    try v1_global.replace(v0.ptrConst(&b).global, &b);
    print("after replace v1 name=", .{});
    print("{d}", .{@backingInt(b.globals.keys()[@backingInt(v1_global)])});
    print(" unwrap={d}\n", .{@backingInt(v1_global.unwrap(&b))});
    const v6 = try b.addVariable(foo, .i32, .default);
    print("var6 global={d} name=", .{@backingInt(v6.ptrConst(&b).global)});
    globalName(&b, v6.ptrConst(&b).global);
    print("\n", .{});
    const v7 = try b.addVariable(.empty, .i8, .default);
    print("var7 global={d} name=", .{@backingInt(v7.ptrConst(&b).global)});
    globalName(&b, v7.ptrConst(&b).global);
    print("\n", .{});
    print("globals {d}\n", .{b.globals.count()});
}

fn opaques(gpa: std.mem.Allocator, target: *const std.Target) !void {
    var b = try Builder.init(.{ .allocator = gpa, .target = target });
    defer b.deinit();
    print("== opaque\n", .{});
    const t = try b.string("t");
    const names = [_]Builder.String{ t, t, .empty, .empty, try b.string("t.2"), t, try b.string("u") };
    for (names, 0..) |n, i| {
        const ty = try b.opaqueType(n);
        const item = b.type_items.items[@backingInt(ty)];
        const id: Builder.String = @fromBackingInt(b.type_extra.items[item.data]);
        print("opaque{d} ty={d} id=", .{ i, @backingInt(ty) });
        if (id.slice(&b)) |s| print("\"{s}\"", .{s}) else print("anon{d}", .{@backingInt(id)});
        print("\n", .{});
    }
    print("types {d} next_unnamed_type={d}\n", .{ b.type_items.items.len, @backingInt(b.next_unnamed_type) });
}

fn showConst(b: *Builder, label: []const u8, c: Constant) !void {
    switch (c.unwrap()) {
        .constant => |i| print("const {s} c={d} tag={s} type={d} zero={} base={d}\n", .{
            label,
            @backingInt(c),
            @tagName(b.constant_items.items(.tag)[i]),
            @backingInt(c.typeOf(b)),
            c.isZeroInit(b),
            @backingInt(c.getBase(b)),
        }),
        .global => print("const {s} c={d} global type={d} zero={} base={d}\n", .{
            label,
            @backingInt(c),
            @backingInt(c.typeOf(b)),
            c.isZeroInit(b),
            @backingInt(c.getBase(b)),
        }),
    }
}

fn constants(gpa: std.mem.Allocator, target: *const std.Target) !void {
    var b = try Builder.init(.{ .allocator = gpa, .target = target });
    defer b.deinit();
    print("== constants\n", .{});
    const s_ty = try b.structType(.normal, &.{ .i8, .i32 });
    const p_ty = try b.structType(.@"packed", &.{ .i8, .i32 });
    const named = try b.opaqueType(try b.string("n"));
    b.namedTypeSetBody(named, s_ty);
    const a_ty = try b.arrayType(2, .i32);
    const v_ty = try b.vectorType(.normal, 4, .i32);
    const i8_1 = try b.intConst(.i8, 1);
    const i8_0 = try b.intConst(.i8, 0);
    const i32_2 = try b.intConst(.i32, 2);
    const i32_3 = try b.intConst(.i32, 3);
    const i32_0: Constant = .@"0";
    const i32_1: Constant = .@"1";
    try showConst(&b, "struct", try b.structConst(s_ty, &.{ i8_1, i32_2 }));
    try showConst(&b, "struct-again", try b.structConst(s_ty, &.{ i8_1, i32_2 }));
    try showConst(&b, "struct-zero", try b.structConst(s_ty, &.{ i8_0, i32_0 }));
    try showConst(&b, "packed", try b.structConst(p_ty, &.{ i8_1, i32_2 }));
    try showConst(&b, "named", try b.structConst(named, &.{ i8_1, i32_2 }));
    try showConst(&b, "named-zero", try b.structConst(named, &.{ i8_0, i32_0 }));
    try showConst(&b, "array", try b.arrayConst(a_ty, &.{ i32_2, i32_3 }));
    try showConst(&b, "array-again", try b.arrayConst(a_ty, &.{ i32_2, i32_3 }));
    try showConst(&b, "array-zero", try b.arrayConst(a_ty, &.{ i32_0, i32_0 }));
    try showConst(&b, "vector", try b.vectorConst(v_ty, &.{ i32_0, i32_1, i32_2, i32_3 }));
    try showConst(&b, "vector-again", try b.vectorConst(v_ty, &.{ i32_0, i32_1, i32_2, i32_3 }));
    try showConst(&b, "vector-splat", try b.vectorConst(v_ty, &.{ i32_2, i32_2, i32_2, i32_2 }));
    try showConst(&b, "vector-zero", try b.vectorConst(v_ty, &.{ i32_0, i32_0, i32_0, i32_0 }));
    try showConst(&b, "splat", try b.splatConst(v_ty, i32_2));
    try showConst(&b, "splat-scalar", try b.splatConst(.i32, i32_3));
    try showConst(&b, "splat-zero", try b.splatConst(v_ty, i32_0));
    const vf_ty = try b.vectorType(.normal, 2, .double);
    const neg_zero = try b.fpConst(.double, -0.0);
    try showConst(&b, "splat-negzero", try b.splatConst(vf_ty, neg_zero));
    try showConst(&b, "vector-mixedzero", try b.vectorConst(vf_ty, &.{ neg_zero, try b.fpConst(.double, 0.0) }));
    const zero_types = [_]struct { []const u8, Type }{
        .{ "half", .half },     .{ "bfloat", .bfloat },       .{ "float", .float },
        .{ "double", .double }, .{ "fp128", .fp128 },         .{ "x86_fp80", .x86_fp80 },
        .{ "ppc_fp128", .ppc_fp128 }, .{ "token", .token }, .{ "i1", .i1 },
        .{ "i32", .i32 },       .{ "i64", .i64 },             .{ "ptr", .ptr },
        .{ "ptr4", .@"ptr addrspace(4)" },
    };
    for (zero_types) |z| {
        var buf: [32]u8 = undefined;
        try showConst(&b, std.fmt.bufPrint(&buf, "zero-{s}", .{z[0]}) catch unreachable, try b.zeroInitConst(z[1]));
    }
    try showConst(&b, "zero-vector", try b.zeroInitConst(v_ty));
    try showConst(&b, "zero-array", try b.zeroInitConst(a_ty));
    try showConst(&b, "zero-struct", try b.zeroInitConst(s_ty));
    try showConst(&b, "zero-named", try b.zeroInitConst(named));
    try showConst(&b, "zero-vector-again", try b.zeroInitConst(v_ty));
    try showConst(&b, "string", try b.stringConst(try b.string("hi")));
    try showConst(&b, "string-zero", try b.stringConst(try b.string("\x00\x00")));
    try showConst(&b, "undef", try b.undefConst(.i32));
    try showConst(&b, "poison", try b.poisonConst(v_ty));

    // Globals, GEPs and conversions.
    const g = try b.addVariable(try b.strtabString("g"), .i32, .default);
    const g4 = try b.addVariable(try b.strtabString("g4"), .i32, @fromBackingInt(4));
    const gc = g.toConst(&b);
    const g4c = g4.toConst(&b);
    try showConst(&b, "global", gc);
    try showConst(&b, "global4", g4c);
    const i64_1 = try b.intConst(.i64, 1);
    const i64_2 = try b.intConst(.i64, 2);
    const gep = try b.gepConst(.normal, .i8, gc, null, &.{i64_1});
    try showConst(&b, "gep", gep);
    try showConst(&b, "gep-again", try b.gepConst(.normal, .i8, gc, null, &.{i64_1}));
    try showConst(&b, "gep-inbounds", try b.gepConst(.inbounds, .i8, gc, null, &.{i64_1}));
    try showConst(&b, "gep-inrange", try b.gepConst(.normal, .i8, gc, .{ .start = -1, .end = 1 }, &.{i64_1}));
    try showConst(&b, "gep-inrange-again", try b.gepConst(.normal, .i8, gc, .{ .start = -1, .end = 1 }, &.{i64_1}));
    try showConst(&b, "gep-two", try b.gepConst(.inbounds, s_ty, gc, .{ .start = 0, .end = 4 }, &.{ i64_1, i32_1 }));
    try showConst(&b, "gep-as4", try b.gepConst(.normal, .i8, g4c, null, &.{i64_1}));
    const v2i64_ty = try b.vectorType(.normal, 2, .i64);
    const v2i64 = try b.vectorConst(v2i64_ty, &.{ i64_1, i64_2 });
    print("types-before-vgep {d}\n", .{b.type_items.items.len});
    try showConst(&b, "gep-vidx", try b.gepConst(.normal, .i32, gc, null, &.{v2i64}));
    print("types-after-vgep {d}\n", .{b.type_items.items.len});
    const sv_ty = try b.vectorType(.scalable, 2, .i64);
    const sv_idx = try b.splatConst(sv_ty, i64_1);
    try showConst(&b, "gep-svidx", try b.gepConst(.normal, .i32, g4c, null, &.{ i64_2, sv_idx }));
    print("types-after-svgep {d}\n", .{b.type_items.items.len});
    const v2ptr = try b.vectorType(.normal, 2, .ptr);
    const vbase = try b.splatConst(v2ptr, gc);
    try showConst(&b, "vbase", vbase);
    try showConst(&b, "gep-vbase", try b.gepConst(.normal, .i32, vbase, null, &.{i64_1}));
    try showConst(&b, "gep-vbase-vidx", try b.gepConst(.normal, .i32, vbase, null, &.{v2i64}));
    try showConst(&b, "gep-noidx", try b.gepConst(.normal, .i32, gc, null, &.{}));

    const p2i = try b.convConst(gc, .i64);
    try showConst(&b, "ptrtoint", p2i);
    try showConst(&b, "trunc", try b.convConst(p2i, .i32));
    try showConst(&b, "inttoptr", try b.convConst(i64_2, .ptr));
    try showConst(&b, "addrspacecast", try b.convConst(gc, .@"ptr addrspace(4)"));
    try showConst(&b, "conv-same", try b.convConst(i64_2, .i64));
    const v2i32_ty = try b.vectorType(.normal, 2, .i32);
    try showConst(&b, "vtrunc", try b.convConst(v2i64, v2i32_ty));
    try showConst(&b, "bitcast", try b.castConst(.bitcast, gc, .ptr));
    const add = try b.binConst(.add, p2i, i64_2);
    try showConst(&b, "add", add);
    try showConst(&b, "add-both", try b.binConst(.add, p2i, try b.convConst(g4c, .i64)));
    try showConst(&b, "add-rhs", try b.binConst(.add, i64_2, p2i));
    try showConst(&b, "sub", try b.binConst(.sub, p2i, i64_2));
    try showConst(&b, "sub-rhs", try b.binConst(.sub, i64_2, p2i));
    try showConst(&b, "xor", try b.binConst(.xor, p2i, i64_2));
    const alias = try b.addAlias(try b.strtabString("a"), .ptr, .default, gep);
    try showConst(&b, "alias", alias.toConst(&b));
    const fty = try b.fnType(.void, &.{}, .normal);
    const f = try b.addFunction(fty, try b.strtabString("f"), @fromBackingInt(3));
    try showConst(&b, "function", f.toConst(&b));
    try showConst(&b, "dso_local_equivalent", try b.dsoLocalEquivalentConst(f));
    try showConst(&b, "no_cfi", try b.noCfiConst(f));
    try showConst(&b, "blockaddress", try b.blockAddrConst(f, @fromBackingInt(0)));
    try showConst(&b, "asm", try b.asmConst(fty, .{}, try b.string("nop"), try b.string("")));
    try showConst(&b, "i64-zero", try b.intConst(.i64, 0));
    try showConst(&b, "i64-neg", try b.intConst(.i64, -1));
    try showConst(&b, "null", try b.nullConst(.ptr));
    print("constants {d} types {d}\n", .{ b.constant_items.len, b.type_items.items.len });
}

pub fn main() !void {
    var arena_state = std.heap.ArenaAllocator.init(std.heap.page_allocator);
    defer arena_state.deinit();
    const gpa = arena_state.allocator();
    const x86_64 = mkTarget(.x86_64, .linux, .gnu);
    const x86 = mkTarget(.x86, .linux, .gnu);
    const amdgcn = mkTarget(.amdgcn, .amdhsa, .none);
    try layouts(gpa, "x86_64-linux-gnu", &x86_64);
    try layouts(gpa, "x86-linux-gnu", &x86);
    try layouts(gpa, "amdgcn-amdhsa-none", &amdgcn);
    try fpConsts(gpa, &x86_64);
    try globals(gpa, &x86_64);
    try opaques(gpa, &x86_64);
    try constants(gpa, &x86_64);
}
