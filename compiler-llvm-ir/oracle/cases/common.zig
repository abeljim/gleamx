//! Shared settings for the oracle cases.

const std = @import("std");
const Builder = @import("../reference/Builder.zig");

/// Target triple used by every case that does not test target handling.
pub const triple = "x86_64-unknown-linux-gnu";
/// Data layout used by every case that does not test target handling
/// (Clang's x86_64-linux layout).
pub const data_layout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128";

/// A builder for case `name` with the standard triple and data layout and
/// debug info enabled (`strip = false`), so values keep their names.
pub fn init(gpa: std.mem.Allocator, name: []const u8) std.mem.Allocator.Error!Builder {
    return Builder.init(.{
        .allocator = gpa,
        .name = name,
        .triple = triple,
        .data_layout = data_layout,
        .strip = false,
    });
}
