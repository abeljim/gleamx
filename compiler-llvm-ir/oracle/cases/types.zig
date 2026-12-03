//! Every `Type` kind: simple types, integers, pointers, vectors, scalable
//! vectors, arrays, structs, packed structs, named and opaque structs, and
//! function types. Types are made visible through global variables and
//! function declarations.

const std = @import("std");
const Allocator = std.mem.Allocator;
const Builder = @import("../reference/Builder.zig");
const common = @import("common.zig");

/// The simple floating-point types and `void`, as parameters and returns.
pub fn types_simple(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "types_simple");
    errdefer b.deinit();
    _ = try b.addFunction(
        try b.fnType(.void, &.{ .half, .bfloat, .float, .double, .fp128, .x86_fp80, .ppc_fp128 }, .normal),
        try b.strtabString("takes_floats"),
        .default,
    );
    _ = try b.addFunction(try b.fnType(.half, &.{}, .normal), try b.strtabString("ret_half"), .default);
    _ = try b.addFunction(try b.fnType(.bfloat, &.{}, .normal), try b.strtabString("ret_bfloat"), .default);
    _ = try b.addFunction(try b.fnType(.fp128, &.{}, .normal), try b.strtabString("ret_fp128"), .default);
    _ = try b.addFunction(try b.fnType(.x86_fp80, &.{}, .normal), try b.strtabString("ret_x86_fp80"), .default);
    _ = try b.addFunction(try b.fnType(.ppc_fp128, &.{}, .normal), try b.strtabString("ret_ppc_fp128"), .default);
    const v = try b.addVariable(try b.strtabString("a_double"), .double, .default);
    try v.setInitializer(try b.doubleConst(1.5), &b);
    return b;
}

/// `x86_amx` as a parameter type. Invalid IR by construction: LLVM only
/// allows `x86_amx` in AMX intrinsics, which the builder does not define. Kept
/// to pin how the type is printed and encoded.
pub fn types_x86_amx(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "types_x86_amx");
    errdefer b.deinit();
    _ = try b.addFunction(try b.fnType(.void, &.{.x86_amx}, .normal), try b.strtabString("takes_amx"), .default);
    return b;
}

/// `x86_mmx` as a parameter type. LLVM 20 removed the type; gleamx fix: it
/// is printed as `<1 x i64>`, which is how LLVM reads its bitcode record.
pub fn types_x86_mmx(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "types_x86_mmx");
    errdefer b.deinit();
    _ = try b.addFunction(try b.fnType(.void, &.{.x86_mmx}, .normal), try b.strtabString("takes_mmx"), .default);
    return b;
}

/// Integer types: the preinterned widths and arbitrary ones up to the
/// maximum LLVM width (2^23 - 1).
pub fn types_integer(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "types_integer");
    errdefer b.deinit();
    _ = try b.addFunction(
        try b.fnType(.void, &.{ .i1, .i8, .i16, .i29, .i32, .i64, .i80, .i128 }, .normal),
        try b.strtabString("preinterned"),
        .default,
    );
    _ = try b.addFunction(
        try b.fnType(.void, &.{
            try b.intType(2),
            try b.intType(7),
            try b.intType(24),
            try b.intType(33),
            try b.intType(256),
            try b.intType(1024),
            try b.intType(65535),
        }, .normal),
        try b.strtabString("arbitrary"),
        .default,
    );
    _ = try b.addVariable(try b.strtabString("widest"), try b.intType((1 << 23) - 1), .default);
    return b;
}

/// Pointer types in several address spaces.
pub fn types_pointer(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "types_pointer");
    errdefer b.deinit();
    _ = try b.addFunction(
        try b.fnType(.ptr, &.{
            .ptr,
            try b.ptrType(@fromBackingInt(1)),
            .@"ptr addrspace(4)",
            try b.ptrType(Builder.AddrSpace.x86.fs),
            try b.ptrType(@fromBackingInt(0xffffff)),
        }, .normal),
        try b.strtabString("pointers"),
        .default,
    );
    return b;
}

/// Fixed-length vectors of integers, floats and pointers.
pub fn types_vector(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "types_vector");
    errdefer b.deinit();
    _ = try b.addFunction(
        try b.fnType(try b.vectorType(.normal, 4, .i32), &.{
            try b.vectorType(.normal, 1, .i1),
            try b.vectorType(.normal, 16, .i8),
            try b.vectorType(.normal, 2, .double),
            try b.vectorType(.normal, 8, .half),
            try b.vectorType(.normal, 4, .ptr),
            try b.vectorType(.normal, 3, try b.intType(7)),
        }, .normal),
        try b.strtabString("vectors"),
        .default,
    );
    return b;
}

