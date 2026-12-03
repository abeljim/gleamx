//! Shared settings for the cases (upstream Builder: target-derived triple and
//! data layout for x86_64-linux-gnu).

const std = @import("std");
const Builder = std.zig.llvm.Builder;

pub var the_target: std.Target = undefined;

pub fn setup() void {
    const os = std.Target.Os.Tag.linux.defaultVersionRange(.x86_64, .gnu);
    the_target = .{
        .cpu = .baseline(.x86_64, os),
        .os = os,
        .abi = .gnu,
        .ofmt = .elf,
    };
}

pub fn init(gpa: std.mem.Allocator, name: []const u8) std.mem.Allocator.Error!Builder {
    return Builder.init(.{
        .allocator = gpa,
        .name = name,
        .target = &the_target,
        .strip = false,
    });
}
