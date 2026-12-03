//! `zig build run -- <out_dir> [case...]` runs the oracle;
//! `zig build test` runs the reference builder's tests.
//! `regenerate.sh` is the usual entry point.
const std = @import("std");

pub fn build(b: *std.Build) void {
    const target = b.standardTargetOptions(.{});
    const optimize = b.standardOptimizeOption(.{});

    const exe = b.addExecutable(.{
        .name = "oracle",
        .root_module = b.createModule(.{
            .root_source_file = b.path("main.zig"),
            .target = target,
            .optimize = optimize,
        }),
    });
    b.installArtifact(exe);

    const run = b.addRunArtifact(exe);
    run.addPassthruArgs();
    b.step("run", "Run the oracle").dependOn(&run.step);

    const tests = b.addTest(.{
        .root_module = b.createModule(.{
            .root_source_file = b.path("reference/mod.zig"),
            .target = target,
            .optimize = optimize,
        }),
    });
    b.step("test", "Run the reference builder's tests").dependOn(&b.addRunArtifact(tests).step);
}
