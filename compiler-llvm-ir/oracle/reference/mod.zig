//! Root of the reference LLVM IR builder (mirrors `lib/std/zig/llvm.zig` in
//! Zig 0.17.1 and `vendor/llvm_ir/mod.zig` in Roc). See `UPSTREAM.md`.
const std = @import("std");

pub const Builder = @import("Builder.zig");
pub const ir = @import("ir.zig");
pub const bitcode_writer = @import("bitcode_writer.zig");

/// References every public declaration of `T` and of the containers nested
/// in it, so the compiler analyses all of them (Zig only analyses what is
/// referenced, which would let compile errors hide in unused code).
fn refAllDeclsRecursive(comptime T: type) void {
    @setEvalBranchQuota(1_000_000);
    inline for (comptime std.meta.declarations(T)) |decl_name| {
        if (@TypeOf(@field(T, decl_name)) == type) switch (@typeInfo(@field(T, decl_name))) {
            .@"struct", .@"enum", .@"union", .@"opaque" => refAllDeclsRecursive(@field(T, decl_name)),
            else => {},
        } else {
            _ = &@field(T, decl_name);
        }
    }
}

test {
    // Upstream's own test block (`lib/std/zig/llvm.zig`).
    _ = Builder;
    _ = ir;
    _ = bitcode_writer;
    // Roc's tests for its additions.
    _ = @import("upgrade_test.zig");
    // Tests for the gleamx fixes (`UPSTREAM.md`, "gleamx fixes").
    _ = @import("gleamx_test.zig");
}

test "every public declaration compiles" {
    refAllDeclsRecursive(Builder);
    refAllDeclsRecursive(ir);
    refAllDeclsRecursive(bitcode_writer);
}
