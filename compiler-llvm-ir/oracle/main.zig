//! Differential-test oracle for `compiler-llvm-ir`.
//!
//! Builds every case in `cases.zig` with the reference builder
//! (`reference/Builder.zig`) and writes, for each case `<name>`:
//!
//!   <out_dir>/<name>.ll  -- `Builder.print` (via `printToFilePath`)
//!   <out_dir>/<name>.bc  -- `Builder.toBitcode`, as little-endian bytes
//!
//! Usage:
//!   main <out_dir> [case...]   write the goldens (all cases, or the named ones)
//!   main --list                print the case names, one per line

const std = @import("std");
const Builder = @import("reference/Builder.zig");
const cases = @import("cases.zig");

/// Producer recorded in the bitcode IDENTIFICATION block. The Rust side must
/// pass the same value.
pub const producer: Builder.Producer = .{
    .name = "gleam-llvm-ir-oracle",
    .version = .{ .major = 1, .minor = 0, .patch = 0 },
};

pub fn main(init: std.process.Init) !void {
    const io = init.io;
    const gpa = init.gpa;
    const args = try init.minimal.args.toSlice(init.arena.allocator());

    var stdout_buffer: [4096]u8 = undefined;
    var stdout_writer = std.Io.File.stdout().writer(io, &stdout_buffer);
    const stdout = &stdout_writer.interface;

    if (args.len == 2 and std.mem.eql(u8, args[1], "--list")) {
        for (cases.all) |case| try stdout.print("{s}\n", .{case.name});
        try stdout.flush();
        return;
    }
    if (args.len < 2) {
        std.debug.print("usage: {s} <out_dir> [case...] | --list\n", .{args[0]});
        std.process.exit(2);
    }

    const out_path = args[1];
    const filters = args[2..];
    for (filters) |filter| {
        for (cases.all) |case| {
            if (std.mem.eql(u8, case.name, filter)) break;
        } else {
            std.debug.print("unknown case: {s}\n", .{filter});
            std.process.exit(2);
        }
    }

    const cwd = std.Io.Dir.cwd();
    try cwd.createDirPath(io, out_path);
    var out_dir = try cwd.openDir(io, out_path, .{});
    defer out_dir.close(io);

    var written: usize = 0;
    for (cases.all) |case| {
        if (filters.len > 0) {
            for (filters) |filter| {
                if (std.mem.eql(u8, case.name, filter)) break;
            } else continue;
        }

        var builder = try case.build(gpa);
        defer builder.deinit();

        // Text first, then bitcode (the Rust side must use the same order).
        // `printToFilePath` is `print` into a file.
        var name_buf: [256]u8 = undefined;
        try builder.printToFilePath(io, out_dir, try std.fmt.bufPrint(&name_buf, "{s}.ll", .{case.name}));

        const words = try builder.toBitcode(gpa, producer);
        defer gpa.free(words);
        const bytes = try gpa.alloc(u8, words.len * 4);
        defer gpa.free(bytes);
        for (words, 0..) |word, i| std.mem.writeInt(u32, bytes[i * 4 ..][0..4], word, .little);

        try out_dir.writeFile(io, .{
            .sub_path = try std.fmt.bufPrint(&name_buf, "{s}.bc", .{case.name}),
            .data = bytes,
        });
        written += 1;
    }
    try stdout.print("wrote {d} case(s) to {s}\n", .{ written, out_path });
    try stdout.flush();
}
