//! Metadata and debug info: every debug-info node, forward references,
//! debug locations, `dbg.declare`/`dbg.value`, the DWARF source language
//! option, and the metadata string helpers.
//!
//! Every case that emits debug info also emits `llvm.dbg.cu` and the
//! `Debug Info Version` module flag, without which LLVM drops debug info.

const std = @import("std");
const Allocator = std.mem.Allocator;
const Builder = @import("../reference/Builder.zig");
const common = @import("common.zig");

/// Adds the `Debug Info Version` and `Dwarf Version` module flags.
fn addDebugModuleFlags(b: *Builder) !void {
    const debug_info_version = try b.metadataTuple(&.{
        try b.metadataConstant(try b.intConst(.i32, 2)),
        (try b.metadataString("Debug Info Version")).toMetadata(),
        try b.metadataConstant(try b.intConst(.i32, 3)),
    });
    const dwarf_version = try b.metadataTuple(&.{
        try b.metadataConstant(try b.intConst(.i32, 7)),
        (try b.metadataString("Dwarf Version")).toMetadata(),
        try b.metadataConstant(try b.intConst(.i32, 4)),
    });
    try b.addNamedMetadata(try b.string("llvm.module.flags"), &.{ debug_info_version, dwarf_version });
}

/// A compile unit with no enums or globals, an optimized one, and a file
/// in the current directory.
pub fn debug_compile_unit(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "debug_compile_unit");
    errdefer b.deinit();
    const file = try b.debugFile(try b.metadataString("main.gleam"), try b.metadataString("/src/project"));
    const other_file = try b.debugFile(try b.metadataString("other.gleam"), try b.metadataString("."));
    const cu = try b.debugCompileUnit(file, try b.metadataString("gleam 1.13.0"), null, null, .{ .optimized = false });
    const cu_opt = try b.debugCompileUnit(other_file, try b.metadataString("gleam 1.13.0 (optimized)"), null, null, .{ .optimized = true });
    try b.addNamedMetadata(try b.string("llvm.dbg.cu"), &.{ cu, cu_opt });
    try addDebugModuleFlags(&b);
    return b;
}

/// `Options.dwarf_source_language` set to Roc's 0x49 instead of C99.
pub fn debug_dwarf_language(gpa: Allocator) !Builder {
    var b = try Builder.init(.{
        .allocator = gpa,
        .name = "debug_dwarf_language",
        .triple = common.triple,
        .data_layout = common.data_layout,
        .strip = false,
        .dwarf_source_language = 0x49,
    });
    errdefer b.deinit();
    const file = try b.debugFile(try b.metadataString("main.roc"), try b.metadataString("."));
    const cu = try b.debugCompileUnit(file, try b.metadataString("roc"), null, null, .{ .optimized = false });
    try b.addNamedMetadata(try b.string("llvm.dbg.cu"), &.{cu});
    try addDebugModuleFlags(&b);
    return b;
}

