//! Larger cases that combine many features in one module, the way a code
//! generator uses the builder, plus a module large enough to need wide
//! bitcode abbreviations and value numbers.

const std = @import("std");
const Allocator = std.mem.Allocator;
const Builder = @import("../reference/Builder.zig");
const common = @import("common.zig");

/// A small program: a named struct type, string constants, a comdat, module
/// asm, attributes, a loop with phis (normal and open), a switch, calls
/// (direct, vararg, intrinsic), Roc's entry allocas, globals with debug info,
/// and debug locations throughout. `strip` turns all debug info and names
/// off.
fn buildProgram(b: *Builder, strip: bool) !void {
    var asm_text: std.Io.Writer.Allocating = .init(b.gpa);
    defer asm_text.deinit();
    try asm_text.writer.writeAll(".globl program_marker\nprogram_marker:");
    try b.finishModuleAsm(&asm_text);

    // Types.
    const list_ty = try b.opaqueType(try b.string("List"));
    b.namedTypeSetBody(list_ty, try b.structType(.normal, &.{ .ptr, .i64 }));
    const step_fn_ty = try b.fnType(.i64, &.{ .i64, .i64 }, .normal);
    const printf_ty = try b.fnType(.i32, &.{.ptr}, .vararg);

    // Globals.
    const greeting = try b.addVariable(try b.strtabString("greeting"), try b.arrayType(13, .i8), .default);
    try greeting.setInitializer(try b.stringConst(try b.string("total: %lld\n\x00")), b);
    greeting.setMutability(.constant, b);
    greeting.ptrConst(b).global.setLinkage(.private, b);
    greeting.ptrConst(b).global.setUnnamedAddr(.unnamed_addr, b);
    greeting.setAlignment(.fromByteUnits(1), b);

    const empty_list = try b.addVariable(try b.strtabString("empty_list"), list_ty, .default);
    try empty_list.setInitializer(try b.structConst(list_ty, &.{ try b.nullConst(.ptr), try b.intConst(.i64, 0) }), b);
    const shared_name = try b.strtabString("shared_table");
    const shared_comdat = try b.addComdat(shared_name, .any);
    const shared_table = try b.addVariable(shared_name, try b.arrayType(3, .i64), .default);
    try shared_table.setInitializer(try b.arrayConst(try b.arrayType(3, .i64), &.{
        try b.intConst(.i64, 1),
        try b.intConst(.i64, 2),
        try b.intConst(.i64, 3),
    }), b);
    shared_table.ptrConst(b).global.setLinkage(.linkonce_odr, b);
    shared_table.setComdat(shared_comdat, b);

    // Declarations.
    const printf = try b.addFunction(printf_ty, try b.strtabString("printf"), .default);
    var printf_fn_attrs = [_]Builder.Attribute.Index{try b.attr(.nounwind)};
    var printf_param_attrs = [_]Builder.Attribute.Index{ try b.attr(.nocapture), try b.attr(.readonly) };
    printf.setAttributes(try b.fnAttrs(&.{ try b.attrs(&printf_fn_attrs), .none, try b.attrs(&printf_param_attrs) }), b);

    // Debug info.
    var file: ?Builder.Metadata = null;
    var cu: ?Builder.Metadata = null;
    var int_di: ?Builder.Metadata = null;
    var step_di: ?Builder.Metadata = null;
    if (!strip) {
        file = try b.debugFile(try b.metadataString("program.gleam"), try b.metadataString("/src/app"));
        int_di = try b.debugSignedType(try b.metadataString("Int"), 64);
        step_di = try b.debugSubroutineType(try b.metadataTuple(&.{ int_di.?, int_di.?, int_di.? }));
        const table_di = try b.debugArrayType(null, null, null, 0, int_di.?, 192, 64, try b.metadataTuple(&.{
            try b.debugSubrange(try b.metadataConstant(try b.intConst(.i64, 0)), try b.metadataConstant(try b.intConst(.i64, 3))),
        }));
        const globals_fwd = try b.debugForwardReference();
        cu = try b.debugCompileUnit(file, try b.metadataString("gleam"), null, globals_fwd, .{ .optimized = true });
        const table_expr = try b.debugGlobalVarExpression(
            try b.debugGlobalVar(try b.metadataString("shared_table"), null, file, cu, 4, table_di, shared_table, .{ .local = false }),
            try b.debugExpression(&.{}),
        );
        shared_table.setGlobalVariableExpression(table_expr, b);
        b.resolveDebugForwardReference(globals_fwd, try b.metadataTuple(&.{table_expr}));
        try b.addNamedMetadata(try b.string("llvm.dbg.cu"), &.{cu.?});
        try b.addNamedMetadata(try b.string("llvm.module.flags"), &.{
            try b.metadataTuple(&.{
                try b.metadataConstant(try b.intConst(.i32, 2)),
                (try b.metadataString("Debug Info Version")).toMetadata(),
                try b.metadataConstant(try b.intConst(.i32, 3)),
            }),
            try b.metadataTuple(&.{
                try b.metadataConstant(try b.intConst(.i32, 7)),
                (try b.metadataString("Dwarf Version")).toMetadata(),
                try b.metadataConstant(try b.intConst(.i32, 5)),
            }),
        });
    }

    // `step(acc, x)`: a switch on `x % 3`.
    const step = try b.addFunction(step_fn_ty, try b.strtabString("step"), .default);
    step.setLinkage(.internal, b);
    step.setCallConv(.fastcc, b);
    var step_fn_attrs = [_]Builder.Attribute.Index{ try b.attr(.nounwind), try b.attr(.willreturn), try b.attr(.{ .memory = .{} }) };
    step.setAttributes(try b.fnAttrs(&.{try b.attrs(&step_fn_attrs)}), b);
    var step_sp: ?Builder.Metadata = null;
    if (!strip) {
        step_sp = try b.debugSubprogram(file, try b.metadataString("step"), try b.metadataString("app$step"), 10, 10, step_di, .{
            .di_flags = .{ .Prototyped = true },
            .sp_flags = .{ .Definition = true, .LocalToUnit = true, .Optimized = true },
        }, cu);
        step.setSubprogram(step_sp.?, b);
    }
    {
        var wip = try Builder.WipFunction.init(b, .{ .function = step, .strip = strip });
        defer wip.deinit();
        const entry = try wip.block(0, "entry");
        const zero = try wip.block(1, "zero");
        const one = try wip.block(1, "one");
        const other = try wip.block(1, "other");
        const done = try wip.block(3, "done");
        wip.cursor = .{ .block = entry };
        if (!strip) wip.debug_location = .{ .location = .{ .line = 11, .column = 3, .scope = step_sp.?.toOptional(), .inlined_at = .none } };
        const rem = try wip.bin(.urem, wip.arg(1), try b.intValue(.i64, 3), "rem");
        var sw = try wip.@"switch"(rem, other, 2, .none);
        try sw.addCase(try b.intConst(.i64, 0), zero, &wip);
        try sw.addCase(try b.intConst(.i64, 1), one, &wip);
        sw.finish(&wip);
        wip.cursor = .{ .block = zero };
        if (!strip) wip.debug_location = .{ .location = .{ .line = 12, .column = 5, .scope = step_sp.?.toOptional(), .inlined_at = .none } };
        const added = try wip.bin(.@"add nsw", wip.arg(0), wip.arg(1), "added");
        _ = try wip.br(done);
        wip.cursor = .{ .block = one };
        if (!strip) wip.debug_location = .{ .location = .{ .line = 13, .column = 5, .scope = step_sp.?.toOptional(), .inlined_at = .none } };
        const multiplied = try wip.bin(.mul, wip.arg(0), try b.intValue(.i64, 2), "multiplied");
        _ = try wip.br(done);
        wip.cursor = .{ .block = other };
        if (!strip) wip.debug_location = .{ .location = .{ .line = 14, .column = 5, .scope = step_sp.?.toOptional(), .inlined_at = .none } };
        const table_elem = try wip.gep(.inbounds, try b.arrayType(3, .i64), shared_table.toValue(b), &.{ try b.intValue(.i64, 0), rem }, "table_elem");
        const loaded = try wip.load(.normal, .i64, table_elem, .fromByteUnits(8), "loaded");
        const subtracted = try wip.bin(.sub, wip.arg(0), loaded, "subtracted");
        _ = try wip.br(done);
        wip.cursor = .{ .block = done };
        if (!strip) wip.debug_location = .{ .location = .{ .line = 15, .column = 3, .scope = step_sp.?.toOptional(), .inlined_at = .none } };
        const result = try wip.phi(.i64, "result");
        result.finish(&.{ added, multiplied, subtracted }, &.{ zero, one, other }, &wip);
        _ = try wip.ret(result.toValue());
        try wip.finish();
    }

    // `main(n)`: loop `i` from 0 to n accumulating with `step`, then print.
    const main_fn = try b.addFunction(try b.fnType(.i32, &.{.i64}, .normal), try b.strtabString("main"), .default);
    var main_sp: ?Builder.Metadata = null;
    if (!strip) {
        main_sp = try b.debugSubprogram(file, try b.metadataString("main"), null, 20, 20, step_di, .{
            .di_flags = .{},
            .sp_flags = .{ .Definition = true, .MainSubprogram = true },
        }, cu);
        main_fn.setSubprogram(main_sp.?, b);
    }
    {
        var wip = try Builder.WipFunction.init(b, .{ .function = main_fn, .strip = strip });
        defer wip.deinit();
        const entry = try wip.block(0, "entry");
        const loop = try wip.block(0, "loop");
        const exit = try wip.block(1, "exit");
        wip.cursor = .{ .block = entry };
        if (!strip) wip.debug_location = .{ .location = .{ .line = 21, .column = 3, .scope = main_sp.?.toOptional(), .inlined_at = .none } };
        const total_slot = try wip.allocaInEntry(.i64, .none, .fromByteUnits(8), .default, "total_slot");
        _ = try wip.callIntrinsic(.normal, .none, .@"lifetime.start", &.{.ptr}, &.{total_slot}, "");
        _ = try wip.br(loop);

        wip.cursor = .{ .block = loop };
        if (!strip) wip.debug_location = .{ .location = .{ .line = 22, .column = 5, .scope = main_sp.?.toOptional(), .inlined_at = .none } };
        const i = try wip.openPhi(.i64, "i");
        const acc = try wip.openPhi(.i64, "acc");
        const next_acc = try wip.call(.normal, .fastcc, step.ptrConst(b).attributes, step_fn_ty, step.toValue(b), &.{ acc.toValue(), i.toValue() }, "next_acc");
        const next_i = try wip.bin(.@"add nuw", i.toValue(), try b.intValue(.i64, 1), "next_i");
        const more = try wip.icmp(.ult, next_i, wip.arg(0), "more");
        _ = try wip.brCond(more, loop, exit, .none);
        try i.finishOpen(&.{ try b.intValue(.i64, 0), next_i }, &.{ entry, loop }, &wip);
        try acc.finishOpen(&.{ try b.intValue(.i64, 0), next_acc }, &.{ entry, loop }, &wip);

        wip.cursor = .{ .block = exit };
        if (!strip) wip.debug_location = .{ .location = .{ .line = 23, .column = 3, .scope = main_sp.?.toOptional(), .inlined_at = .none } };
        _ = try wip.store(.normal, next_acc, total_slot, .fromByteUnits(8));
        const total = try wip.load(.normal, .i64, total_slot, .fromByteUnits(8), "total");
        _ = try wip.call(.normal, .ccc, printf.ptrConst(b).attributes, printf_ty, printf.toValue(b), &.{ greeting.toValue(b), total }, "printed");
        _ = try wip.callIntrinsic(.normal, .none, .@"lifetime.end", &.{.ptr}, &.{total_slot}, "");
        const code = try wip.conv(.unneeded, total, .unneeded, .i32, "code");
        _ = try wip.ret(code);
        try wip.finish();
    }
}

