//! The Zig side of `benches/large_module.rs`: builds the same large module
//! with the reference builder (`reference/Builder.zig`) and times `build`,
//! `print` and `toBitcode`, printing the same table as the Rust bench's
//! `--report` mode. `run.sh` builds it with -O ReleaseFast and compares the
//! two.
//!
//! Usage: large_module [--iterations N] [--write DIR] [--small]
//!
//! The allocator is `std.heap.c_allocator` (glibc malloc, the allocator Rust's
//! `System` uses) wrapped in a counter of live requested bytes, like the Rust
//! bench's global allocator.
//!
//! `build` mirrors `large_module.rs` statement for statement: the PRNG draws
//! and the order in which types, constants and metadata are interned must
//! match for the outputs to be identical.

const std = @import("std");
const Allocator = std.mem.Allocator;
const Builder = @import("reference/Builder.zig");

const triple = "x86_64-unknown-linux-gnu";
const data_layout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128";
const producer: Builder.Producer = .{
    .name = "gleam-llvm-ir-bench",
    .version = .{ .major = 1, .minor = 0, .patch = 0 },
};

const Params = struct {
    functions: u32,
    globals: u32,
    ops: u32,
    files: u32,
};

const full: Params = .{ .functions = 3000, .globals = 4000, .ops = 64, .files = 16 };
const small: Params = .{ .functions = 30, .globals = 40, .ops = 16, .files = 4 };

/// While `counting` is set, counts live requested bytes and their high-water
/// mark. Timed runs leave it off, like the Rust bench.
const Counting = struct {
    var counting = false;
    var live: isize = 0;
    var peak: isize = 0;
    const child = std.heap.c_allocator;

    const allocator: Allocator = .{ .ptr = undefined, .vtable = &vtable };
    const vtable: Allocator.VTable = .{ .alloc = alloc, .resize = resize, .remap = remap, .free = free };

    fn grow(bytes: usize) void {
        if (!counting) return;
        live += @intCast(bytes);
        peak = @max(peak, live);
    }

    fn shrink(bytes: usize) void {
        if (counting) live -= @intCast(bytes);
    }

    fn alloc(_: *anyopaque, len: usize, alignment: std.mem.Alignment, ra: usize) ?[*]u8 {
        const ptr = child.rawAlloc(len, alignment, ra) orelse return null;
        grow(len);
        return ptr;
    }

    fn resize(_: *anyopaque, memory: []u8, alignment: std.mem.Alignment, new_len: usize, ra: usize) bool {
        if (!child.rawResize(memory, alignment, new_len, ra)) return false;
        shrink(memory.len);
        grow(new_len);
        return true;
    }

    fn remap(_: *anyopaque, memory: []u8, alignment: std.mem.Alignment, new_len: usize, ra: usize) ?[*]u8 {
        const ptr = child.rawRemap(memory, alignment, new_len, ra) orelse return null;
        shrink(memory.len);
        grow(new_len);
        return ptr;
    }

    fn free(_: *anyopaque, memory: []u8, alignment: std.mem.Alignment, ra: usize) void {
        child.rawFree(memory, alignment, ra);
        shrink(memory.len);
    }
};

/// splitmix64.
const Rng = struct {
    state: u64,

    fn next(r: *Rng) u64 {
        r.state +%= 0x9e3779b97f4a7c15;
        var z = r.state;
        z = (z ^ (z >> 30)) *% 0xbf58476d1ce4e5b9;
        z = (z ^ (z >> 27)) *% 0x94d049bb133111eb;
        return z ^ (z >> 31);
    }

    fn below(r: *Rng, n: u64) u64 {
        return r.next() % n;
    }

    fn belowI64(r: *Rng, n: u64) i64 {
        return @intCast(r.below(n));
    }
};

fn ms(b: *Builder, comptime fmt: []const u8, args: anytype) !Builder.Metadata.String {
    var buf: [64]u8 = undefined;
    return b.metadataString(try std.fmt.bufPrint(&buf, fmt, args));
}

fn flag(b: *Builder, behavior: i64, name: []const u8, value: i64) !Builder.Metadata {
    const behavior_md = try b.metadataConstant(try b.intConst(.i32, behavior));
    const name_md = (try b.metadataString(name)).toMetadata();
    const value_md = try b.metadataConstant(try b.intConst(.i32, value));
    return b.metadataTuple(&.{ behavior_md, name_md, value_md });
}

fn loc(line: u32, column: u32, sp: Builder.Metadata) Builder.DebugLocation {
    return .{ .location = .{ .line = line, .column = column, .scope = sp.toOptional(), .inlined_at = .none } };
}