/// Scalable vectors. gleamx fix: the bitcode VECTOR record omitted the
/// scalable flag, so the bitcode described fixed-length vectors.
pub fn types_scalable_vector(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "types_scalable_vector");
    errdefer b.deinit();
    _ = try b.addFunction(
        try b.fnType(try b.vectorType(.scalable, 4, .i32), &.{
            try b.vectorType(.scalable, 16, .i1),
            try b.vectorType(.scalable, 2, .double),
            try b.vectorType(.scalable, 8, .bfloat),
            try b.vectorType(.scalable, 2, .ptr),
        }, .normal),
        try b.strtabString("scalable_vectors"),
        .default,
    );
    return b;
}

/// Arrays: empty, small (32-bit length), large (64-bit length), nested.
pub fn types_array(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "types_array");
    errdefer b.deinit();
    _ = try b.addVariable(try b.strtabString("empty"), try b.arrayType(0, .i8), .default);
    _ = try b.addVariable(try b.strtabString("small"), try b.arrayType(3, .i32), .default);
    _ = try b.addVariable(try b.strtabString("large"), try b.arrayType(1 << 33, .i8), .default);
    _ = try b.addVariable(try b.strtabString("nested"), try b.arrayType(2, try b.arrayType(3, .float)), .default);
    _ = try b.addVariable(try b.strtabString("of_vectors"), try b.arrayType(2, try b.vectorType(.normal, 4, .i16)), .default);
    return b;
}

/// Literal structs: empty, flat, nested, and packed.
pub fn types_struct(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "types_struct");
    errdefer b.deinit();
    const empty = try b.structType(.normal, &.{});
    const flat = try b.structType(.normal, &.{ .i8, .i32, .ptr, .double });
    const nested = try b.structType(.normal, &.{ flat, try b.arrayType(2, .i16), empty });
    const packed_ty = try b.structType(.@"packed", &.{ .i8, .i32, .i16 });
    const packed_empty = try b.structType(.@"packed", &.{});
    _ = try b.addVariable(try b.strtabString("s_empty"), empty, .default);
    _ = try b.addVariable(try b.strtabString("s_flat"), flat, .default);
    _ = try b.addVariable(try b.strtabString("s_nested"), nested, .default);
    _ = try b.addVariable(try b.strtabString("s_packed"), packed_ty, .default);
    _ = try b.addVariable(try b.strtabString("s_packed_empty"), packed_empty, .default);
    _ = try b.addFunction(try b.fnType(flat, &.{ nested, packed_ty }, .normal), try b.strtabString("struct_fn"), .default);
    return b;
}

/// Named structs: opaque, with a body, packed body, nested named types, a
/// repeated name (uniqued as `Node.2`), and a name that needs quoting.
/// (Unnamed identified structs are `types_unnamed_struct`.)
pub fn types_named_struct(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "types_named_struct");
    errdefer b.deinit();
    const opaque_ty = try b.opaqueType(try b.string("Opaque"));
    const node = try b.opaqueType(try b.string("Node"));
    b.namedTypeSetBody(node, try b.structType(.normal, &.{ .ptr, .i32 }));
    const packed_named = try b.opaqueType(try b.string("PackedNamed"));
    b.namedTypeSetBody(packed_named, try b.structType(.@"packed", &.{ .i8, .i64 }));
    const inner = try b.opaqueType(try b.string("Inner"));
    b.namedTypeSetBody(inner, try b.structType(.normal, &.{ .i16, node }));
    const inner_opaque = try b.opaqueType(try b.string("InnerOpaque"));
    const quoted = try b.opaqueType(try b.string("needs quoting"));
    b.namedTypeSetBody(quoted, try b.structType(.normal, &.{ inner, inner_opaque }));
    const dup = try b.opaqueType(try b.string("Node"));
    b.namedTypeSetBody(dup, try b.structType(.normal, &.{.i8}));

    _ = try b.addVariable(try b.strtabString("opaque_ext"), opaque_ty, .default);
    _ = try b.addVariable(try b.strtabString("a_node"), try b.structType(.normal, &.{.ptr}), .default);
    _ = try b.addFunction(try b.fnType(.void, &.{ packed_named, quoted, dup }, .normal), try b.strtabString("uses_named"), .default);
    return b;
}

