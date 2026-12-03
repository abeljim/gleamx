//! Module-level options: triple, data layout, strip, source filename, target
//! derivation, module asm, comdats, named metadata and module flags.

const std = @import("std");
const Allocator = std.mem.Allocator;
const Builder = @import("../reference/Builder.zig");
const common = @import("common.zig");

/// Explicit triple, data layout and source filename; one global.
pub fn module_basic(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "module_basic.c");
    errdefer b.deinit();
    const v = try b.addVariable(try b.strtabString("answer"), .i32, .default);
    try v.setInitializer(try b.intConst(.i32, 42), &b);
    return b;
}

/// `strip = true`: no value or block names and no debug info.
pub fn module_strip(gpa: Allocator) !Builder {
    var b = try Builder.init(.{
        .allocator = gpa,
        .name = "module_strip",
        .triple = common.triple,
        .data_layout = common.data_layout,
        .strip = true,
    });
    errdefer b.deinit();
    const f = try b.addFunction(
        try b.fnType(.i32, &.{ .i32, .i32 }, .normal),
        try b.strtabString("add"),
        .default,
    );
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = true });
    defer wip.deinit();
    const entry = try wip.block(0, "entry");
    const exit = try wip.block(1, "exit");
    wip.cursor = .{ .block = entry };
    const sum = try wip.bin(.add, wip.arg(0), wip.arg(1), "sum");
    _ = try wip.br(exit);
    wip.cursor = .{ .block = exit };
    const doubled = try wip.bin(.mul, sum, try b.intValue(.i32, 2), "doubled");
    _ = try wip.ret(doubled);
    try wip.finish();
    return b;
}

/// The same function as `module_strip`, with `strip = false`.
pub fn module_no_strip(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "module_no_strip");
    errdefer b.deinit();
    const f = try b.addFunction(
        try b.fnType(.i32, &.{ .i32, .i32 }, .normal),
        try b.strtabString("add"),
        .default,
    );
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    const entry = try wip.block(0, "entry");
    const exit = try wip.block(1, "exit");
    wip.cursor = .{ .block = entry };
    const sum = try wip.bin(.add, wip.arg(0), wip.arg(1), "sum");
    _ = try wip.br(exit);
    wip.cursor = .{ .block = exit };
    const doubled = try wip.bin(.mul, sum, try b.intValue(.i32, 2), "doubled");
    _ = try wip.ret(doubled);
    try wip.finish();
    return b;
}

/// No `name`: no `source_filename` line.
pub fn module_no_source_filename(gpa: Allocator) !Builder {
    var b = try Builder.init(.{
        .allocator = gpa,
        .triple = common.triple,
        .data_layout = common.data_layout,
        .strip = false,
    });
    errdefer b.deinit();
    _ = try b.addVariable(try b.strtabString("x"), .i8, .default);
    return b;
}

/// A source filename that needs escaping.
pub fn module_source_filename_escaped(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "dir with space/quote\"back\\slash\ttab\xc3\xa9.c");
    errdefer b.deinit();
    _ = try b.addVariable(try b.strtabString("x"), .i8, .default);
    return b;
}

/// `Options.triple` and `Options.data_layout` for a 32-bit target (Roc's
/// wasm layout from `upgrade_test.zig`).
pub fn module_custom_triple_layout(gpa: Allocator) !Builder {
    var b = try Builder.init(.{
        .allocator = gpa,
        .name = "module_custom_triple_layout",
        .triple = "wasm32-unknown-unknown",
        .data_layout = "e-m:e-p:32:32-i64:64-n8:16:32-S128",
        .strip = false,
    });
    errdefer b.deinit();
    const v = try b.addVariable(try b.strtabString("p"), .ptr, .default);
    try v.setInitializer(try b.nullConst(.ptr), &b);
    return b;
}