/// Subprograms with every `DISPFlags` and `DIFlags` variant, debug
/// locations (with and without `inlined_at`, and `no_location`), and a
/// function-level `!dbg`. (Lexical blocks: `debug_lexical_block`.)
pub fn debug_subprogram(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "debug_subprogram");
    errdefer b.deinit();
    const file = try b.debugFile(try b.metadataString("sub.gleam"), try b.metadataString("/src"));
    const cu = try b.debugCompileUnit(file, try b.metadataString("gleam"), null, null, .{ .optimized = true });
    try b.addNamedMetadata(try b.string("llvm.dbg.cu"), &.{cu});
    try addDebugModuleFlags(&b);
    const int_ty = try b.debugSignedType(try b.metadataString("Int"), 64);
    const fn_ty = try b.debugSubroutineType(try b.metadataTuple(&.{ int_ty, int_ty }));

    const f = try b.addFunction(try b.fnType(.i64, &.{.i64}, .normal), try b.strtabString("outer"), .default);
    const sp = try b.debugSubprogram(file, try b.metadataString("outer"), try b.metadataString("module$outer"), 10, 11, fn_ty, .{
        .di_flags = .{ .Prototyped = true, .Visibility = .Public },
        .sp_flags = .{ .Definition = true, .Optimized = true },
    }, cu);
    f.setSubprogram(sp, &b);
    const inlined = try b.debugSubprogram(file, try b.metadataString("inlined"), null, 30, 30, fn_ty, .{
        .di_flags = .{ .Artificial = true, .NoReturn = true },
        .sp_flags = .{ .Definition = true, .LocalToUnit = true },
    }, cu);
    const call_site = try b.debugLocation(13, 5, sp, null);

    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    wip.debug_location = .{ .location = .{ .line = 11, .column = 1, .scope = sp.toOptional(), .inlined_at = .none } };
    const a = try wip.bin(.add, wip.arg(0), try b.intValue(.i64, 1), "a");
    const a2 = try wip.bin(.add, a, a, "a2");
    wip.debug_location = .{ .location = .{ .line = 12, .column = 7, .scope = sp.toOptional(), .inlined_at = .none } };
    const c = try wip.bin(.mul, a2, a2, "c");
    wip.debug_location = .{ .location = .{ .line = 31, .column = 2, .scope = inlined.toOptional(), .inlined_at = call_site.toOptional() } };
    const d = try wip.bin(.sub, c, a, "d");
    wip.debug_location = .no_location;
    const e = try wip.bin(.xor, d, a, "e");
    wip.debug_location = .{ .location = .{ .line = 14, .column = 0, .scope = sp.toOptional(), .inlined_at = .none } };
    _ = try wip.ret(e);
    try wip.finish();

    // A declaration-only subprogram with the remaining flags.
    const decl_sp = try b.debugSubprogram(file, try b.metadataString("declared"), null, 50, 0, fn_ty, .{
        .di_flags = .{
            .Visibility = .Protected,
            .FwdDecl = true,
            .Explicit = true,
            .Virtual = true,
            .ObjectPointer = true,
            .LValueReference = true,
            .Inheritance = .MultipleInheritance,
            .IntroducedVirtual = true,
            .AllCallsDescribed = true,
        },
        .sp_flags = .{ .Virtuality = .PureVirtual, .Pure = true, .Elemental = true, .Recursive = true, .Deleted = true, .ObjCDirect = true },
    }, null);
    const g = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("has_decl_sp"), .default);
    const g_sp = try b.debugSubprogram(file, try b.metadataString("has_decl_sp"), null, 60, 60, try b.debugSubroutineType(try b.metadataTuple(&.{})), .{
        .di_flags = .{ .Visibility = .Private, .StaticMember = true },
        .sp_flags = .{ .Definition = true, .MainSubprogram = true, .Virtuality = .Virtual },
    }, cu);
    _ = decl_sp;
    g.setSubprogram(g_sp, &b);
    var wip_g = try Builder.WipFunction.init(&b, .{ .function = g, .strip = false });
    defer wip_g.deinit();
    wip_g.cursor = .{ .block = try wip_g.block(0, "entry") };
    wip_g.debug_location = .{ .location = .{ .line = 61, .column = 1, .scope = g_sp.toOptional(), .inlined_at = .none } };
    _ = try wip_g.retVoid();
    try wip_g.finish();
    return b;
}

