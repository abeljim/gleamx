//! Registry of oracle cases.
//!
//! Every `pub fn` in the area files below is a case. Its name is the case
//! name (and the golden file stem); it takes an allocator and returns the
//! finished `Builder`. Cases run in the order the areas are listed here and,
//! within an area, in declaration order. `cases.txt` lists the same names.

const std = @import("std");
const Builder = @import("reference/Builder.zig");

const areas = .{
    @import("cases/module.zig"),
    @import("cases/globals.zig"),
    @import("cases/types.zig"),
    @import("cases/attributes.zig"),
    @import("cases/constants.zig"),
    @import("cases/instructions.zig"),
    @import("cases/intrinsics.zig"),
    @import("cases/debug.zig"),
    @import("cases/combined.zig"),
};

pub const Case = struct {
    name: []const u8,
    build: *const fn (std.mem.Allocator) anyerror!Builder,
};

pub const all: []const Case = blk: {
    @setEvalBranchQuota(100_000);
    var list: []const Case = &.{};
    for (areas) |area| {
        for (@typeInfo(area).@"struct".decl_names) |decl_name| {
            const build = struct {
                fn build(gpa: std.mem.Allocator) anyerror!Builder {
                    return @field(area, decl_name)(gpa);
                }
            }.build;
            list = list ++ [_]Case{.{ .name = decl_name, .build = &build }};
        }
    }
    break :blk list;
};