/// Data layout with every spec kind `DataLayout.parseString` handles:
/// endianness, pointer specs with address space names, non-integral address
/// spaces, int/float/vector specs, `ve`, aggregate alignment and native widths.
pub fn module_data_layout_all_specs(gpa: Allocator) !Builder {
    var b = try Builder.init(.{
        .allocator = gpa,
        .name = "module_data_layout_all_specs",
        .triple = common.triple,
        .data_layout = "E-m:e-p:64:64:64:32-p1:32:32-p2:128:128:128:64-i1:8:8-i8:8:32-i16:16:32-i64:64-i128:128-f16:16-f80:128-f128:128-v64:64-v128:128:128-a:0:64-n8:16:32:64-ni:2-S128",
        .strip = false,
    });
    errdefer b.deinit();
    _ = try b.addVariable(try b.strtabString("x"), .i64, .default);
    return b;
}

/// Triple and data layout derived from `Options.target`: x86_64-linux-gnu.
pub fn module_target_x86_64_linux_gnu(gpa: Allocator) !Builder {
    const os = std.Target.Os.Tag.linux.defaultVersionRange(.x86_64, .gnu);
    const target: std.Target = .{
        .cpu = .baseline(.x86_64, os),
        .os = os,
        .abi = .gnu,
        .ofmt = .elf,
    };
    var b = try Builder.init(.{ .allocator = gpa, .name = "module_target_x86_64_linux_gnu", .target = &target, .strip = false });
    errdefer b.deinit();
    _ = try b.addVariable(try b.strtabString("x"), .i32, .default);
    return b;
}

/// Triple and data layout derived from `Options.target`: aarch64-macos.
pub fn module_target_aarch64_macos(gpa: Allocator) !Builder {
    const os = std.Target.Os.Tag.macos.defaultVersionRange(.aarch64, .none);
    const target: std.Target = .{
        .cpu = .baseline(.aarch64, os),
        .os = os,
        .abi = .none,
        .ofmt = .macho,
    };
    var b = try Builder.init(.{ .allocator = gpa, .name = "module_target_aarch64_macos", .target = &target, .strip = false });
    errdefer b.deinit();
    _ = try b.addVariable(try b.strtabString("x"), .i32, .default);
    return b;
}

/// Triple and data layout derived from `Options.target`: wasm32-wasi-musl.
pub fn module_target_wasm32_wasi(gpa: Allocator) !Builder {
    const os = std.Target.Os.Tag.wasi.defaultVersionRange(.wasm32, .musl);
    const target: std.Target = .{
        .cpu = .baseline(.wasm32, os),
        .os = os,
        .abi = .musl,
        .ofmt = .wasm,
    };
    var b = try Builder.init(.{ .allocator = gpa, .name = "module_target_wasm32_wasi", .target = &target, .strip = false });
    errdefer b.deinit();
    _ = try b.addVariable(try b.strtabString("x"), .i32, .default);
    return b;
}

/// Triple and data layout derived from `Options.target`: x86-windows-msvc.
pub fn module_target_x86_windows_msvc(gpa: Allocator) !Builder {
    const os = std.Target.Os.Tag.windows.defaultVersionRange(.x86, .msvc);
    const target: std.Target = .{
        .cpu = .baseline(.x86, os),
        .os = os,
        .abi = .msvc,
        .ofmt = .coff,
    };
    var b = try Builder.init(.{ .allocator = gpa, .name = "module_target_x86_windows_msvc", .target = &target, .strip = false });
    errdefer b.deinit();
    _ = try b.addVariable(try b.strtabString("x"), .i32, .default);
    return b;
}

/// Triple and data layout derived from `Options.target`: riscv64-linux-musl.
pub fn module_target_riscv64_linux_musl(gpa: Allocator) !Builder {
    const os = std.Target.Os.Tag.linux.defaultVersionRange(.riscv64, .musl);
    const target: std.Target = .{
        .cpu = .baseline(.riscv64, os),
        .os = os,
        .abi = .musl,
        .ofmt = .elf,
    };
    var b = try Builder.init(.{ .allocator = gpa, .name = "module_target_riscv64_linux_musl", .target = &target, .strip = false });
    errdefer b.deinit();
    _ = try b.addVariable(try b.strtabString("x"), .i32, .default);
    return b;
}