/// Basic types (bool, unsigned, signed, float) and every derived and
/// composite type node but vectors, referenced from a subprogram's type.
/// Types are given no file or line (see `debug_types_file_line`).
pub fn debug_types(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "debug_types");
    errdefer b.deinit();
    const file = try b.debugFile(try b.metadataString("types.gleam"), try b.metadataString("/src"));
    const cu = try b.debugCompileUnit(file, try b.metadataString("gleam"), null, null, .{ .optimized = false });
    try b.addNamedMetadata(try b.string("llvm.dbg.cu"), &.{cu});
    try addDebugModuleFlags(&b);

    const bool_ty = try b.debugBoolType(try b.metadataString("Bool"), 8);
    const u8_ty = try b.debugUnsignedType(try b.metadataString("u8"), 8);
    const i32_ty = try b.debugSignedType(try b.metadataString("i32"), 32);
    const f64_ty = try b.debugFloatType(try b.metadataString("Float"), 64);
    const anon_int = try b.debugSignedType(null, 16);

    const ptr_ty = try b.debugPointerType(null, null, null, 0, u8_ty, 64, 64, 0);
    const typedef_ty = try b.debugTypedefType(try b.metadataString("Byte"), null, cu, 0, u8_ty, 0, 0, 0);

    const point = try b.debugStructType(
        try b.metadataString("Point"),
        null,
        cu,
        0,
        null,
        128,
        64,
        try b.metadataTuple(&.{
            try b.debugMemberType(try b.metadataString("x"), null, null, 0, f64_ty, 64, 64, 0),
            try b.debugMemberType(try b.metadataString("y"), null, null, 0, f64_ty, 64, 64, 64),
        }),
    );
    const either = try b.debugUnionType(
        try b.metadataString("Either"),
        null,
        cu,
        0,
        null,
        64,
        64,
        try b.metadataTuple(&.{
            try b.debugMemberType(try b.metadataString("int"), null, null, 0, i32_ty, 32, 32, 0),
            try b.debugMemberType(try b.metadataString("float"), null, null, 0, f64_ty, 64, 64, 0),
        }),
    );
    var big: std.math.big.int.Managed = try .init(gpa);
    defer big.deinit();
    try big.set(0);
    const red = try b.debugEnumerator(try b.metadataString("Red"), true, 8, big.toConst());
    try big.set(255);
    const blue = try b.debugEnumerator(try b.metadataString("Blue"), true, 8, big.toConst());
    try big.set(-1);
    const negative = try b.debugEnumerator(try b.metadataString("Negative"), false, 8, big.toConst());
    try big.set(@as(u128, 1) << 100);
    const huge = try b.debugEnumerator(try b.metadataString("Huge"), true, 128, big.toConst());
    const color = try b.debugEnumerationType(
        try b.metadataString("Color"),
        null,
        cu,
        0,
        u8_ty,
        8,
        8,
        try b.metadataTuple(&.{ red, blue, negative }),
    );
    const wide_enum = try b.debugEnumerationType(try b.metadataString("Wide"), null, cu, 0, null, 128, 128, try b.metadataTuple(&.{huge}));
    const array = try b.debugArrayType(
        null,
        null,
        null,
        0,
        i32_ty,
        32 * 12,
        32,
        try b.metadataTuple(&.{
            try b.debugSubrange(try b.metadataConstant(try b.intConst(.i64, 0)), try b.metadataConstant(try b.intConst(.i64, 3))),
            try b.debugSubrange(try b.metadataConstant(try b.intConst(.i64, 1)), try b.metadataConstant(try b.intConst(.i64, 4))),
        }),
    );
    const open_array = try b.debugArrayType(null, null, null, 0, u8_ty, 0, 8, try b.metadataTuple(&.{try b.debugSubrange(null, null)}));

    const fn_ty = try b.debugSubroutineType(try b.metadataTuple(&.{
        bool_ty, i32_ty, f64_ty,    anon_int, ptr_ty,     typedef_ty,
        point,   either, color,     wide_enum, array,     open_array,
    }));
    const f = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("uses_types"), .default);
    const sp = try b.debugSubprogram(file, try b.metadataString("uses_types"), null, 20, 20, fn_ty, .{
        .di_flags = .{},
        .sp_flags = .{ .Definition = true },
    }, cu);
    f.setSubprogram(sp, &b);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