fn debugCall(
    wip: *Builder.WipFunction,
    comptime id: Builder.Intrinsic,
    value: Builder.Value,
    variable: Builder.Metadata,
    expression: Builder.Metadata,
) !void {
    const value_md = (try wip.debugValue(value)).toValue();
    _ = try wip.callIntrinsic(.normal, .none, id, &.{}, &.{ value_md, variable.toValue(), expression.toValue() }, "");
}

const Global = struct {
    variable: Builder.Variable.Index,
    is_array: bool,
};

fn loadGlobal(wip: *Builder.WipFunction, rng: *Rng, globals: []const Global, arr4: Builder.Type) !Builder.Value {
    const b = wip.builder;
    const global = globals[@intCast(rng.below(globals.len))];
    const ptr = global.variable.toValue(b);
    if (global.is_array) {
        const zero = try b.intValue(.i64, 0);
        const index = try b.intValue(.i64, rng.belowI64(4));
        const elem = try wip.gep(.inbounds, arr4, ptr, &.{ zero, index }, "");
        return wip.load(.normal, .i64, elem, .fromByteUnits(8), "");
    } else {
        return wip.load(.normal, .i64, ptr, .fromByteUnits(8), "");
    }
}

fn build(gpa: Allocator, p: Params) !Builder {
    var builder = try Builder.init(.{
        .allocator = gpa,
        .name = "large_module",
        .triple = triple,
        .data_layout = data_layout,
        .strip = false,
    });
    errdefer builder.deinit();
    const b = &builder;
    var rng: Rng = .{ .state = 42 };
    const align8: Builder.Alignment = .fromByteUnits(8);

    // Debug info shared by every function.
    const files = try gpa.alloc(Builder.Metadata, p.files);
    defer gpa.free(files);
    for (files, 0..) |*file, k| {
        const name = try ms(b, "file{d}.gleam", .{k});
        const dir = try b.metadataString("/src/bench");
        file.* = try b.debugFile(name, dir);
    }
    const cu = try b.debugCompileUnit(files[0], try b.metadataString("gleam-bench"), null, null, .{ .optimized = false });
    try b.addNamedMetadata(try b.string("llvm.dbg.cu"), &.{cu});
    const debug_info_version = try flag(b, 2, "Debug Info Version", 3);
    const dwarf_version = try flag(b, 7, "Dwarf Version", 4);
    try b.addNamedMetadata(try b.string("llvm.module.flags"), &.{ debug_info_version, dwarf_version });
    const int_di = try b.debugSignedType(try b.metadataString("Int"), 64);
    const sub_ty = try b.debugSubroutineType(try b.metadataTuple(&.{ int_di, int_di, int_di }));
    const empty_expr = try b.debugExpression(&.{});

    // Types.
    const arr4 = try b.arrayType(4, .i64);
    const fn_ty = try b.fnType(.i64, &.{ .i64, .i64 }, .normal);

    // Globals: alternating `i64` scalars and internal `[4 x i64]` arrays.
    const globals = try gpa.alloc(Global, p.globals);
    defer gpa.free(globals);
    for (globals, 0..) |*slot, k| {
        const is_array = k % 2 == 1;
        const name = if (is_array) try b.strtabStringFmt("a{d}", .{k}) else try b.strtabStringFmt("g{d}", .{k});
        const ty: Builder.Type = if (is_array) arr4 else .i64;
        const variable = try b.addVariable(name, ty, .default);
        const init = if (is_array) init: {
            var elems: [4]Builder.Constant = undefined;
            for (&elems) |*elem| elem.* = try b.intConst(.i64, rng.belowI64(1000));
            break :init try b.arrayConst(arr4, &elems);
        } else try b.intConst(.i64, rng.belowI64(1_000_000));
        try variable.setInitializer(init, b);
        if (is_array) variable.ptrConst(b).global.setLinkage(.internal, b);
        if (k % 5 == 0) variable.setAlignment(.fromByteUnits(16), b);
        slot.* = .{ .variable = variable, .is_array = is_array };
    }

    // Function declarations first, so calls can go anywhere.
    const functions = try gpa.alloc(Builder.Function.Index, p.functions);
    defer gpa.free(functions);
    for (functions, 0..) |*slot, i| {
        const f = try b.addFunction(fn_ty, try b.strtabStringFmt("f{d}", .{i}), .default);
        if (i % 3 == 0) f.setLinkage(.internal, b);
        slot.* = f;
    }

    for (functions, 0..) |f, i_usize| {
        const i: u32 = @intCast(i_usize);
        const file = files[i % p.files];
        const base = 10 + (i / p.files) * (p.ops + 20);
        const sp = try b.debugSubprogram(file, try ms(b, "f{d}", .{i}), null, base, base, sub_ty, .{
            .di_flags = .{ .Prototyped = true },
            .sp_flags = .{ .Definition = true },
        }, cu);
        f.setSubprogram(sp, b);
        const p_n = try b.debugParameter(try b.metadataString("n"), file, sp, base, int_di, 1);
        const p_seed = try b.debugParameter(try b.metadataString("seed"), file, sp, base, int_di, 2);
        const v_slot = try b.debugLocalVar(try b.metadataString("slot"), file, sp, base + 1, int_di);
        const v_acc = try b.debugLocalVar(try b.metadataString("acc"), file, sp, base + 1, int_di);

        var wip = try Builder.WipFunction.init(b, .{ .function = f, .strip = false });
        defer wip.deinit();
        const entry = try wip.block(0, "entry");
        const loop = try wip.block(2, "loop");
        const c0 = try wip.block(1, "c0");
        const c1 = try wip.block(1, "c1");
        const c2 = try wip.block(1, "c2");
        const latch = try wip.block(4, "latch");
        const exit = try wip.block(1, "exit");
        const n = wip.arg(0);
        const seed = wip.arg(1);

        // entry: spill `seed` and describe both parameters.
        wip.cursor = .{ .block = entry };
        wip.debug_location = loc(base, 1, sp);
        try debugCall(&wip, .@"dbg.value", n, p_n, empty_expr);
        try debugCall(&wip, .@"dbg.value", seed, p_seed, empty_expr);
        const slot = try wip.alloca(.normal, .i64, .none, align8, .default, "slot");
        _ = try wip.store(.normal, seed, slot, align8);
        try debugCall(&wip, .@"dbg.declare", slot, v_slot, empty_expr);
        _ = try wip.br(loop);

        // loop: a long chain of random operations on `acc`.
        wip.cursor = .{ .block = loop };
        wip.debug_location = loc(base + 1, 3, sp);
        const i_phi = try wip.phi(.i64, "i");
        const acc_phi = try wip.phi(.i64, "acc");
        const iv = i_phi.toValue();
        var cur = acc_phi.toValue();
        var k: u32 = 0;
        while (k < p.ops) : (k += 1) {
            wip.debug_location = loc(base + 2 + k, 5, sp);
            const op = rng.below(16);
            const operand = switch (rng.below(4)) {
                0 => iv,
                1 => try b.intValue(.i64, rng.belowI64(1000) + 1),
                2 => try loadGlobal(&wip, &rng, globals, arr4),
                else => try wip.load(.normal, .i64, slot, align8, ""),
            };
            cur = switch (op) {
                0...2 => try wip.bin(.add, cur, operand, ""),
                3, 4 => try wip.bin(.sub, cur, operand, ""),
                5, 6 => try wip.bin(.mul, cur, operand, ""),
                7 => try wip.bin(.xor, cur, operand, ""),
                8 => try wip.bin(.@"and", cur, operand, ""),
                9 => try wip.bin(.@"or", cur, operand, ""),
                10...12 => shift: {
                    const mask = try b.intValue(.i64, 63);
                    const amount = try wip.bin(.@"and", operand, mask, "");
                    const tag: Builder.Function.Instruction.Tag = switch (op) {
                        10 => .shl,
                        11 => .lshr,
                        else => .ashr,
                    };
                    break :shift try wip.bin(tag, cur, amount, "");
                },
                13 => select: {
                    const less = try wip.icmp(.ult, cur, operand, "");
                    break :select try wip.select(.normal, less, cur, operand, "");
                },
                14 => ctpop: {
                    const count = try wip.callIntrinsic(.normal, .none, .ctpop, &.{.i64}, &.{cur}, "");
                    break :ctpop try wip.bin(.add, count, operand, "");
                },
                else => store: {
                    _ = try wip.store(.normal, cur, slot, align8);
                    break :store try wip.bin(.add, cur, operand, "");
                },
            };
            if (k % 16 == 15) try debugCall(&wip, .@"dbg.value", cur, v_acc, empty_expr);
        }
        wip.debug_location = loc(base + 2 + p.ops, 3, sp);
        const sel = try wip.bin(.urem, cur, try b.intValue(.i64, 4), "sel");
        var sw = try wip.@"switch"(sel, latch, 3, .none);
        for ([_]struct { i64, Builder.Function.Block.Index }{ .{ 0, c0 }, .{ 1, c1 }, .{ 2, c2 } }) |case| {
            try sw.addCase(try b.intConst(.i64, case[0]), case[1], &wip);
        }
        sw.finish(&wip);

        // c0: call a random function.
        wip.cursor = .{ .block = c0 };
        wip.debug_location = loc(base + 3 + p.ops, 5, sp);
        const callee = functions[@intCast(rng.below(p.functions))].toValue(b);
        const v0 = try wip.call(.normal, .ccc, .none, fn_ty, callee, &.{ cur, iv }, "call");
        _ = try wip.br(latch);

        // c1: max(cur, i).
        wip.cursor = .{ .block = c1 };
        wip.debug_location = loc(base + 4 + p.ops, 5, sp);
        const greater = try wip.icmp(.ugt, cur, iv, "");
        const v1 = try wip.select(.normal, greater, cur, iv, "max");
        _ = try wip.br(latch);

        // c2: reload the spill slot.
        wip.cursor = .{ .block = c2 };
        wip.debug_location = loc(base + 5 + p.ops, 5, sp);
        const v2 = try wip.load(.normal, .i64, slot, align8, "reload");
        _ = try wip.br(latch);

        // latch: merge, count, loop.
        wip.cursor = .{ .block = latch };
        wip.debug_location = loc(base + 6 + p.ops, 3, sp);
        const acc2 = try wip.phi(.i64, "acc2");
        acc2.finish(&.{ cur, v0, v1, v2 }, &.{ loop, c0, c1, c2 }, &wip);
        const next_i = try wip.bin(.add, iv, try b.intValue(.i64, 1), "next_i");
        const more = try wip.icmp(.ult, next_i, n, "more");
        _ = try wip.brCond(more, loop, exit, .none);
        i_phi.finish(&.{ try b.intValue(.i64, 0), next_i }, &.{ entry, latch }, &wip);
        acc_phi.finish(&.{ seed, acc2.toValue() }, &.{ entry, latch }, &wip);

        // exit
        wip.cursor = .{ .block = exit };
        wip.debug_location = loc(base + 7 + p.ops, 3, sp);
        _ = try wip.ret(acc2.toValue());
        try wip.finish();
    }

    // A custom named metadata list: (name, index) for every 64th function.
    var tags: std.ArrayList(Builder.Metadata) = .empty;
    defer tags.deinit(gpa);
    var i: u32 = 0;
    while (i < p.functions) : (i += 64) {
        const name = (try ms(b, "f{d}", .{i})).toMetadata();
        const index = try b.metadataConstant(try b.intConst(.i32, i));
        try tags.append(gpa, try b.metadataTuple(&.{ name, index }));
    }
    try b.addNamedMetadata(try b.string("bench.functions"), tags.items);

    return builder;
}

