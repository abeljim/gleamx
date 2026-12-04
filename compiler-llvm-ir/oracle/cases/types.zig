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

/// A named struct whose field types are interned after it, the usual way to
/// build one (`opaqueType`, then the field types, then `namedTypeSetBody`):
/// `%Record`'s fields `i48`, `{ i8, [3 x i64] }` and `[2 x %Later]` are
/// interned last, after the types the module's other records use, and
/// `[2 x %Later]` refers to a named struct created after `%Record`. Every kind
/// of record that refers to a type uses one of the types interned in between:
/// globals (one with a partition, so its record is unabbreviated), constants
/// (`zeroinitializer`, a `getelementptr` expression, inline assembly), a
/// `byval` attribute, and instructions (`alloca`, `getelementptr`, `load`,
/// casts, `switch`, `phi`, `insertvalue`, calls), some with forward
/// references, whose records carry the operand's type. gleamx fix: the TYPE
/// block was written in interning order, so `%Record`'s record referred to
/// later records of other types, which LLVM 22 rejects ("Only named structs
/// can be forward referenced"). The fields are now written before it
/// (`typeBitcodeIds`), which renumbers the types interned after `%Record`,
/// and every record writes the new ids.
pub fn types_named_struct_later_fields(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "types_named_struct_later_fields");
    errdefer b.deinit();
    const record = try b.opaqueType(try b.string("Record"));
    const later = try b.opaqueType(try b.string("Later"));
    // Types interned between `%Record` and its last fields.
    const int40 = try b.intType(40);
    const shorts = try b.arrayType(4, .i16);
    const floats = try b.vectorType(.normal, 2, .float);
    const asm_ty = try b.fnType(.void, &.{int40}, .normal);
    const sink_ty = try b.fnType(.void, &.{.i32}, .vararg);
    const take_ty = try b.fnType(.void, &.{.ptr}, .normal);
    const uses_ty = try b.fnType(int40, &.{ int40, .ptr, .i1 }, .normal);
    // The last fields.
    const int48 = try b.intType(48);
    b.namedTypeSetBody(record, try b.structType(.normal, &.{
        int48,
        shorts,
        floats,
        try b.structType(.normal, &.{ .i8, try b.arrayType(3, .i64) }),
        try b.arrayType(2, later),
    }));
    b.namedTypeSetBody(later, try b.structType(.@"packed", &.{ try b.intType(24), .i8 }));

    const a_record = try b.addVariable(try b.strtabString("a_record"), record, .default);
    try a_record.setInitializer(try b.zeroInitConst(record), &b);
    a_record.ptrConst(&b).global.ptr(&b).partition = try b.string("records");
    const elem = try b.addVariable(try b.strtabString("later_elem"), .ptr, .default);
    try elem.setInitializer(try b.gepConst(.inbounds, record, a_record.toConst(&b), null, &.{
        try b.intConst(.i64, 0), try b.intConst(.i32, 4), try b.intConst(.i64, 1),
    }), &b);

    const sink = try b.addFunction(sink_ty, try b.strtabString("sink"), .default);
    const take = try b.addFunction(take_ty, try b.strtabString("take_record"), .default);
    var byval = [_]Builder.Attribute.Index{try b.attr(.{ .byval = record })};
    const byval_attrs = try b.fnAttrs(&.{ .none, .none, try b.attrs(&byval) });
    take.setAttributes(byval_attrs, &b);

    const f = try b.addFunction(uses_ty, try b.strtabString("uses_record"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    const entry = try wip.block(0, "entry");
    const one = try wip.block(1, "one");
    const join = try wip.block(2, "join");
    wip.cursor = .{ .block = entry };
    const slot = try wip.alloca(.normal, record, .none, .fromByteUnits(8), .default, "slot");
    const field = try wip.gep(.inbounds, record, slot, &.{ try b.intValue(.i64, 0), try b.intValue(.i32, 1) }, "field");
    const arr = try wip.load(.normal, shorts, field, .fromByteUnits(2), "arr");
    const wide = try wip.load(.normal, int48, slot, .fromByteUnits(8), "wide");
    const narrow = try wip.cast(.trunc, wide, int40, "narrow");
    _ = try wip.call(.normal, .ccc, byval_attrs, take_ty, take.toValue(&b), &.{slot}, "");
    const asm_value = try b.asmValue(asm_ty, .{ .sideeffect = true }, try b.string(""), try b.string("r"));
    _ = try wip.call(.normal, .ccc, .none, asm_ty, asm_value, &.{wip.arg(0)}, "");
    var sw = try wip.@"switch"(wide, join, 1, .none);
    try sw.addCase(try b.intConst(int48, 1), one, &wip);
    sw.finish(&wip);
    wip.cursor = .{ .block = one };
    const changed = try wip.insertValue(arr, try b.intValue(.i16, 7), &.{1}, "changed");
    _ = try wip.br(join);
    wip.cursor = .{ .block = join };
    const merged = try wip.phi(shorts, "merged");
    merged.finish(&.{ arr, changed }, &.{ entry, one }, &wip);
    _ = try wip.extractValue(merged.toValue(), &.{2}, "third");
    _ = try wip.ret(narrow);
    // Forward references: `uses` is laid out before `defs`.
    const uses = try wip.block(0, "uses");
    const defs = try wip.block(0, "defs");
    wip.cursor = .{ .block = defs };
    const late_ptr = try wip.gep(.normal, .i8, wip.arg(1), &.{try b.intValue(.i64, 8)}, "late_ptr");
    const late_wide = try wip.load(.normal, int48, late_ptr, .fromByteUnits(8), "late_wide");
    const late_narrow = try wip.cast(.trunc, late_wide, int40, "late_narrow");
    const late_arr = try wip.load(.normal, shorts, late_ptr, .fromByteUnits(2), "late_arr");
    _ = try wip.@"unreachable"();
    wip.cursor = .{ .block = uses };
    _ = try wip.gep(.inbounds, record, late_ptr, &.{ try b.intValue(.i64, 0), try b.intValue(.i32, 2) }, "fwd_field");
    _ = try wip.cast(.zext, late_wide, try b.intType(64), "fwd_zext");
    _ = try wip.extractValue(late_arr, &.{0}, "fwd_first");
    _ = try wip.call(.normal, .ccc, .none, sink_ty, sink.toValue(&b), &.{ try b.intValue(.i32, 0), late_narrow }, "");
    _ = try wip.@"unreachable"();
    try wip.finish();
    return b;
}

/// A self-referential named struct, a list node whose pointers point to other
/// nodes, built the way a recursive type is built (`opaqueType` first, so that
/// the body can refer to the struct, then the field types, then
/// `namedTypeSetBody`), and a function that follows the `next` pointer. LLVM 22
/// has opaque pointers and rejects a struct that contains itself by value
/// ("identified structure type is recursive"), so the node refers to itself
/// through `ptr` fields. gleamx fix: the field types `[2 x ptr]` and
/// `{ ptr, i32 }` are interned after `%Node`, so LLVM 22 rejected the bitcode
/// ("Only named structs can be forward referenced"); see
/// `types_named_struct_later_fields`.
pub fn types_named_struct_self_referential(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "types_named_struct_self_referential");
    errdefer b.deinit();
    const node = try b.opaqueType(try b.string("Node"));
    b.namedTypeSetBody(node, try b.structType(.normal, &.{
        .i64,
        .ptr, // next: a `ptr` to a `%Node`
        try b.arrayType(2, .ptr), // children: `ptr`s to `%Node`s
        try b.structType(.normal, &.{ .ptr, .i32 }), // the parent `%Node` and the depth
    }));
    _ = try b.addVariable(try b.strtabString("head"), node, .default);
    const f = try b.addFunction(try b.fnType(.i64, &.{.ptr}, .normal), try b.strtabString("next_value"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const next_field = try wip.gep(.inbounds, node, wip.arg(0), &.{ try b.intValue(.i64, 0), try b.intValue(.i32, 1) }, "next_field");
    const next = try wip.load(.normal, .ptr, next_field, .fromByteUnits(8), "next");
    const value_field = try wip.gep(.inbounds, node, next, &.{ try b.intValue(.i64, 0), try b.intValue(.i32, 0) }, "value_field");
    const value = try wip.load(.normal, .i64, value_field, .fromByteUnits(8), "value");
    _ = try wip.ret(value);
    try wip.finish();
    return b;
}

/// Mutually recursive named structs: a `%Tree` holds a `%Forest` by value
/// (and an array of them), and a `%Forest` points to `%Tree`s, built with
/// both `opaqueType`s first. `%Tree`'s record refers to `%Forest` before
/// `%Forest`'s record (a named struct may be a forward reference), so does
/// `[2 x %Forest]`, a type of another kind, and both bodies have field types
/// interned after the structs. gleamx fix: LLVM 22 rejected the bitcode
/// ("Only named structs can be forward referenced"); see
/// `types_named_struct_later_fields`.
pub fn types_named_struct_mutually_recursive(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "types_named_struct_mutually_recursive");
    errdefer b.deinit();
    const tree = try b.opaqueType(try b.string("Tree"));
    const forest = try b.opaqueType(try b.string("Forest"));
    b.namedTypeSetBody(tree, try b.structType(.normal, &.{ .i64, forest, try b.arrayType(2, forest) }));
    b.namedTypeSetBody(forest, try b.structType(.normal, &.{
        .ptr, // first: a `ptr` to a `%Tree`
        try b.arrayType(4, .ptr), // more: `ptr`s to `%Tree`s
        .i32,
    }));
    _ = try b.addVariable(try b.strtabString("root"), tree, .default);
    const f = try b.addFunction(try b.fnType(.i64, &.{.ptr}, .normal), try b.strtabString("first_child_value"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const first_field = try wip.gep(.inbounds, tree, wip.arg(0), &.{ try b.intValue(.i64, 0), try b.intValue(.i32, 1), try b.intValue(.i32, 0) }, "first_field");
    const first = try wip.load(.normal, .ptr, first_field, .fromByteUnits(8), "first");
    const value = try wip.load(.normal, .i64, first, .fromByteUnits(8), "value");
    _ = try wip.ret(value);
    try wip.finish();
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
