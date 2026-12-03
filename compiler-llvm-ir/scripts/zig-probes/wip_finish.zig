//! Reference data for the `finish_matches_zig_*` tests in
//! `src/builder/wip.rs`: builds three functions with upstream
//! `std.zig.llvm.Builder` and prints each finished `Function`.
//! Run with `../tools/zig/zig run scripts/zig-probes/wip_finish.zig`
//! (Zig 0.17.1) from the crate directory.

const std = @import("std");
const Builder = @import("llvm_builder");
const print = std.debug.print;

fn printName(b: *Builder, s: Builder.String) void {
    if (s == .none) {
        print("none", .{});
    } else if (s.slice(b)) |bytes| {
        print("\"{s}\"", .{bytes});
    } else {
        print("%{d}", .{@backingInt(s)});
    }
}

fn dump(b: *Builder, fi: Builder.Function.Index) void {
    const f = fi.ptrConst(b);
    const n = f.instructions.len;
    print("strip {}\n", .{f.strip});
    print("blocks:", .{});
    for (f.blocks) |blk| print(" {d}", .{@backingInt(blk.instruction)});
    print("\n", .{});
    const tags = f.instructions.items(.tag);
    const datas = f.instructions.items(.data);
    // Mask the `undefined` padding bits of packed info words.
    const extra = std.heap.page_allocator.dupe(u32, f.extra) catch unreachable;
    const mai_mask: u32 = (1 << 19) - 1;
    for (0..n) |i| switch (tags[i]) {
        .load, .@"load atomic", .store, .@"store atomic", .cmpxchg, .@"cmpxchg weak", .atomicrmw => extra[datas[i]] &= mai_mask,
        .call, .@"call fast", .@"musttail call", .@"musttail call fast", .@"notail call", .@"notail call fast", .@"tail call", .@"tail call fast" => extra[datas[i]] &= (1 << 11) - 1,
        .alloca, .@"alloca inalloca" => extra[datas[i] + 2] &= (1 << 30) - 1,
        else => {},
    };
    for (0..n) |i| {
        print("{d} {s} ", .{ i, @tagName(tags[i]) });
        switch (tags[i]) {
            .@"ret void", .@"unreachable" => print("U", .{}),
            .fence => print("{d}", .{datas[i] & mai_mask}),
            else => print("{d}", .{datas[i]}),
        }
        print(" v{d} ", .{f.value_indices[i]});
        printName(b, f.names[i]);
        if (f.debug_locations.get(@fromBackingInt(@intCast(i)))) |dl| switch (dl) {
            .no_location => print(" @none", .{}),
            .location => |l| print(" @{d}:{d}", .{ l.line, l.column }),
        };
        print("\n", .{});
    }
    print("extra:", .{});
    for (extra) |w| print(" {d}", .{w});
    print("\n", .{});
    print("debug_values:", .{});
    for (f.debug_values) |d| print(" {d}", .{@backingInt(d)});
    print("\n", .{});
}

fn loc(line: u32, column: u32) Builder.DebugLocation {
    return .{ .location = .{ .line = line, .column = column, .scope = .none, .inlined_at = .none } };
}