/// Forward references: a self-referential struct (a list node pointing to
/// itself) and the compile unit's enums and globals lists resolved late.
pub fn debug_forward_reference(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "debug_forward_reference");
    errdefer b.deinit();
    const file = try b.debugFile(try b.metadataString("fwd.gleam"), try b.metadataString("/src"));
    const enums_fwd = try b.debugForwardReference();
    const globals_fwd = try b.debugForwardReference();
    const cu = try b.debugCompileUnit(file, try b.metadataString("gleam"), enums_fwd, globals_fwd, .{ .optimized = false });
    try b.addNamedMetadata(try b.string("llvm.dbg.cu"), &.{cu});
    try addDebugModuleFlags(&b);

    const node_fwd = try b.debugForwardReference();
    const int_ty = try b.debugSignedType(try b.metadataString("Int"), 64);
    const node_ptr = try b.debugPointerType(null, null, null, 0, node_fwd, 64, 64, 0);
    const node = try b.debugStructType(try b.metadataString("Node"), null, cu, 0, null, 128, 64, try b.metadataTuple(&.{
        try b.debugMemberType(try b.metadataString("value"), null, node_fwd, 0, int_ty, 64, 64, 0),
        try b.debugMemberType(try b.metadataString("next"), null, node_fwd, 0, node_ptr, 64, 64, 64),
    }));
    b.resolveDebugForwardReference(node_fwd, node);

    var big: std.math.big.int.Managed = try .init(gpa);
    defer big.deinit();
    try big.set(1);
    const kind = try b.debugEnumerationType(try b.metadataString("Kind"), null, cu, 0, int_ty, 64, 64, try b.metadataTuple(&.{
        try b.debugEnumerator(try b.metadataString("One"), false, 64, big.toConst()),
    }));
    b.resolveDebugForwardReference(enums_fwd, try b.metadataTuple(&.{kind}));

    const head = try b.addVariable(try b.strtabString("head"), .ptr, .default);
    try head.setInitializer(try b.nullConst(.ptr), &b);
    const head_expr = try b.debugGlobalVarExpression(
        try b.debugGlobalVar(try b.metadataString("head"), null, file, cu, 7, node_ptr, head, .{ .local = false }),
        try b.debugExpression(&.{}),
    );
    head.setGlobalVariableExpression(head_expr, &b);
    std.debug.assert(head.getGlobalVariableExpression(&b).unwrap() != null);
    b.resolveDebugForwardReference(globals_fwd, try b.metadataTuple(&.{head_expr}));
    return b;
}

/// Global variable expressions: non-local and local globals, a linkage
/// name, and an expression with operations.
pub fn debug_global_vars(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "debug_global_vars");
    errdefer b.deinit();
    const file = try b.debugFile(try b.metadataString("globals.gleam"), try b.metadataString("/src"));
    const int_ty = try b.debugSignedType(try b.metadataString("Int"), 64);

    const counter = try b.addVariable(try b.strtabString("counter"), .i64, .default);
    try counter.setInitializer(try b.intConst(.i64, 0), &b);
    const hidden = try b.addVariable(try b.strtabString("hidden"), .i64, .default);
    try hidden.setInitializer(try b.intConst(.i64, 1), &b);
    hidden.ptrConst(&b).global.setLinkage(.internal, &b);

    const counter_expr = try b.debugGlobalVarExpression(
        try b.debugGlobalVar(try b.metadataString("counter"), try b.metadataString("module$counter"), file, null, 3, int_ty, counter, .{ .local = false }),
        try b.debugExpression(&.{}),
    );
    const hidden_expr = try b.debugGlobalVarExpression(
        try b.debugGlobalVar(try b.metadataString("hidden"), null, file, null, 4, int_ty, hidden, .{ .local = true }),
        try b.debugExpression(&.{ 0x23, 8 }), // DW_OP_plus_uconst 8
    );
    counter.setGlobalVariableExpression(counter_expr, &b);
    hidden.setGlobalVariableExpression(hidden_expr, &b);
    const cu = try b.debugCompileUnit(file, try b.metadataString("gleam"), null, try b.metadataTuple(&.{ counter_expr, hidden_expr }), .{ .optimized = false });
    try b.addNamedMetadata(try b.string("llvm.dbg.cu"), &.{cu});
    try addDebugModuleFlags(&b);
    return b;
}