/// Triple and data layout derived from `Options.target`: amdgcn-amdhsa
/// (a layout with many pointer specs and non-integral address spaces).
pub fn module_target_amdgcn_amdhsa(gpa: Allocator) !Builder {
    const os = std.Target.Os.Tag.amdhsa.defaultVersionRange(.amdgcn, .none);
    const target: std.Target = .{
        .cpu = .baseline(.amdgcn, os),
        .os = os,
        .abi = .none,
        .ofmt = .elf,
    };
    var b = try Builder.init(.{ .allocator = gpa, .name = "module_target_amdgcn_amdhsa", .target = &target, .strip = false });
    errdefer b.deinit();
    _ = try b.addVariable(try b.strtabString("x"), .i32, .default);
    return b;
}

/// One `finishModuleAsm` contribution without a trailing newline.
pub fn module_asm_single(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "module_asm_single");
    errdefer b.deinit();
    var aw: std.Io.Writer.Allocating = .init(gpa);
    defer aw.deinit();
    try aw.writer.writeAll(".globl marker\nmarker:\n  nop");
    try b.finishModuleAsm(&aw);
    return b;
}

/// Several `finishModuleAsm` contributions accumulate (Roc), with and
/// without trailing newlines, including text that needs escaping.
pub fn module_asm_multiple(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "module_asm_multiple");
    errdefer b.deinit();
    var first: std.Io.Writer.Allocating = .init(gpa);
    defer first.deinit();
    try first.writer.writeAll(".section .text.first");
    try b.finishModuleAsm(&first);
    var second: std.Io.Writer.Allocating = .init(gpa);
    defer second.deinit();
    try second.writer.writeAll(".ascii \"quote\\\"d\"\n");
    try b.finishModuleAsm(&second);
    var third: std.Io.Writer.Allocating = .init(gpa);
    defer third.deinit();
    try third.writer.writeAll("  nop\n  nop");
    try b.finishModuleAsm(&third);
    return b;
}

/// Comdat with selection kind `any` on a variable of the same name.
pub fn module_comdat_any(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "module_comdat_any");
    errdefer b.deinit();
    const name = try b.strtabString("shared_any");
    const comdat = try b.addComdat(name, .any);
    const v = try b.addVariable(name, .i32, .default);
    try v.setInitializer(try b.intConst(.i32, 1), &b);
    v.ptrConst(&b).global.setLinkage(.linkonce_odr, &b);
    v.setComdat(comdat, &b);
    return b;
}

/// Comdat with selection kind `exactmatch`.
pub fn module_comdat_exactmatch(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "module_comdat_exactmatch");
    errdefer b.deinit();
    const name = try b.strtabString("shared_exact");
    const comdat = try b.addComdat(name, .exactmatch);
    const v = try b.addVariable(name, .i32, .default);
    try v.setInitializer(try b.intConst(.i32, 2), &b);
    v.ptrConst(&b).global.setLinkage(.linkonce_odr, &b);
    v.setComdat(comdat, &b);
    return b;
}

/// Comdat with selection kind `largest`.
pub fn module_comdat_largest(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "module_comdat_largest");
    errdefer b.deinit();
    const name = try b.strtabString("shared_largest");
    const comdat = try b.addComdat(name, .largest);
    const v = try b.addVariable(name, try b.arrayType(4, .i32), .default);
    try v.setInitializer(try b.zeroInitConst(try b.arrayType(4, .i32)), &b);
    v.ptrConst(&b).global.setLinkage(.weak_odr, &b);
    v.setComdat(comdat, &b);
    return b;
}

