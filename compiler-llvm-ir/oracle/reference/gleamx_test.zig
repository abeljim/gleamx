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