/// Local variables and parameters with `dbg.declare` (on allocas) and
/// `dbg.value` (on an SSA value, an argument and a constant), with debug
/// expressions, including Roc's forced debug location on debug intrinsics.
pub fn debug_local_vars(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "debug_local_vars");
    errdefer b.deinit();
    const file = try b.debugFile(try b.metadataString("locals.gleam"), try b.metadataString("/src"));
    const cu = try b.debugCompileUnit(file, try b.metadataString("gleam"), null, null, .{ .optimized = false });
    try b.addNamedMetadata(try b.string("llvm.dbg.cu"), &.{cu});
    try addDebugModuleFlags(&b);
    const int_ty = try b.debugSignedType(try b.metadataString("Int"), 64);
    const pair_ty = try b.debugStructType(try b.metadataString("Pair"), null, cu, 0, null, 128, 64, try b.metadataTuple(&.{
        try b.debugMemberType(try b.metadataString("a"), null, null, 0, int_ty, 64, 64, 0),
        try b.debugMemberType(try b.metadataString("b"), null, null, 0, int_ty, 64, 64, 64),
    }));
    const fn_ty = try b.debugSubroutineType(try b.metadataTuple(&.{ int_ty, int_ty }));

    const f = try b.addFunction(try b.fnType(.i64, &.{.i64}, .normal), try b.strtabString("locals"), .default);
    const sp = try b.debugSubprogram(file, try b.metadataString("locals"), null, 5, 5, fn_ty, .{
        .di_flags = .{ .Prototyped = true },
        .sp_flags = .{ .Definition = true },
    }, cu);
    f.setSubprogram(sp, &b);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const loc5: Builder.DebugLocation = .{ .location = .{ .line = 5, .column = 1, .scope = sp.toOptional(), .inlined_at = .none } };
    wip.debug_location = loc5;

    const param = try b.debugParameter(try b.metadataString("n"), file, sp, 5, int_ty, 1);
    _ = try wip.callIntrinsic(.normal, .none, .@"dbg.value", &.{}, &.{
        (try wip.debugValue(wip.arg(0))).toValue(),
        param.toValue(),
        (try b.debugExpression(&.{})).toValue(),
    }, "");

    const slot = try wip.alloca(.normal, .i64, .none, .fromByteUnits(8), .default, "slot");
    _ = try wip.store(.normal, wip.arg(0), slot, .fromByteUnits(8));
    const slot_var = try b.debugLocalVar(try b.metadataString("slot"), file, sp, 6, int_ty);
    // Same location as the previous instruction: Roc forces a `!dbg` on
    // debug intrinsics anyway.
    _ = try wip.callIntrinsic(.normal, .none, .@"dbg.declare", &.{}, &.{
        (try wip.debugValue(slot)).toValue(),
        slot_var.toValue(),
        (try b.debugExpression(&.{})).toValue(),
    }, "");

    const pair = try wip.alloca(.normal, try b.structType(.normal, &.{ .i64, .i64 }), .none, .fromByteUnits(8), .default, "pair");
    const pair_var = try b.debugLocalVar(try b.metadataString("pair"), file, sp, 7, pair_ty);
    wip.debug_location = .{ .location = .{ .line = 7, .column = 3, .scope = sp.toOptional(), .inlined_at = .none } };
    _ = try wip.callIntrinsic(.normal, .none, .@"dbg.declare", &.{}, &.{
        (try wip.debugValue(pair)).toValue(),
        pair_var.toValue(),
        (try b.debugExpression(&.{})).toValue(),
    }, "");

    const doubled = try wip.bin(.add, wip.arg(0), wip.arg(0), "doubled");
    const doubled_var = try b.debugLocalVar(try b.metadataString("doubled"), file, sp, 8, int_ty);
    wip.debug_location = .{ .location = .{ .line = 8, .column = 3, .scope = sp.toOptional(), .inlined_at = .none } };
    _ = try wip.callIntrinsic(.normal, .none, .@"dbg.value", &.{}, &.{
        (try wip.debugValue(doubled)).toValue(),
        doubled_var.toValue(),
        (try b.debugExpression(&.{})).toValue(),
    }, "");

    const half_var = try b.debugLocalVar(try b.metadataString("half"), file, sp, 9, int_ty);
    // A fragment of a 128-bit variable: DW_OP_LLVM_fragment 64 64.
    const frag_var = try b.debugLocalVar(try b.metadataString("wide"), file, sp, 10, pair_ty);
    wip.debug_location = .{ .location = .{ .line = 9, .column = 3, .scope = sp.toOptional(), .inlined_at = .none } };
    _ = try wip.callIntrinsic(.normal, .none, .@"dbg.value", &.{}, &.{
        (try wip.debugValue(try b.intValue(.i64, 21))).toValue(),
        half_var.toValue(),
        (try b.debugExpression(&.{})).toValue(),
    }, "");
    _ = try wip.callIntrinsic(.normal, .none, .@"dbg.value", &.{}, &.{
        (try wip.debugValue(doubled)).toValue(),
        frag_var.toValue(),
        (try b.debugExpression(&.{ 0x1000, 64, 64 })).toValue(),
    }, "");
    const unnamed_var = try b.debugLocalVar(null, file, sp, 11, int_ty);
    _ = try wip.callIntrinsic(.normal, .none, .@"dbg.value", &.{}, &.{
        (try wip.debugValue(doubled)).toValue(),
        unnamed_var.toValue(),
        (try b.debugExpression(&.{ 0x10, 1, 0x22 })).toValue(), // DW_OP_constu 1, DW_OP_plus
    }, "");

    wip.debug_location = .{ .location = .{ .line = 12, .column = 3, .scope = sp.toOptional(), .inlined_at = .none } };
    _ = try wip.ret(doubled);
    try wip.finish();
    return b;
}