/// Comdat with selection kind `nodeduplicate`.
pub fn module_comdat_nodeduplicate(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "module_comdat_nodeduplicate");
    errdefer b.deinit();
    const name = try b.strtabString("shared_nodedup");
    const comdat = try b.addComdat(name, .nodeduplicate);
    const v = try b.addVariable(name, .i64, .default);
    try v.setInitializer(try b.intConst(.i64, 3), &b);
    v.setComdat(comdat, &b);
    return b;
}

/// Comdat with selection kind `samesize`.
pub fn module_comdat_samesize(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "module_comdat_samesize");
    errdefer b.deinit();
    const name = try b.strtabString("shared_samesize");
    const comdat = try b.addComdat(name, .samesize);
    const v = try b.addVariable(name, .i16, .default);
    try v.setInitializer(try b.intConst(.i16, 4), &b);
    v.ptrConst(&b).global.setLinkage(.linkonce_odr, &b);
    v.setComdat(comdat, &b);
    return b;
}

/// Several globals in one comdat whose name differs from theirs
/// (`comdat($name)`), a function in its own comdat, and a comdat name that
/// needs quoting.
pub fn module_comdat_groups(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "module_comdat_groups");
    errdefer b.deinit();
    const group = try b.addComdat(try b.strtabString("group"), .any);
    const quoted = try b.addComdat(try b.strtabString("needs quoting"), .any);

    const data = try b.addVariable(try b.strtabString("group_data"), .i32, .default);
    try data.setInitializer(try b.intConst(.i32, 7), &b);
    data.ptrConst(&b).global.setLinkage(.linkonce_odr, &b);
    data.setComdat(group, &b);

    const quoted_data = try b.addVariable(try b.strtabString("quoted_data"), .i8, .default);
    try quoted_data.setInitializer(try b.intConst(.i8, 1), &b);
    quoted_data.ptrConst(&b).global.setLinkage(.linkonce_odr, &b);
    quoted_data.setComdat(quoted, &b);

    const f_name = try b.strtabString("group_fn");
    const f_comdat = try b.addComdat(f_name, .any);
    const f = try b.addFunction(try b.fnType(.void, &.{}, .normal), f_name, .default);
    f.setLinkage(.linkonce_odr, &b);
    f.setComdat(f_comdat, &b);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    _ = try wip.retVoid();
    try wip.finish();

    const g = try b.addFunction(try b.fnType(.i32, &.{}, .normal), try b.strtabString("group_member_fn"), .default);
    g.setLinkage(.linkonce_odr, &b);
    g.setComdat(group, &b);
    var wip_g = try Builder.WipFunction.init(&b, .{ .function = g, .strip = false });
    defer wip_g.deinit();
    wip_g.cursor = .{ .block = try wip_g.block(0, "entry") };
    _ = try wip_g.ret(try b.intValue(.i32, 0));
    try wip_g.finish();
    return b;
}

/// Named metadata with several tuples, an empty tuple, and no operands.
pub fn module_named_metadata(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "module_named_metadata");
    errdefer b.deinit();
    const s = try b.metadataString("hello");
    const t1 = try b.metadataTuple(&.{s.toMetadata()});
    const t2 = try b.metadataTuple(&.{ s.toMetadata(), try b.metadataConstant(try b.intConst(.i64, -1)) });
    const empty = try b.metadataTuple(&.{});
    try b.addNamedMetadata(try b.string("my.named"), &.{ t1, t2, empty });
    try b.addNamedMetadata(try b.string("empty.named"), &.{});
    return b;
}

/// Named metadata whose name is not a valid identifier: LLVM escapes it
/// (`!needs\5Cescape`). (gleamx fix: upstream printed a quoted string, which
/// LLVM does not accept.)
pub fn module_named_metadata_escaped(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "module_named_metadata_escaped");
    errdefer b.deinit();
    const t = try b.metadataTuple(&.{(try b.metadataString("x")).toMetadata()});
    try b.addNamedMetadata(try b.string("needs\\escape"), &.{t});
    return b;
}