fn fnv1a(bytes: []const u8) u64 {
    var hash: u64 = 0xcbf29ce484222325;
    for (bytes) |byte| hash = (hash ^ byte) *% 0x100000001b3;
    return hash;
}

const Sample = struct {
    build: u64,
    print: u64,
    bitcode: u64,
};

fn nanosSince(io: std.Io, start: std.Io.Timestamp) u64 {
    return @intCast(start.durationTo(std.Io.Timestamp.now(io, .awake)).nanoseconds);
}

fn mib(bytes: u64) f64 {
    return @as(f64, @floatFromInt(bytes)) / (1024.0 * 1024.0);
}

fn printText(gpa: Allocator, b: *Builder) !std.Io.Writer.Allocating {
    var aw: std.Io.Writer.Allocating = .init(gpa);
    errdefer aw.deinit();
    try b.print(&aw.writer);
    return aw;
}

fn phase(out: *std.Io.Writer, name: []const u8, times: []u64) !void {
    std.mem.sort(u64, times, {}, std.sort.asc(u64));
    const ns_per_ms: f64 = std.time.ns_per_ms;
    try out.print("{s:<12} {d:>11.2} {d:>11.2}\n", .{
        name,
        @as(f64, @floatFromInt(times[times.len / 2])) / ns_per_ms,
        @as(f64, @floatFromInt(times[0])) / ns_per_ms,
    });
}

