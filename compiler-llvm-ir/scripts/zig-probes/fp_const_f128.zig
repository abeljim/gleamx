//! Reference values for `ComptimeFloat` and `Builder::fp_const_f128`: for
//! each Zig float literal, the `comptime_float` (`f128`) bits, the bits
//! `std.fmt.parseFloat(f128, ...)` gives for its text, its coercions to
//! `f16`/`f32`/`f64`/`f80`, and the constants `fpConst` stores for every float
//! type but `bfloat` (whose constructor requires an exact `bfloat`).
//!
//! Run from `compiler-llvm-ir/`:
//!   scripts/zig-probes/run.sh scripts/zig-probes/fp_const_f128.zig \
//!     2> scripts/zig-probes/fp_const_f128.expected
//! The Rust test `fp_const_f128_matches_zig` (src/builder/constant.rs) reads
//! the literal of each `lit` line, rebuilds the block, and compares.

const std = @import("std");
const Builder = @import("llvm_builder");
const Constant = Builder.Constant;
const print = std.debug.print;

/// Each literal twice: as text (for `parseFloat` and the Rust side) and as
/// a `comptime_float`.
const literals = .{
    .{ "0.0", 0.0 },
    .{ "-0.0", -0.0 },
    .{ "1.0", 1.0 },
    .{ "0.1", 0.1 },
    .{ "-0.1", -0.1 },
    .{ "1.0000000000000000000000000000000001", 1.0000000000000000000000000000000001 },
    .{ "0.30000000000000000000000000000000004", 0.30000000000000000000000000000000004 },
    .{ "3.141592653589793238462643383279502884197", 3.141592653589793238462643383279502884197 },
    .{ "2.718281828459045235360287471352662497757e-1", 2.718281828459045235360287471352662497757e-1 },
    .{ "1_000_000.000_001", 1_000_000.000_001 },
    // `f16`: overflow, the largest finite value, ties and subnormals; the
    // last two show rounding once from `f128` (through `f64` the value
    // would first become exactly 2^-25 and then round to zero).
    .{ "65504.0", 65504.0 },
    .{ "65519.99999", 65519.99999 },
    .{ "65520.0", 65520.0 },
    .{ "0x1p-24", 0x1p-24 },
    .{ "0x1p-25", 0x1p-25 },
    .{ "2.98023223876953125e-8", 2.98023223876953125e-8 },
    .{ "2.980232238769531250000000000000001e-8", 2.980232238769531250000000000000001e-8 },
    .{ "0x1.0000000000000000000000000001p-25", 0x1.0000000000000000000000000001p-25 },
    .{ "0x1.ffcp-15", 0x1.ffcp-15 },
    // `f32`.
    .{ "16777217.0", 16777217.0 },
    .{ "16777217.000000000000000000001", 16777217.000000000000000000001 },
    .{ "3.4028235677973366e38", 3.4028235677973366e38 },
    .{ "1.401298464324817e-45", 1.401298464324817e-45 },
    .{ "7.006492321624085e-46", 7.006492321624085e-46 },
    // `f64`: ties to even, and just above a tie by less than an `f64` ulp.
    .{ "0x1.00000000000008p0", 0x1.00000000000008p0 },
    .{ "0x1.00000000000018p0", 0x1.00000000000018p0 },
    .{ "0x1.000000000000080000000000001p0", 0x1.000000000000080000000000001p0 },
    .{ "9007199254740993.0", 9007199254740993.0 },
    .{ "9007199254740993.0000000000000000001", 9007199254740993.0000000000000000001 },
    .{ "9007199254740993.00001", 9007199254740993.00001 },
    .{ "1e-400", 1e-400 },
    .{ "2.4703282292062327e-324", 2.4703282292062327e-324 },
    .{ "1e4932", 1e4932 },
    // `f80`: ties at its 64-bit significand, overflow, subnormals.
    .{ "0x1.00000000000000008p0", 0x1.00000000000000008p0 },
    .{ "0x1.00000000000000018p0", 0x1.00000000000000018p0 },
    .{ "0x1.000000000000000080000001p0", 0x1.000000000000000080000001p0 },
    .{ "0x1.ffffffffffffffffffffffffffffp16383", 0x1.ffffffffffffffffffffffffffffp16383 },
    .{ "1.18973149535723176502e4932", 1.18973149535723176502e4932 },
    .{ "0x1p-16445", 0x1p-16445 },
    .{ "0x1p-16446", 0x1p-16446 },
    .{ "0x1.8p-16446", 0x1.8p-16446 },
    .{ "0x1.4p-16445", 0x1.4p-16445 },
    // `f128` itself: the smallest subnormal and rounding of long literals.
    .{ "-0x1p-16494", -0x1p-16494 },
    .{ "6.4751751194380251109244389582276465524996e-4966", 6.4751751194380251109244389582276465524996e-4966 },
    .{ "1.189731495357231765085759326628007016196469052641694045529698884212163579755312392324974012848462073525902033564749126859755265433573804462672698751945261326e4932", 1.189731495357231765085759326628007016196469052641694045529698884212163579755312392324974012848462073525902033564749126859755265433573804462672698751945261326e4932 },
    .{ "0x1.00000000000000000000000000008p0", 0x1.00000000000000000000000000008p0 },
    .{ "0x1.00000000000000000000000000018p0", 0x1.00000000000000000000000000018p0 },
};

fn dumpConst(b: *Builder, label: []const u8, c: Constant) void {
    const index = @backingInt(c);
    const tag = b.constant_items.items(.tag)[index];
    const data = b.constant_items.items(.data)[index];
    print("fp {s} c={d} tag={s} data={d}", .{ label, index, @tagName(tag), data });
    const words: usize = switch (tag) {
        .double => 2,
        .x86_fp80 => 3,
        .fp128, .ppc_fp128 => 4,
        else => 0,
    };
    if (words > 0) for (b.constant_extra.items[data..][0..words]) |w| print(" 0x{x}", .{w});
    print("\n", .{});
}

pub fn main(init: std.process.Init) !void {
    const os = std.Target.Os.Tag.linux.defaultVersionRange(.x86_64, .gnu);
    const target: std.Target = .{
        .cpu = .baseline(.x86_64, os),
        .os = os,
        .abi = .gnu,
        .ofmt = .elf,
    };
    var b = try Builder.init(.{ .allocator = init.gpa, .target = &target });
    defer b.deinit();
    inline for (literals) |literal| {
        const text = literal[0];
        const val = literal[1];
        print("lit {s}\n", .{text});
        print("f128 {x:0>32} parse {x:0>32}\n", .{
            @as(u128, @bitCast(@as(f128, val))),
            @as(u128, @bitCast(try std.fmt.parseFloat(f128, text))),
        });
        print("f16 {x:0>4} f32 {x:0>8} f64 {x:0>16} f80 {x:0>20}\n", .{
            @as(u16, @bitCast(@as(f16, val))),
            @as(u32, @bitCast(@as(f32, val))),
            @as(u64, @bitCast(@as(f64, val))),
            @as(u80, @bitCast(@as(f80, val))),
        });
        dumpConst(&b, "half", try b.fpConst(.half, val));
        dumpConst(&b, "float", try b.fpConst(.float, val));
        dumpConst(&b, "double", try b.fpConst(.double, val));
        dumpConst(&b, "fp128", try b.fpConst(.fp128, val));
        dumpConst(&b, "x86_fp80", try b.fpConst(.x86_fp80, val));
        dumpConst(&b, "ppc_fp128", try b.fpConst(.ppc_fp128, val));
    }
}