/// `llvm.module.flags` with every merge behaviour LLVM defines.
pub fn module_flags(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "module_flags");
    errdefer b.deinit();
    const error_flag = try b.metadataTuple(&.{
        try b.metadataConstant(try b.intConst(.i32, 1)),
        (try b.metadataString("error flag")).toMetadata(),
        try b.metadataConstant(try b.intConst(.i32, 1)),
    });
    const warning_flag = try b.metadataTuple(&.{
        try b.metadataConstant(try b.intConst(.i32, 2)),
        (try b.metadataString("Debug Info Version")).toMetadata(),
        try b.metadataConstant(try b.intConst(.i32, 3)),
    });
    const append_flag = try b.metadataTuple(&.{
        try b.metadataConstant(try b.intConst(.i32, 5)),
        (try b.metadataString("append list")).toMetadata(),
        try b.metadataTuple(&.{(try b.metadataString("a")).toMetadata()}),
    });
    const max_flag = try b.metadataTuple(&.{
        try b.metadataConstant(try b.intConst(.i32, 7)),
        (try b.metadataString("Dwarf Version")).toMetadata(),
        try b.metadataConstant(try b.intConst(.i32, 5)),
    });
    const min_flag = try b.metadataTuple(&.{
        try b.metadataConstant(try b.intConst(.i32, 8)),
        (try b.metadataString("min flag")).toMetadata(),
        try b.metadataConstant(try b.intConst(.i32, 4)),
    });
    const override_flag = try b.metadataTuple(&.{
        try b.metadataConstant(try b.intConst(.i32, 4)),
        (try b.metadataString("PIC Level")).toMetadata(),
        try b.metadataConstant(try b.intConst(.i32, 2)),
    });
    try b.addNamedMetadata(try b.string("llvm.module.flags"), &.{
        error_flag,
        warning_flag,
        append_flag,
        max_flag,
        min_flag,
        override_flag,
    });
    return b;
}

/// The string interning helpers, made visible through names and sections:
/// `string`, `stringNull`, `stringIfExists`, `fmt`, `trailingString`,
/// `strtabString`, `strtabStringFmt`, `trailingStrtabString` and
/// `strtabStringIfExists`.
pub fn module_strings(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "module_strings");
    errdefer b.deinit();
    const section = try b.string(".data.strings");
    std.debug.assert(b.stringIfExists(".data.strings").? == section);
    std.debug.assert(b.stringIfExists("never interned") == null);
    const formatted_section = try b.fmt(".data.{s}.{d}", .{ "fmt", 3 });
    try b.string_bytes.appendSlice(b.gpa, ".data.trailing");
    const trailing_section = try b.trailingString();
    const with_nul = try b.stringNull("nul terminated");

    const a = try b.addVariable(try b.strtabString("plain_name"), .i8, .default);
    try a.setInitializer(try b.intConst(.i8, 1), &b);
    a.setSection(section, &b);
    const c = try b.addVariable(try b.strtabStringFmt("fmt_name_{d}", .{7}), .i8, .default);
    try c.setInitializer(try b.intConst(.i8, 2), &b);
    c.setSection(formatted_section, &b);
    try b.strtab_string_bytes.appendSlice(b.gpa, "trailing_name");
    const d = try b.addVariable(try b.trailingStrtabString(), .i8, .default);
    try d.setInitializer(try b.intConst(.i8, 3), &b);
    d.setSection(trailing_section, &b);
    const e = try b.addVariable(try b.strtabString("string_with_nul"), try b.arrayType(15, .i8), .default);
    try e.setInitializer(try b.stringConst(with_nul), &b);
    std.debug.assert(b.strtabStringIfExists("plain_name") != null);
    return b;
}