/// Unnamed identified structs (`opaqueType(.empty)`, printed as `%0`, `%1`):
/// with a body, opaque, and inside a named struct. gleamx fix: `toBitcode`
/// unwrapped their missing name; they have no STRUCT_NAME record.
pub fn types_unnamed_struct(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "types_unnamed_struct");
    errdefer b.deinit();
    const unnamed = try b.opaqueType(.empty);
    b.namedTypeSetBody(unnamed, try b.structType(.normal, &.{ .i32, .ptr }));
    const unnamed_opaque = try b.opaqueType(.empty);
    const named = try b.opaqueType(try b.string("Named"));
    b.namedTypeSetBody(named, try b.structType(.normal, &.{ unnamed, .i8 }));
    _ = try b.addVariable(try b.strtabString("an_unnamed"), unnamed, .default);
    _ = try b.addVariable(try b.strtabString("an_unnamed_opaque"), unnamed_opaque, .default);
    _ = try b.addFunction(try b.fnType(.void, &.{named}, .normal), try b.strtabString("uses_named"), .default);
    return b;
}

/// Function types with and without varargs, as declarations and as the
/// type of an indirect call.
pub fn types_function(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "types_function");
    errdefer b.deinit();
    _ = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("no_params"), .default);
    _ = try b.addFunction(try b.fnType(.void, &.{}, .vararg), try b.strtabString("only_varargs"), .default);
    const many = try b.fnType(.i64, &.{ .i8, .ptr, try b.vectorType(.normal, 2, .float) }, .vararg);
    _ = try b.addFunction(many, try b.strtabString("params_and_varargs"), .default);
    const callee_ty = try b.fnType(.i32, &.{.i32}, .normal);
    const f = try b.addFunction(try b.fnType(.i32, &.{ .ptr, .i32 }, .normal), try b.strtabString("indirect"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const r = try wip.call(.normal, .ccc, .none, callee_ty, wip.arg(0), &.{wip.arg(1)}, "r");
    _ = try wip.ret(r);
    try wip.finish();
    return b;
}

/// Defines `@layout.<name> = constant { i64, i1, i64, i64, i64, i64, i1 }`
/// holding `ty`'s bit size (and whether it is scalable), store size, alloc
/// size, ABI and preferred alignment (bytes, 0 for default) and `isSized`,
/// so the data-layout queries are visible in the output.
fn layoutGlobal(b: *Builder, name: []const u8, ty: Builder.Type) !void {
    const record_ty = try b.structType(.normal, &.{ .i64, .i1, .i64, .i64, .i64, .i64, .i1 });
    const bits = ty.bits(b);
    const bits_value, const bits_scalable = switch (bits) {
        .fixed => |n| .{ n, false },
        .scalable => |n| .{ n, true },
    };
    const store_size = switch (ty.storeSize(b)) {
        .fixed, .scalable => |n| n,
    };
    const alloc_size = switch (ty.allocSize(b)) {
        .fixed, .scalable => |n| n,
    };
    const record = try b.structConst(record_ty, &.{
        try b.intConst(.i64, bits_value),
        if (bits_scalable) .true else .false,
        try b.intConst(.i64, store_size),
        try b.intConst(.i64, alloc_size),
        try b.intConst(.i64, ty.alignment(.abi, b).toByteUnits() orelse 0),
        try b.intConst(.i64, ty.alignment(.pref, b).toByteUnits() orelse 0),
        if (try ty.isSized(b)) .true else .false,
    });
    const v = try b.addVariable(try b.strtabStringFmt("layout.{s}", .{name}), record_ty, .default);
    try v.setInitializer(record, b);
    v.setMutability(.constant, b);
}

/// Type size and alignment queries (`bits`, `storeSize`, `allocSize`,
/// `alignment`, `isSized`) under `layout`, plus the type constructors
/// `changeScalar`, `changeLength` and `childTypeAt`.
fn layoutQueries(b: *Builder) !void {
    const named = try b.opaqueType(try b.string("Named"));
    b.namedTypeSetBody(named, try b.structType(.normal, &.{ .i16, .double }));
    try layoutGlobal(b, "i1", .i1);
    try layoutGlobal(b, "i8", .i8);
    try layoutGlobal(b, "i16", .i16);
    try layoutGlobal(b, "i24", try b.intType(24));
    try layoutGlobal(b, "i32", .i32);
    try layoutGlobal(b, "i64", .i64);
    try layoutGlobal(b, "i128", .i128);
    try layoutGlobal(b, "i200", try b.intType(200));
    try layoutGlobal(b, "half", .half);
    try layoutGlobal(b, "bfloat", .bfloat);
    try layoutGlobal(b, "float", .float);
    try layoutGlobal(b, "double", .double);
    try layoutGlobal(b, "x86_fp80", .x86_fp80);
    try layoutGlobal(b, "fp128", .fp128);
    try layoutGlobal(b, "ppc_fp128", .ppc_fp128);
    try layoutGlobal(b, "ptr", .ptr);
    try layoutGlobal(b, "ptr_as1", try b.ptrType(@fromBackingInt(1)));
    try layoutGlobal(b, "ptr_as2", try b.ptrType(@fromBackingInt(2)));
    try layoutGlobal(b, "ptr_as270", try b.ptrType(@fromBackingInt(270)));
    try layoutGlobal(b, "v4i32", try b.vectorType(.normal, 4, .i32));
    try layoutGlobal(b, "v3i8", try b.vectorType(.normal, 3, .i8));
    try layoutGlobal(b, "v2i1", try b.vectorType(.normal, 2, .i1));
    try layoutGlobal(b, "v8f64", try b.vectorType(.normal, 8, .double));
    try layoutGlobal(b, "nxv4i32", try b.vectorType(.scalable, 4, .i32));
    try layoutGlobal(b, "a3i32", try b.arrayType(3, .i32));
    try layoutGlobal(b, "a0i8", try b.arrayType(0, .i8));
    try layoutGlobal(b, "a2x86_fp80", try b.arrayType(2, .x86_fp80));
    try layoutGlobal(b, "s_i8_i64", try b.structType(.normal, &.{ .i8, .i64 }));
    try layoutGlobal(b, "s_i8_i16_i8", try b.structType(.normal, &.{ .i8, .i16, .i8 }));
    try layoutGlobal(b, "p_i8_i64", try b.structType(.@"packed", &.{ .i8, .i64 }));
    try layoutGlobal(b, "s_empty", try b.structType(.normal, &.{}));
    try layoutGlobal(b, "named", named);

    const v4i32 = try b.vectorType(.normal, 4, .i32);
    const nested = try b.structType(.normal, &.{ .i8, try b.structType(.normal, &.{ .float, .ptr }) });
    _ = try b.addFunction(try b.fnType(.void, &.{
        try v4i32.changeScalar(.i8, b),
        try v4i32.changeLength(8, b),
        try (try b.vectorType(.normal, 2, .i64)).changeScalar(.double, b),
        nested.childTypeAt(&.{ 1, 1 }, b),
        nested.childTypeAt(&.{1}, b),
        (try b.arrayType(4, .half)).childType(b),
        v4i32.scalarType(b),
    }, .normal), try b.strtabString("derived_types"), .default);
}

/// Layout queries under the x86_64 data layout.
pub fn types_layout_x86_64(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "types_layout_x86_64");
    errdefer b.deinit();
    try layoutQueries(&b);
    return b;
}