pub fn main(init: std.process.Init) !void {
    const io = init.io;
    const arena = init.arena.allocator();
    const args = try init.minimal.args.toSlice(arena);
    const gpa = Counting.allocator;

    var iterations: usize = 10;
    var write_dir: ?[]const u8 = null;
    var p = full;
    var a: usize = 1;
    while (a < args.len) : (a += 1) {
        if (std.mem.eql(u8, args[a], "--iterations")) {
            a += 1;
            iterations = try std.fmt.parseInt(usize, args[a], 10);
        } else if (std.mem.eql(u8, args[a], "--write")) {
            a += 1;
            write_dir = args[a];
        } else if (std.mem.eql(u8, args[a], "--small")) {
            p = small;
        } else {
            std.debug.print("usage: {s} [--iterations N] [--write DIR] [--small]\n", .{args[0]});
            std.process.exit(2);
        }
    }

    var stdout_buffer: [4096]u8 = undefined;
    var stdout_writer = std.Io.File.stdout().writer(io, &stdout_buffer);
    const out = &stdout_writer.interface;

    // One untimed run for the outputs and module statistics.
    {
        var b = try build(gpa, p);
        defer b.deinit();
        var text = try printText(gpa, &b);
        defer text.deinit();
        const words = try b.toBitcode(gpa, producer);
        defer gpa.free(words);
        const bytes = try gpa.alloc(u8, words.len * 4);
        defer gpa.free(bytes);
        for (words, 0..) |word, w| std.mem.writeInt(u32, bytes[w * 4 ..][0..4], word, .little);
        var instructions: usize = 0;
        for (b.functions.items) |function| instructions += function.instructions.len;
        try out.print("large_module (zig, {s}): functions={d} globals={d} ops={d} files={d} iterations={d}\n", .{
            @tagName(@import("builtin").mode), p.functions, p.globals, p.ops, p.files, iterations,
        });
        try out.print("module: {d} globals ({d} functions incl. intrinsics, {d} variables), {d} instructions, " ++
            "{d} types, {d} constants, {d} metadata items\n", .{
            b.globals.count(),
            b.functions.items.len,
            b.variables.items.len,
            instructions,
            b.type_items.items.len,
            b.constant_items.len,
            b.metadata_items.len,
        });
        try out.print("output: text {d} bytes (fnv1a {x:0>16}), bitcode {d} bytes (fnv1a {x:0>16})\n", .{
            text.written().len, fnv1a(text.written()), bytes.len, fnv1a(bytes),
        });
        if (write_dir) |dir_path| {
            const cwd = std.Io.Dir.cwd();
            try cwd.createDirPath(io, dir_path);
            var dir = try cwd.openDir(io, dir_path, .{});
            defer dir.close(io);
            try dir.writeFile(io, .{ .sub_path = "zig.ll", .data = text.written() });
            try dir.writeFile(io, .{ .sub_path = "zig.bc", .data = bytes });
        }
    }

    const samples = try arena.alloc(Sample, iterations);
    for (samples) |*sample| {
        const t0 = std.Io.Timestamp.now(io, .awake);
        var b = try build(gpa, p);
        defer b.deinit();
        sample.build = nanosSince(io, t0);
        const t1 = std.Io.Timestamp.now(io, .awake);
        var text = try printText(gpa, &b);
        defer text.deinit();
        sample.print = nanosSince(io, t1);
        const t2 = std.Io.Timestamp.now(io, .awake);
        const words = try b.toBitcode(gpa, producer);
        defer gpa.free(words);
        sample.bitcode = nanosSince(io, t2);
    }

    // One more run, counting heap bytes.
    var peak_build: usize = 0;
    var peak: usize = 0;
    {
        Counting.live = 0;
        Counting.peak = 0;
        Counting.counting = true;
        defer Counting.counting = false;
        var b = try build(gpa, p);
        defer b.deinit();
        peak_build = @intCast(Counting.peak);
        var text = try printText(gpa, &b);
        defer text.deinit();
        const words = try b.toBitcode(gpa, producer);
        defer gpa.free(words);
        peak = @intCast(Counting.peak);
    }

    const times = try arena.alloc(u64, iterations);
    try out.print("phase          median ms      min ms\n", .{});
    for (samples, times) |s, *t| t.* = s.build;
    try phase(out, "build", times);
    for (samples, times) |s, *t| t.* = s.print;
    try phase(out, "print", times);
    for (samples, times) |s, *t| t.* = s.bitcode;
    try phase(out, "to_bitcode", times);
    for (samples, times) |s, *t| t.* = s.build + s.print + s.bitcode;
    try phase(out, "total", times);
    try out.print("peak live heap: build {d:.1} MiB, build+print+to_bitcode {d:.1} MiB\n", .{ mib(peak_build), mib(peak) });
    const usage = std.posix.getrusage(std.posix.rusage.SELF);
    try out.print("max RSS: {d:.1} MiB\n", .{mib(@as(u64, @intCast(usage.maxrss)) * 1024)});
    try out.flush();
}