/// Metadata strings and tuples: `metadataStringFmt`,
/// `metadataStringFromStrtabString`, `trailingMetadataString`, strings that
/// need escaping, `metadataTupleOptionals`, and `metadataConstant` of
/// several constant kinds. (`none` tuple entries:
/// `debug_tuple_none_entries`.)
pub fn debug_metadata_values(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "debug_metadata_values");
    errdefer b.deinit();
    const g = try b.addVariable(try b.strtabString("a_global"), .i32, .default);
    try g.setInitializer(try b.intConst(.i32, 0), &b);
    const formatted = try b.metadataStringFmt("fmt_{s}_{d}", .{ "string", 7 });
    const from_strtab = try b.metadataStringFromStrtabString(try b.strtabString("a_global"));
    try b.metadata_string_bytes.appendSlice(b.gpa, "trailing");
    const trailing = try b.trailingMetadataString();
    const escaped = try b.metadataString("quote\" backslash\\ newline\n byte\x01");
    const tuple = try b.metadataTupleOptionals(&.{
        formatted.toMetadata().toOptional(),
        from_strtab.toMetadata().toOptional(),
        trailing.toMetadata().toOptional(),
        escaped.toMetadata().toOptional(),
    });
    const constants = try b.metadataTuple(&.{
        try b.metadataConstant(try b.intConst(.i1, 1)),
        try b.metadataConstant(try b.intConst(.i128, -5)),
        try b.metadataConstant(try b.doubleConst(1.5)),
        try b.metadataConstant(try b.floatConst(-0.0)),
        try b.metadataConstant(g.toConst(&b)),
        try b.metadataConstant(try b.nullConst(.ptr)),
        try b.metadataConstant(try b.undefConst(.i8)),
        try b.metadataConstant(try b.poisonConst(.i16)),
        try b.metadataConstant(try b.zeroInitConst(try b.arrayType(2, .i8))),
    });
    const nested = try b.metadataTuple(&.{ tuple, constants, Builder.Metadata.empty_tuple });
    try b.addNamedMetadata(try b.string("values"), &.{ tuple, constants, nested });
    return b;
}

/// Debug info with `strip = true`: the builder emits none of it, and
/// `WipFunction` ignores debug locations. (Debug-info constructors assert
/// `!strip`, so only the location is set.)
pub fn debug_strip(gpa: Allocator) !Builder {
    var b = try Builder.init(.{
        .allocator = gpa,
        .name = "debug_strip",
        .triple = common.triple,
        .data_layout = common.data_layout,
        .strip = true,
    });
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.i32, &.{.i32}, .normal), try b.strtabString("stripped"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = true });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const r = try wip.bin(.add, wip.arg(0), try b.intValue(.i32, 1), "r");
    _ = try wip.ret(r);
    try wip.finish();
    return b;
}

/// A `DIFile` with no directory, printed as `directory: ""` (LLVM's null).
/// (gleamx fix: upstream omitted the field, which LLVM requires.)
pub fn debug_file_no_directory(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "debug_file_no_directory");
    errdefer b.deinit();
    const file = try b.debugFile(try b.metadataString("lonely.gleam"), null);
    const cu = try b.debugCompileUnit(file, try b.metadataString("gleam"), null, null, .{ .optimized = false });
    try b.addNamedMetadata(try b.string("llvm.dbg.cu"), &.{cu});
    try addDebugModuleFlags(&b);
    return b;
}