/// The combined program with debug info and names.
pub fn combined_program(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "combined_program");
    errdefer b.deinit();
    try buildProgram(&b, false);
    return b;
}

/// The combined program with `strip = true`.
pub fn combined_program_stripped(gpa: Allocator) !Builder {
    var b = try Builder.init(.{
        .allocator = gpa,
        .name = "combined_program_stripped",
        .triple = common.triple,
        .data_layout = common.data_layout,
        .strip = true,
    });
    errdefer b.deinit();
    try buildProgram(&b, true);
    return b;
}

/// A module with hundreds of types, globals, constants and instructions, so
/// the bitcode needs wide type indices and large relative value numbers.
pub fn combined_large(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "combined_large");
    errdefer b.deinit();
    var i: u32 = 0;
    while (i < 300) : (i += 1) {
        const ty = try b.intType(@intCast(i + 1));
        const v = try b.addVariable(try b.strtabStringFmt("g{d}", .{i}), ty, .default);
        try v.setInitializer(try b.intConst(ty, i), &b);
    }
    const f = try b.addFunction(try b.fnType(.i64, &.{.i64}, .normal), try b.strtabString("chain"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    const entry = try wip.block(0, "entry");
    const exit = try wip.block(1, "exit");
    wip.cursor = .{ .block = entry };
    const first = try wip.bin(.add, wip.arg(0), try b.intValue(.i64, 1), "v");
    var last = first;
    var j: u32 = 0;
    while (j < 600) : (j += 1) {
        last = try wip.bin(if (j % 2 == 0) .xor else .add, last, try b.intValue(.i64, j), "v");
    }
    _ = try wip.br(exit);
    wip.cursor = .{ .block = exit };
    // Refer back to the first value from far away.
    const sum = try wip.bin(.add, last, first, "sum");
    _ = try wip.ret(sum);
    try wip.finish();
    return b;
}