pub fn main() !void {
    const gpa = std.heap.page_allocator;
    var b = try Builder.init(.{ .allocator = gpa, .strip = true });
    defer b.deinit();

    const v4i32 = try b.vectorType(.normal, 4, .i32);
    const v4f = try b.vectorType(.normal, 4, .float);
    const s_ty = try b.structType(.normal, &.{ .i32, .i64 });
    const a4 = Builder.Alignment.fromByteUnits(4);

    // Function A: every non-phi instruction, names, debug info, cursor insertion.
    {
        const ty = try b.fnType(.i32, &.{ .i32, .i32, .ptr, .float, v4i32, s_ty, .ptr, .i1, v4f }, .normal);
        const fi = try b.addFunction(ty, try b.strtabString("fa"), .default);
        var wip = try Builder.WipFunction.init(&b, .{ .function = fi, .strip = false });
        defer wip.deinit();
        const a = wip.arg(0);
        const bb = wip.arg(1);
        const p = wip.arg(2);
        const f = wip.arg(3);
        const v = wip.arg(4);
        const s = wip.arg(5);
        const callee = wip.arg(6);
        const c = wip.arg(7);
        const vf = wip.arg(8);

        const entry = try wip.block(0, "entry");
        const next = try wip.block(1, "next");
        const other = try wip.block(1, "other");
        const join = try wip.block(2, "join");
        const last = try wip.block(2, "last");

        wip.cursor = .{ .block = entry };
        wip.debug_location = loc(1, 1);
        const x = try wip.bin(.add, a, bb, "x");
        const x1 = try wip.bin(.@"add nsw", x, bb, "x");
        _ = try wip.bin(.sub, x1, a, "");
        wip.debug_location = loc(2, 5);
        _ = try wip.bin(.@"mul nuw", a, bb, "x.1");
        _ = try wip.bin(.@"and", a, bb, "m");
        _ = try wip.bin(.@"or", a, bb, "m");
        _ = try wip.bin(.xor, a, bb, "m");
        _ = try wip.bin(.@"shl nsw", a, bb, "");
        _ = try wip.bin(.@"lshr exact", a, bb, "");
        _ = try wip.bin(.ashr, a, bb, "");
        _ = try wip.bin(.@"udiv exact", a, bb, "");
        _ = try wip.bin(.sdiv, a, bb, "");
        _ = try wip.bin(.urem, a, bb, "");
        _ = try wip.bin(.srem, a, bb, "");
        _ = try wip.bin(.@"fadd fast", f, f, "fl");
        _ = try wip.bin(.fsub, f, f, "fl");
        _ = try wip.bin(.fmul, vf, vf, "fl");
        _ = try wip.bin(.@"fdiv fast", f, f, "");
        _ = try wip.bin(.frem, f, f, "");
        _ = try wip.un(.fneg, f, "neg");
        _ = try wip.un(.@"fneg fast", vf, "neg");
        _ = try wip.icmp(.eq, a, bb, "cmp");
        _ = try wip.icmp(.slt, v, v, "cmp");
        _ = try wip.fcmp(.fast, .olt, f, f, "cmp");
        _ = try wip.fcmp(.normal, .ord, vf, vf, "");
        _ = try wip.extractElement(v, a, "ee");
        _ = try wip.insertElement(v, a, bb, "ie");
        _ = try wip.shuffleVector(v, v, v, "sv");
        const ev = try wip.extractValue(s, &.{1}, "ev");
        _ = try wip.insertValue(s, ev, &.{1}, "iv");
        _ = try wip.alloca(.normal, .i32, .none, a4, .default, "al");
        _ = try wip.alloca(.inalloca, .i64, a, .default, .default, "al");
        _ = try wip.load(.normal, .i32, p, a4, "ld");
        _ = try wip.loadAtomic(.@"volatile", .i32, p, .singlethread, .acquire, a4, "ld");
        _ = try wip.store(.normal, a, p, a4);
        _ = try wip.storeAtomic(.@"volatile", a, p, .system, .seq_cst, .default);
        _ = try wip.fence(.singlethread, .release);
        _ = try wip.cmpxchg(.weak, .@"volatile", p, a, bb, .system, .acq_rel, .acquire, a4, "cx");
        _ = try wip.cmpxchg(.strong, .normal, p, a, bb, .singlethread, .seq_cst, .monotonic, .default, "cx");
        _ = try wip.atomicrmw(.normal, .add, p, a, .system, .monotonic, .default, "rmw");
        _ = try wip.atomicrmw(.@"volatile", .xchg, p, f, .singlethread, .seq_cst, a4, "rmw");
        _ = try wip.gep(.inbounds, .i32, p, &.{ a, bb }, "g");
        _ = try wip.gep(.normal, .i32, p, &.{v}, "g");
        const t = try wip.cast(.trunc, a, .i8, "t");
        _ = try wip.cast(.@"trunc nuw nsw", a, .i16, "t");
        _ = try wip.cast(.zext, t, .i32, "z");
        _ = try wip.cast(.sext, t, .i64, "z");
        _ = try wip.cast(.bitcast, a, .i32, "same");
        _ = try wip.cast(.ptrtoint, p, .i64, "pi");
        _ = try wip.cast(.inttoptr, a, .ptr, "ip");
        _ = try wip.cast(.addrspacecast, p, .@"ptr addrspace(4)", "asc");
        _ = try wip.cast(.fptosi, f, .i32, "");
        _ = try wip.cast(.sitofp, a, .float, "");
        _ = try wip.cast(.fpext, f, .double, "");
        _ = try wip.select(.normal, c, a, bb, "sel");
        _ = try wip.select(.fast, c, f, f, "sel");
        const fn1 = try b.fnType(.i32, &.{.i32}, .normal);
        const r = try wip.call(.normal, .default, .none, fn1, callee, &.{a}, "r");
        const fn_void = try b.fnType(.void, &.{ .i32, .ptr }, .normal);
        _ = try wip.call(.tail, .fastcc, .none, fn_void, callee, &.{ r, p }, "ignored");
        const fn_va = try b.fnType(.void, &.{.i32}, .vararg);
        _ = try wip.call(.musttail_fast, .default, .none, fn_va, callee, &.{ a, bb, f }, "");
        _ = try wip.call(.notail, .default, .none, fn1, callee, &.{a}, "nt");
        _ = try wip.vaArg(p, .i32, "va");
        const dv0 = try wip.debugValue(x);
        const dv1 = try wip.debugValue(x);
        const dv2 = try wip.debugValue(a);
        print("debug values: {d} {d} {d}\n", .{ @as(u32, @bitCast(dv0)), @as(u32, @bitCast(dv1)), @as(u32, @bitCast(dv2)) });
        _ = try wip.br(next);

        wip.cursor = .{ .block = entry, .instruction = 1 };
        wip.debug_location = loc(9, 9);
        _ = try wip.bin(.add, a, a, "early");
        wip.debug_location = .no_location;

        wip.cursor = .{ .block = next };
        _ = try wip.brCond(c, join, other, .none);

        wip.cursor = .{ .block = other };
        _ = try wip.indirectbr(p, &.{ join, last });

        wip.cursor = .{ .block = join };
        wip.debug_location = loc(4, 2);
        const sw = try wip.@"switch"(a, last, 0, .none);
        sw.finish(&wip);

        wip.cursor = .{ .block = last };
        _ = try wip.ret(a);

        try wip.finish();
        print("== fa\n", .{});
        dump(&b, fi);
    }

    // Function B: strip mode.
    {
        const ty = try b.fnType(.void, &.{ .i32, .ptr, .i1 }, .normal);
        const fi = try b.addFunction(ty, try b.strtabString("fb"), .default);
        var wip = try Builder.WipFunction.init(&b, .{ .function = fi, .strip = true });
        defer wip.deinit();
        const a = wip.arg(0);
        const p = wip.arg(1);
        const c = wip.arg(2);
        const entry = try wip.block(0, "entry");
        const dead = try wip.block(1, "dead");
        const done = try wip.block(1, "done");
        wip.cursor = .{ .block = entry };
        wip.debug_location = loc(1, 1);
        const x = try wip.bin(.add, a, a, "named");
        _ = try wip.store(.normal, x, p, .default);
        const fn_void = try b.fnType(.void, &.{.i32}, .normal);
        _ = try wip.call(.normal, .default, .none, fn_void, p, &.{x}, "n");
        const fn1 = try b.fnType(.i32, &.{.i32}, .normal);
        _ = try wip.call(.normal, .default, .none, fn1, p, &.{x}, "n");
        const dv = try wip.debugValue(x);
        print("strip debug value: {d}\n", .{@as(u32, @bitCast(dv))});
        _ = try wip.brCond(c, dead, done, .unpredictable);
        wip.cursor = .{ .block = dead };
        _ = try wip.@"unreachable"();
        wip.cursor = .{ .block = done };
        _ = try wip.retVoid();
        try wip.finish();
        print("== fb\n", .{});
        dump(&b, fi);
    }

    // Function C: phi, switch cases, branch weights, memory intrinsics,
    // constant operands.
    {
        const ty = try b.fnType(.i32, &.{ .i32, .ptr, .i1 }, .normal);
        const fi = try b.addFunction(ty, try b.strtabString("fc"), .default);
        var wip = try Builder.WipFunction.init(&b, .{ .function = fi, .strip = false });
        defer wip.deinit();
        const a = wip.arg(0);
        const p = wip.arg(1);
        const c = wip.arg(2);
        const entry = try wip.block(0, "entry");
        const left = try wip.block(2, "left");
        const right = try wip.block(1, "right");
        const merge = try wip.block(4, "merge");
        wip.cursor = .{ .block = entry };
        _ = try wip.callMemCpy(p, a4, p, .default, a, .normal, false);
        _ = try wip.callMemCpy(p, a4, p, a4, a, .@"volatile", true);
        _ = try wip.callMemMove(p, .default, p, a4, a, .normal);
        _ = try wip.callMemSet(p, a4, try b.intValue(.i8, 0), a, .@"volatile", false);
        const k = try wip.bin(.add, a, try b.intValue(.i32, 7), "k");
        _ = try wip.callIntrinsicAssumeCold();
        const dvc = try wip.debugValue(try b.intValue(.i32, 3));
        print("const debug value: {d}\n", .{@as(u32, @bitCast(dvc))});
        _ = try wip.brCond(c, left, right, .then_likely);
        wip.cursor = .{ .block = right };
        var sw = try wip.@"switch"(k, merge, 2, .unpredictable);
        try sw.addCase(try b.intConst(.i32, 1), left, &wip);
        try sw.addCase(try b.intConst(.i32, 2), merge, &wip);
        sw.finish(&wip);
        wip.cursor = .{ .block = left };
        const lp = try wip.phi(.i32, "lp");
        _ = try wip.brCond(c, merge, merge, .else_likely);
        lp.finish(&.{ a, k }, &.{ entry, right }, &wip);
        wip.cursor = .{ .block = merge };
        const mp = try wip.phiFast(.i32, "");
        mp.finish(&.{ k, k, lp.toValue(), lp.toValue() }, &.{ right, right, left, left }, &wip);
        _ = try wip.ret(mp.toValue());
        try wip.finish();
        print("== fc\n", .{});
        dump(&b, fi);
    }
}