/// A `DISubroutineType` with no types tuple, printed as `types: null`.
/// (gleamx fix: upstream omitted the field, which LLVM requires.)
pub fn debug_subroutine_type_null(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "debug_subroutine_type_null");
    errdefer b.deinit();
    const file = try b.debugFile(try b.metadataString("sub.gleam"), try b.metadataString("/src"));
    const cu = try b.debugCompileUnit(file, try b.metadataString("gleam"), null, null, .{ .optimized = false });
    try b.addNamedMetadata(try b.string("llvm.dbg.cu"), &.{cu});
    try addDebugModuleFlags(&b);
    const f = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("untyped"), .default);
    const sp = try b.debugSubprogram(file, try b.metadataString("untyped"), null, 1, 1, try b.debugSubroutineType(null), .{
        .di_flags = .{},
        .sp_flags = .{ .Definition = true },
    }, cu);
    f.setSubprogram(sp, &b);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

/// Composite and derived types with a file and line, and a vector type.
/// (gleamx fix: upstream never printed `file:`/`line:` on
/// `DICompositeType`/`DIDerivedType` nor `DIFlagVector` on vectors, while
/// the bitcode records them.)
pub fn debug_types_file_line(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "debug_types_file_line");
    errdefer b.deinit();
    const file = try b.debugFile(try b.metadataString("types.gleam"), try b.metadataString("/src"));
    const cu = try b.debugCompileUnit(file, try b.metadataString("gleam"), null, null, .{ .optimized = false });
    try b.addNamedMetadata(try b.string("llvm.dbg.cu"), &.{cu});
    try addDebugModuleFlags(&b);
    const f64_ty = try b.debugFloatType(try b.metadataString("Float"), 64);
    const point = try b.debugStructType(try b.metadataString("Point"), file, cu, 5, null, 128, 64, try b.metadataTuple(&.{
        try b.debugMemberType(try b.metadataString("x"), file, null, 6, f64_ty, 64, 64, 0),
        try b.debugMemberType(try b.metadataString("y"), file, null, 7, f64_ty, 64, 64, 64),
    }));
    const alias = try b.debugTypedefType(try b.metadataString("Coord"), file, cu, 9, point, 0, 0, 0);
    const vector = try b.debugVectorType(null, null, null, 0, f64_ty, 256, 256, try b.metadataTuple(&.{
        try b.debugSubrange(try b.metadataConstant(try b.intConst(.i64, 0)), try b.metadataConstant(try b.intConst(.i64, 4))),
    }));
    const fn_ty = try b.debugSubroutineType(try b.metadataTuple(&.{ alias, vector }));
    const f = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("uses_types"), .default);
    const sp = try b.debugSubprogram(file, try b.metadataString("uses_types"), null, 20, 20, fn_ty, .{
        .di_flags = .{},
        .sp_flags = .{ .Definition = true },
    }, cu);
    f.setSubprogram(sp, &b);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

/// A lexical block as a debug-location scope and as the scope of an
/// inlined call site. The block is distinct, as LLVM's DIBuilder makes it.
/// (gleamx fix: upstream printed `distinct !DILexicalBlock` while the bitcode
/// recorded it as uniqued; both now say distinct.)
pub fn debug_lexical_block(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "debug_lexical_block");
    errdefer b.deinit();
    const file = try b.debugFile(try b.metadataString("block.gleam"), try b.metadataString("/src"));
    const cu = try b.debugCompileUnit(file, try b.metadataString("gleam"), null, null, .{ .optimized = false });
    try b.addNamedMetadata(try b.string("llvm.dbg.cu"), &.{cu});
    try addDebugModuleFlags(&b);
    const fn_ty = try b.debugSubroutineType(try b.metadataTuple(&.{}));
    const f = try b.addFunction(try b.fnType(.i32, &.{.i32}, .normal), try b.strtabString("scoped"), .default);
    const sp = try b.debugSubprogram(file, try b.metadataString("scoped"), null, 1, 1, fn_ty, .{
        .di_flags = .{},
        .sp_flags = .{ .Definition = true },
    }, cu);
    f.setSubprogram(sp, &b);
    const block = try b.debugLexicalBlock(sp, file, 2, 3);
    const inner = try b.debugLexicalBlock(block, file, 3, 5);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    wip.debug_location = .{ .location = .{ .line = 2, .column = 4, .scope = block.toOptional(), .inlined_at = .none } };
    const a = try wip.bin(.add, wip.arg(0), wip.arg(0), "a");
    wip.debug_location = .{ .location = .{ .line = 3, .column = 6, .scope = inner.toOptional(), .inlined_at = .none } };
    _ = try wip.ret(a);
    try wip.finish();
    return b;
}