/// Layout queries under a data layout that sets every spec kind (big
/// endian, pointer specs per address space, int/float/vector specs, `a:`).
pub fn types_layout_custom(gpa: Allocator) !Builder {
    var b = try Builder.init(.{
        .allocator = gpa,
        .name = "types_layout_custom",
        .triple = common.triple,
        .data_layout = "E-m:e-p:64:64:64:32-p1:32:32-p2:128:128:128:64-i1:8:8-i8:8:32-i16:16:32-i24:32-i64:64-i128:128-f16:16-f80:128-f128:128-v64:64-v128:128:128-a:0:64-n8:16:32:64-ni:2-S128",
        .strip = false,
    });
    errdefer b.deinit();
    try layoutQueries(&b);
    return b;
}

/// Layout queries under a 32-bit data layout with defaults for most specs.
pub fn types_layout_32bit(gpa: Allocator) !Builder {
    var b = try Builder.init(.{
        .allocator = gpa,
        .name = "types_layout_32bit",
        .triple = "i386-unknown-linux-gnu",
        .data_layout = "e-m:e-p:32:32-p270:32:32-p271:32:32-p272:64:64-i128:128-f64:32:64-f80:32-n8:16:32-S128",
        .strip = false,
    });
    errdefer b.deinit();
    try layoutQueries(&b);
    return b;
}
