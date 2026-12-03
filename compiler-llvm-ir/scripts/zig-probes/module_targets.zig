//! The `std.Target` values the oracle's `module_target_*` cases build
//! (`.{ .cpu = .baseline(arch, os), .os = tag.defaultVersionRange(arch, abi),
//! .abi, .ofmt }`), as the Rust `Target` model holds them: the tagged OS
//! version range and the names of every feature the baseline CPU enables
//! (dependencies included). `tests/golden_misc.rs` transcribes this output.

const std = @import("std");

fn dump(name: []const u8, arch: std.Target.Cpu.Arch, tag: std.Target.Os.Tag, abi: std.Target.Abi, ofmt: std.Target.ObjectFormat) void {
    const os = tag.defaultVersionRange(arch, abi);
    const target: std.Target = .{ .cpu = .baseline(arch, os), .os = os, .abi = abi, .ofmt = ofmt };
    std.debug.print("== {s}\n", .{name});
    std.debug.print("cpu model {s}\n", .{target.cpu.model.name});
    switch (target.os.versionRange()) {
        .none => std.debug.print("range none\n", .{}),
        .semver => |r| std.debug.print("range semver {f} {f}\n", .{ r.min, r.max }),
        .hurd => |r| std.debug.print("range hurd {f} {f} glibc {f}\n", .{ r.range.min, r.range.max, r.glibc }),
        .linux => |r| std.debug.print("range linux {f} {f} glibc {f} android {d}\n", .{ r.range.min, r.range.max, r.glibc, r.android }),
        .windows => |r| std.debug.print("range windows 0x{x} 0x{x}\n", .{ @intFromEnum(r.min), @intFromEnum(r.max) }),
    }
    var n: usize = 0;
    for (arch.allFeaturesList(), 0..) |feature, i| {
        if (target.cpu.features.isEnabled(@intCast(i))) {
            std.debug.print("\"{s}\", ", .{feature.name});
            n += 1;
        }
    }
    std.debug.print("\n({d} features)\n", .{n});
}

pub fn main() void {
    dump("x86_64_linux_gnu", .x86_64, .linux, .gnu, .elf);
    dump("aarch64_macos", .aarch64, .macos, .none, .macho);
    dump("wasm32_wasi", .wasm32, .wasi, .musl, .wasm);
    dump("x86_windows_msvc", .x86, .windows, .msvc, .coff);
    dump("riscv64_linux_musl", .riscv64, .linux, .musl, .elf);
    dump("amdgcn_amdhsa", .amdgcn, .amdhsa, .none, .elf);
}