/// Two lexical blocks with the same scope, file, line and column, each the
/// scope of its own debug location. gleamx fix: they stay two distinct
/// nodes (two scopes), as with LLVM's DIBuilder; an interned lexical block
/// merged them into one.
pub fn debug_lexical_block_same_position(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "debug_lexical_block_same_position");
    errdefer b.deinit();
    const file = try b.debugFile(try b.metadataString("blocks.gleam"), try b.metadataString("/src"));
    const cu = try b.debugCompileUnit(file, try b.metadataString("gleam"), null, null, .{ .optimized = false });
    try b.addNamedMetadata(try b.string("llvm.dbg.cu"), &.{cu});
    try addDebugModuleFlags(&b);
    const fn_ty = try b.debugSubroutineType(try b.metadataTuple(&.{}));
    const f = try b.addFunction(try b.fnType(.i32, &.{.i32}, .normal), try b.strtabString("two_blocks"), .default);
    const sp = try b.debugSubprogram(file, try b.metadataString("two_blocks"), null, 1, 1, fn_ty, .{
        .di_flags = .{},
        .sp_flags = .{ .Definition = true },
    }, cu);
    f.setSubprogram(sp, &b);
    const first = try b.debugLexicalBlock(sp, file, 2, 3);
    const second = try b.debugLexicalBlock(sp, file, 2, 3);
    std.debug.assert(first != second);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    wip.debug_location = .{ .location = .{ .line = 2, .column = 4, .scope = first.toOptional(), .inlined_at = .none } };
    const a = try wip.bin(.add, wip.arg(0), wip.arg(0), "a");
    wip.debug_location = .{ .location = .{ .line = 2, .column = 4, .scope = second.toOptional(), .inlined_at = .none } };
    const c = try wip.bin(.mul, a, a, "c");
    _ = try wip.ret(c);
    try wip.finish();
    return b;
}

/// `metadataTupleOptionals` with `none` entries, printed as `null`.
/// (gleamx fix: upstream printed another element in their place.)
pub fn debug_tuple_none_entries(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "debug_tuple_none_entries");
    errdefer b.deinit();
    const a = try b.metadataString("a");
    const tuple = try b.metadataTupleOptionals(&.{ .none, a.toMetadata().toOptional(), .none, .none });
    try b.addNamedMetadata(try b.string("with_nulls"), &.{tuple});
    return b;
}

/// Fields LLVM requires even when null, given none: a `DIFile` with neither
/// filename nor directory, a pointer type with no base type (`void *`) and an
/// enumerator with no name. They print as `filename: ""`, `directory: ""`,
/// `baseType: null` and `name: ""`, LLVM's spelling of null. (gleamx fix:
/// upstream left them out, which LLVM rejects.)
pub fn debug_required_fields_none(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "debug_required_fields_none");
    errdefer b.deinit();
    const file = try b.debugFile(try b.metadataString("required.gleam"), try b.metadataString("/src"));
    const cu = try b.debugCompileUnit(file, try b.metadataString("gleam"), null, null, .{ .optimized = false });
    try b.addNamedMetadata(try b.string("llvm.dbg.cu"), &.{cu});
    try addDebugModuleFlags(&b);
    const nameless_file = try b.debugFile(null, null);
    const void_ptr = try b.debugPointerType(null, null, null, 0, null, 64, 64, 0);
    const int_ty = try b.debugSignedType(try b.metadataString("Int"), 32);
    var big: std.math.big.int.Managed = try .init(gpa);
    defer big.deinit();
    try big.set(1);
    const kind = try b.debugEnumerationType(try b.metadataString("Kind"), nameless_file, cu, 3, int_ty, 32, 32, try b.metadataTuple(&.{
        try b.debugEnumerator(null, false, 32, big.toConst()),
    }));
    const fn_ty = try b.debugSubroutineType(try b.metadataTuple(&.{ void_ptr, kind }));
    const f = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("uses_nulls"), .default);
    const sp = try b.debugSubprogram(file, try b.metadataString("uses_nulls"), null, 1, 1, fn_ty, .{
        .di_flags = .{},
        .sp_flags = .{ .Definition = true },
    }, cu);
    f.setSubprogram(sp, &b);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}
