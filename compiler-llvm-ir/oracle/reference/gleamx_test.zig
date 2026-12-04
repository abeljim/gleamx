//! Tests for the gleamx fixes to the reference that no oracle golden can pin
//! (see "gleamx fixes" in `UPSTREAM.md`). The Rust port has the same tests.
const std = @import("std");
const Builder = @import("Builder.zig");

/// The unnamed id of `variable`'s global, or null when it has a name.
fn anonId(variable: Builder.Variable.Index, builder: *const Builder) ?u32 {
    const name = variable.ptrConst(builder).global.name(builder);
    return if (name.isAnon()) @backingInt(name) else null;
}

fn expectName(variable: Builder.Variable.Index, builder: *const Builder, expected: []const u8) !void {
    const name = variable.ptrConst(builder).global.name(builder);
    try std.testing.expectEqualStrings(expected, name.slice(builder).?);
}

// Mirrors `take_name_leaves_donor_unnamed` in `src/builder/global.rs`.
test "gleamx fix: takeName leaves the donor unnamed and keeps unnamed ids dense" {
    var b = try Builder.init(.{ .allocator = std.testing.allocator, .strip = true });
    defer b.deinit();

    const a = try b.addVariable(try b.strtabString("a"), .i32, .default);
    const anon = try b.addVariable(.empty, .i32, .default);
    const taker = try b.addVariable(try b.strtabString("taker"), .i32, .default);
    try std.testing.expectEqual(@as(?u32, 0), anonId(anon, &b));

    // A named donor: the donor gets the next id, the receiver its name.
    try taker.ptrConst(&b).global.takeName(a.ptrConst(&b).global, &b);
    try std.testing.expectEqual(@as(?u32, 1), anonId(a, &b));
    try std.testing.expectEqual(@as(?u32, 0), anonId(anon, &b));
    try expectName(taker, &b, "a");

    // An unnamed donor: both end up unnamed; the donor keeps its id.
    try taker.ptrConst(&b).global.takeName(anon.ptrConst(&b).global, &b);
    try std.testing.expectEqual(@as(?u32, 1), anonId(a, &b));
    try std.testing.expectEqual(@as(?u32, 0), anonId(anon, &b));
    try std.testing.expectEqual(@as(?u32, 2), anonId(taker, &b));

    // An unnamed receiver: its id is released and the last id moves into it
    // (upstream's recursive rename underflowed `next_unnamed_global` here).
    const x = try b.addVariable(try b.strtabString("x"), .i32, .default);
    try anon.ptrConst(&b).global.takeName(x.ptrConst(&b).global, &b);
    try std.testing.expectEqual(@as(?u32, 1), anonId(a, &b));
    try expectName(anon, &b, "x");
    try std.testing.expectEqual(@as(?u32, 2), anonId(taker, &b));
    try std.testing.expectEqual(@as(?u32, 0), anonId(x, &b));
    try std.testing.expectEqual(@as(u32, 3), @backingInt(b.next_unnamed_global));
}

// Mirrors `print_numbers_unnamed_globals_in_print_order` in `src/builder/global.rs`.
test "gleamx fix: print numbers unnamed globals in print order without renaming them" {
    var b = try Builder.init(.{ .allocator = std.testing.allocator, .strip = true });
    defer b.deinit();

    const f = try b.addFunction(try b.fnType(.void, &.{}, .normal), .empty, .default);
    const late = try b.addVariable(.empty, .i32, .default);
    const named = try b.addVariable(try b.strtabString("named"), .ptr, .default);
    try named.setInitializer(f.toConst(&b), &b);
    try std.testing.expectEqual(@as(?u32, 1), anonId(late, &b));

    var aw: std.Io.Writer.Allocating = .init(std.testing.allocator);
    defer aw.deinit();
    try b.print(&aw.writer);
    // The variable prints first, so it is `@0` and the function `@1`.
    try std.testing.expect(std.mem.indexOf(u8, aw.written(), "@0 = external global i32\n") != null);
    try std.testing.expect(std.mem.indexOf(u8, aw.written(), "@named = global ptr @1\n") != null);
    try std.testing.expect(std.mem.indexOf(u8, aw.written(), "declare void @1()") != null);
    // The ids `addGlobal` assigned are unchanged, and the numbering is gone.
    try std.testing.expectEqual(@as(?u32, 1), anonId(late, &b));
    try std.testing.expectEqual(@as(usize, 0), b.print_global_slots.len);
}

// Mirrors `is_sized_visited_only_reports_recursion_as_unsized` in `src/builder/types.rs`.
test "gleamx fix: isSized only reports a struct that contains itself as unsized" {
    var b = try Builder.init(.{ .allocator = std.testing.allocator, .strip = true });
    defer b.deinit();

    const s = try b.structType(.normal, &.{.i8});
    const pair = try b.structType(.normal, &.{ s, s });
    try std.testing.expect(try pair.isSized(&b));
    const named_pair = try b.opaqueType(try b.string("Pair"));
    b.namedTypeSetBody(named_pair, pair);
    try std.testing.expect(try (try b.structType(.@"packed", &.{ named_pair, s, pair })).isSized(&b));
    try std.testing.expect(try (try b.arrayType(3, pair)).isSized(&b));

    // A struct that contains itself is still unsized.
    const recursive = try b.opaqueType(try b.string("Recursive"));
    b.namedTypeSetBody(recursive, try b.structType(.normal, &.{ .i8, recursive }));
    try std.testing.expect(!try recursive.isSized(&b));
    try std.testing.expect(!try (try b.structType(.normal, &.{ s, recursive })).isSized(&b));
}
