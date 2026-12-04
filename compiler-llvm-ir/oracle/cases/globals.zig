//! Global variables, aliases and functions, and every per-global property.

const std = @import("std");
const Allocator = std.mem.Allocator;
const Builder = @import("../reference/Builder.zig");
const common = @import("common.zig");

/// One variable per `Linkage`, each in a form LLVM accepts for it.
pub fn globals_linkage(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "globals_linkage");
    errdefer b.deinit();
    const one = try b.intConst(.i32, 1);

    const v_private = try b.addVariable(try b.strtabString("v_private"), .i32, .default);
    try v_private.setInitializer(one, &b);
    v_private.ptrConst(&b).global.setLinkage(.private, &b);

    const v_internal = try b.addVariable(try b.strtabString("v_internal"), .i32, .default);
    try v_internal.setInitializer(one, &b);
    v_internal.ptrConst(&b).global.setLinkage(.internal, &b);

    const v_weak = try b.addVariable(try b.strtabString("v_weak"), .i32, .default);
    try v_weak.setInitializer(one, &b);
    v_weak.ptrConst(&b).global.setLinkage(.weak, &b);

    const v_weak_odr = try b.addVariable(try b.strtabString("v_weak_odr"), .i32, .default);
    try v_weak_odr.setInitializer(one, &b);
    v_weak_odr.ptrConst(&b).global.setLinkage(.weak_odr, &b);

    const v_linkonce = try b.addVariable(try b.strtabString("v_linkonce"), .i32, .default);
    try v_linkonce.setInitializer(one, &b);
    v_linkonce.ptrConst(&b).global.setLinkage(.linkonce, &b);

    const v_linkonce_odr = try b.addVariable(try b.strtabString("v_linkonce_odr"), .i32, .default);
    try v_linkonce_odr.setInitializer(one, &b);
    v_linkonce_odr.ptrConst(&b).global.setLinkage(.linkonce_odr, &b);

    const v_available_externally = try b.addVariable(try b.strtabString("v_available_externally"), .i32, .default);
    try v_available_externally.setInitializer(one, &b);
    v_available_externally.ptrConst(&b).global.setLinkage(.available_externally, &b);

    const appending_ty = try b.arrayType(2, .ptr);
    const v_appending = try b.addVariable(try b.strtabString("v_appending"), appending_ty, .default);
    try v_appending.setInitializer(try b.arrayConst(appending_ty, &.{
        v_internal.toConst(&b),
        v_private.toConst(&b),
    }), &b);
    v_appending.ptrConst(&b).global.setLinkage(.appending, &b);

    const v_common = try b.addVariable(try b.strtabString("v_common"), .i32, .default);
    try v_common.setInitializer(try b.zeroInitConst(.i32), &b);
    v_common.ptrConst(&b).global.setLinkage(.common, &b);

    const v_extern_weak = try b.addVariable(try b.strtabString("v_extern_weak"), .i32, .default);
    v_extern_weak.ptrConst(&b).global.setLinkage(.extern_weak, &b);

    const v_external_def = try b.addVariable(try b.strtabString("v_external_def"), .i32, .default);
    try v_external_def.setInitializer(one, &b);
    v_external_def.ptrConst(&b).global.setLinkage(.external, &b);

    const v_external_decl = try b.addVariable(try b.strtabString("v_external_decl"), .i32, .default);
    v_external_decl.ptrConst(&b).global.setLinkage(.external, &b);
    return b;
}

/// Every `Visibility`, on definitions and a declaration.
pub fn globals_visibility(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "globals_visibility");
    errdefer b.deinit();
    const v_default = try b.addVariable(try b.strtabString("v_default"), .i32, .default);
    try v_default.setInitializer(try b.intConst(.i32, 0), &b);
    v_default.ptrConst(&b).global.setVisibility(.default, &b);

    const v_hidden = try b.addVariable(try b.strtabString("v_hidden"), .i32, .default);
    try v_hidden.setInitializer(try b.intConst(.i32, 0), &b);
    v_hidden.ptrConst(&b).global.setVisibility(.hidden, &b);

    const v_protected = try b.addVariable(try b.strtabString("v_protected"), .i32, .default);
    try v_protected.setInitializer(try b.intConst(.i32, 0), &b);
    v_protected.ptrConst(&b).global.setVisibility(.protected, &b);

    const v_hidden_decl = try b.addVariable(try b.strtabString("v_hidden_decl"), .i32, .default);
    v_hidden_decl.ptrConst(&b).global.setVisibility(.hidden, &b);

    // Internal linkage resets visibility to default (`updateDsoLocal`).
    const v_internal_hidden = try b.addVariable(try b.strtabString("v_internal_hidden"), .i32, .default);
    try v_internal_hidden.setInitializer(try b.intConst(.i32, 0), &b);
    v_internal_hidden.ptrConst(&b).global.setVisibility(.hidden, &b);
    v_internal_hidden.ptrConst(&b).global.setLinkage(.internal, &b);

    const f = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("f_protected"), .default);
    f.ptrConst(&b).global.setVisibility(.protected, &b);
    return b;
}

/// Every `DllStorageClass`.
pub fn globals_dll_storage(gpa: Allocator) !Builder {
    var b = try Builder.init(.{
        .allocator = gpa,
        .name = "globals_dll_storage",
        .triple = "x86_64-pc-windows-msvc",
        .data_layout = "e-m:w-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128",
        .strip = false,
    });
    errdefer b.deinit();
    const v_default = try b.addVariable(try b.strtabString("v_default"), .i32, .default);
    try v_default.setInitializer(try b.intConst(.i32, 0), &b);
    v_default.ptrConst(&b).global.setDllStorageClass(.default, &b);

    const v_import = try b.addVariable(try b.strtabString("v_import"), .i32, .default);
    v_import.ptrConst(&b).global.setDllStorageClass(.dllimport, &b);

    const v_export = try b.addVariable(try b.strtabString("v_export"), .i32, .default);
    try v_export.setInitializer(try b.intConst(.i32, 0), &b);
    v_export.ptrConst(&b).global.setDllStorageClass(.dllexport, &b);

    const f_import = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("f_import"), .default);
    f_import.ptrConst(&b).global.setDllStorageClass(.dllimport, &b);
    return b;
}

/// Every `ThreadLocal` mode.
pub fn globals_thread_local(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "globals_thread_local");
    errdefer b.deinit();
    const v_default = try b.addVariable(try b.strtabString("tl_default"), .i32, .default);
    try v_default.setInitializer(try b.intConst(.i32, 0), &b);
    v_default.setThreadLocal(.default, &b);

    const v_general = try b.addVariable(try b.strtabString("tl_generaldynamic"), .i32, .default);
    try v_general.setInitializer(try b.intConst(.i32, 0), &b);
    v_general.setThreadLocal(.generaldynamic, &b);

    const v_local = try b.addVariable(try b.strtabString("tl_localdynamic"), .i32, .default);
    try v_local.setInitializer(try b.intConst(.i32, 0), &b);
    v_local.setThreadLocal(.localdynamic, &b);

    const v_initial = try b.addVariable(try b.strtabString("tl_initialexec"), .i32, .default);
    v_initial.setThreadLocal(.initialexec, &b);

    const v_localexec = try b.addVariable(try b.strtabString("tl_localexec"), .i32, .default);
    try v_localexec.setInitializer(try b.intConst(.i32, 0), &b);
    v_localexec.setThreadLocal(.localexec, &b);
    return b;
}

/// Every `UnnamedAddr`, on variables and functions.
pub fn globals_unnamed_addr(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "globals_unnamed_addr");
    errdefer b.deinit();
    const v_default = try b.addVariable(try b.strtabString("v_default"), .i8, .default);
    try v_default.setInitializer(try b.intConst(.i8, 0), &b);
    v_default.ptrConst(&b).global.setUnnamedAddr(.default, &b);

    const v_unnamed = try b.addVariable(try b.strtabString("v_unnamed"), .i8, .default);
    try v_unnamed.setInitializer(try b.intConst(.i8, 0), &b);
    v_unnamed.ptrConst(&b).global.setUnnamedAddr(.unnamed_addr, &b);

    const v_local_unnamed = try b.addVariable(try b.strtabString("v_local_unnamed"), .i8, .default);
    try v_local_unnamed.setInitializer(try b.intConst(.i8, 0), &b);
    v_local_unnamed.ptrConst(&b).global.setUnnamedAddr(.local_unnamed_addr, &b);

    const f = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("f_unnamed"), .default);
    f.setUnnamedAddr(.unnamed_addr, &b);
    const g = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("f_local_unnamed"), .default);
    g.setUnnamedAddr(.local_unnamed_addr, &b);
    return b;
}

/// Variables and functions in non-default address spaces.
pub fn globals_addr_space(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "globals_addr_space");
    errdefer b.deinit();
    const v1 = try b.addVariable(try b.strtabString("in_as1"), .i32, @fromBackingInt(1));
    try v1.setInitializer(try b.intConst(.i32, 1), &b);
    const v3 = try b.addVariable(try b.strtabString("in_as3"), .i32, @fromBackingInt(3));
    v3.ptrConst(&b).global.setLinkage(.external, &b);
    const v_gs = try b.addVariable(try b.strtabString("in_gs"), .i64, Builder.AddrSpace.x86.gs);
    try v_gs.setInitializer(try b.intConst(.i64, 0), &b);
    const ptr_as1 = try b.ptrType(@fromBackingInt(1));
    const v_ptr = try b.addVariable(try b.strtabString("ptr_to_as1"), ptr_as1, .default);
    try v_ptr.setInitializer(v1.toConst(&b), &b);
    _ = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("f_as2"), @fromBackingInt(2));
    return b;
}

/// The `externally_initialized` flag.
pub fn globals_externally_initialized(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "globals_externally_initialized");
    errdefer b.deinit();
    const v = try b.addVariable(try b.strtabString("ext_init"), .i32, .default);
    try v.setInitializer(try b.intConst(.i32, 5), &b);
    v.ptrConst(&b).global.ptr(&b).externally_initialized = .externally_initialized;
    const w = try b.addVariable(try b.strtabString("not_ext_init"), .i32, .default);
    try w.setInitializer(try b.intConst(.i32, 5), &b);
    return b;
}

/// Sections on variables and functions, including one that needs quoting.
pub fn globals_section(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "globals_section");
    errdefer b.deinit();
    const v = try b.addVariable(try b.strtabString("in_section"), .i32, .default);
    try v.setInitializer(try b.intConst(.i32, 1), &b);
    v.setSection(try b.string(".data.custom"), &b);
    const w = try b.addVariable(try b.strtabString("in_odd_section"), .i32, .default);
    try w.setInitializer(try b.intConst(.i32, 2), &b);
    w.setSection(try b.string("__DATA,\"odd\\name\""), &b);
    const x = try b.addVariable(try b.strtabString("same_section"), .i32, .default);
    try x.setInitializer(try b.intConst(.i32, 3), &b);
    x.setSection(try b.string(".data.custom"), &b);
    const f = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("f_in_section"), .default);
    f.setSection(try b.string(".text.custom"), &b);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

/// `Global.partition` on variables, a function declaration and definition
/// and an alias, with other properties set, and a partition name that needs
/// escaping. gleamx fix: upstream stored the partition but never emitted it;
/// it is now printed (`partition "..."`) and written in the GLOBALVAR,
/// FUNCTION and ALIAS records, with the name in the string table.
pub fn globals_partition(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "globals_partition");
    errdefer b.deinit();
    const v = try b.addVariable(try b.strtabString("partitioned"), .i32, .default);
    try v.setInitializer(try b.intConst(.i32, 1), &b);
    v.ptrConst(&b).global.ptr(&b).partition = try b.string("part1");

    const w = try b.addVariable(try b.strtabString("partitioned_tls"), .i64, .default);
    try w.setInitializer(try b.intConst(.i64, 2), &b);
    w.setThreadLocal(.initialexec, &b);
    w.setSection(try b.string(".tdata.p"), &b);
    w.setAlignment(.fromByteUnits(16), &b);
    w.ptrConst(&b).global.setVisibility(.hidden, &b);
    w.ptrConst(&b).global.ptr(&b).partition = try b.string("part \"two\"");

    const decl = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("partitioned_decl"), .default);
    decl.ptrConst(&b).global.ptr(&b).partition = try b.string("part1");

    const def = try b.addFunction(try b.fnType(.i32, &.{}, .normal), try b.strtabString("partitioned_def"), .default);
    def.setSection(try b.string(".text.p"), &b);
    def.setAlignment(.fromByteUnits(16), &b);
    def.ptrConst(&b).global.ptr(&b).partition = try b.string("part1");
    var wip = try Builder.WipFunction.init(&b, .{ .function = def, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    _ = try wip.ret(try wip.load(.normal, .i32, v.toValue(&b), .default, "loaded"));
    try wip.finish();

    const a = try b.addAlias(try b.strtabString("partitioned_alias"), .ptr, .default, v.toConst(&b));
    a.ptrConst(&b).global.ptr(&b).partition = try b.string("partitioned");
    return b;
}

/// Alignments on variables and functions, from 1 byte to 4 GiB.
pub fn globals_alignment(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "globals_alignment");
    errdefer b.deinit();
    const a1 = try b.addVariable(try b.strtabString("align1"), .i8, .default);
    try a1.setInitializer(try b.intConst(.i8, 0), &b);
    a1.setAlignment(.fromByteUnits(1), &b);
    const a16 = try b.addVariable(try b.strtabString("align16"), .i128, .default);
    try a16.setInitializer(try b.intConst(.i128, 0), &b);
    a16.setAlignment(.fromByteUnits(16), &b);
    const a4096 = try b.addVariable(try b.strtabString("align4096"), .i32, .default);
    a4096.setAlignment(.fromByteUnits(4096), &b);
    const a4g = try b.addVariable(try b.strtabString("align4g"), .i32, .default);
    try a4g.setInitializer(try b.intConst(.i32, 0), &b);
    a4g.setAlignment(.fromByteUnits(1 << 32), &b);
    const a_default = try b.addVariable(try b.strtabString("align_default"), .i32, .default);
    try a_default.setInitializer(try b.intConst(.i32, 0), &b);
    a_default.setAlignment(.default, &b);
    const f = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("f_align64"), .default);
    f.setAlignment(.fromByteUnits(64), &b);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

/// Every `Preemption`, and the implicit dso_local of local linkage.
pub fn globals_preemption(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "globals_preemption");
    errdefer b.deinit();
    const v_pre = try b.addVariable(try b.strtabString("preemptable"), .i32, .default);
    try v_pre.setInitializer(try b.intConst(.i32, 0), &b);
    v_pre.ptrConst(&b).global.ptr(&b).preemption = .dso_preemptable;

    const v_local = try b.addVariable(try b.strtabString("dso_local_var"), .i32, .default);
    try v_local.setInitializer(try b.intConst(.i32, 0), &b);
    v_local.ptrConst(&b).global.ptr(&b).preemption = .dso_local;

    const v_implicit = try b.addVariable(try b.strtabString("implicit_local"), .i32, .default);
    try v_implicit.setInitializer(try b.intConst(.i32, 0), &b);
    v_implicit.ptrConst(&b).global.ptr(&b).preemption = .implicit_dso_local;

    // Hidden visibility makes the global implicitly dso_local.
    const v_hidden = try b.addVariable(try b.strtabString("hidden_local"), .i32, .default);
    try v_hidden.setInitializer(try b.intConst(.i32, 0), &b);
    v_hidden.ptrConst(&b).global.ptr(&b).preemption = .dso_local;
    v_hidden.ptrConst(&b).global.setVisibility(.hidden, &b);

    // extern_weak keeps an explicit dso_local.
    const v_weak = try b.addVariable(try b.strtabString("weak_local"), .i32, .default);
    v_weak.ptrConst(&b).global.ptr(&b).preemption = .implicit_dso_local;
    v_weak.ptrConst(&b).global.setLinkage(.extern_weak, &b);

    const f = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("f_dso_local"), .default);
    f.ptrConst(&b).global.ptr(&b).preemption = .dso_local;
    return b;
}

/// `Mutability`: `global` and `constant`.
pub fn globals_mutability(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "globals_mutability");
    errdefer b.deinit();
    const v = try b.addVariable(try b.strtabString("mutable"), .i32, .default);
    try v.setInitializer(try b.intConst(.i32, 1), &b);
    v.setMutability(.global, &b);
    const c = try b.addVariable(try b.strtabString("immutable"), .i32, .default);
    try c.setInitializer(try b.intConst(.i32, 2), &b);
    c.setMutability(.constant, &b);
    const d = try b.addVariable(try b.strtabString("immutable_decl"), .i32, .default);
    d.setMutability(.constant, &b);
    return b;
}

/// Every property at once on one variable.
pub fn globals_all_properties(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "globals_all_properties");
    errdefer b.deinit();
    const v = try b.addVariable(try b.strtabString("everything"), .i64, @fromBackingInt(1));
    try v.setInitializer(try b.intConst(.i64, 9), &b);
    const g = v.ptrConst(&b).global;
    g.setLinkage(.weak_odr, &b);
    g.setVisibility(.protected, &b);
    g.setUnnamedAddr(.local_unnamed_addr, &b);
    g.ptr(&b).preemption = .dso_local;
    g.ptr(&b).externally_initialized = .externally_initialized;
    v.setThreadLocal(.initialexec, &b);
    v.setMutability(.constant, &b);
    v.setSection(try b.string(".tdata.everything"), &b);
    v.setAlignment(.fromByteUnits(32), &b);
    return b;
}

/// Aliases: to a variable, to a function, to a GEP into a variable, with
/// linkage, visibility, thread-local mode and address space.
pub fn globals_alias(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "globals_alias");
    errdefer b.deinit();
    const arr_ty = try b.arrayType(4, .i32);
    const v = try b.addVariable(try b.strtabString("target_var"), arr_ty, .default);
    try v.setInitializer(try b.zeroInitConst(arr_ty), &b);

    _ = try b.addAlias(try b.strtabString("alias_var"), .ptr, .default, v.toConst(&b));

    const elem = try b.gepConst(.inbounds, arr_ty, v.toConst(&b), null, &.{
        try b.intConst(.i64, 0),
        try b.intConst(.i64, 2),
    });
    const a_elem = try b.addAlias(try b.strtabString("alias_elem"), .ptr, .default, elem);
    a_elem.ptrConst(&b).global.setLinkage(.internal, &b);

    const f = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("target_fn"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    _ = try wip.retVoid();
    try wip.finish();
    const a_fn = try b.addAlias(try b.strtabString("alias_fn"), .ptr, .default, f.toConst(&b));
    a_fn.ptrConst(&b).global.setVisibility(.hidden, &b);
    a_fn.ptrConst(&b).global.setUnnamedAddr(.unnamed_addr, &b);

    const tls = try b.addVariable(try b.strtabString("tls_var"), .i32, .default);
    try tls.setInitializer(try b.intConst(.i32, 0), &b);
    tls.setThreadLocal(.generaldynamic, &b);
    const a_tls = try b.addAlias(try b.strtabString("alias_tls"), .ptr, .default, tls.toConst(&b));
    a_tls.ptr(&b).thread_local = .localexec;
    a_tls.ptrConst(&b).global.setLinkage(.weak, &b);

    const v_as1 = try b.addVariable(try b.strtabString("target_as1"), .i32, @fromBackingInt(1));
    try v_as1.setInitializer(try b.intConst(.i32, 0), &b);
    const a_as1 = try b.addAlias(try b.strtabString("alias_as1"), try b.ptrType(@fromBackingInt(1)), @fromBackingInt(1), v_as1.toConst(&b));
    a_as1.setAliasee(v_as1.toConst(&b), &b);
    return b;
}

/// Function declarations and definitions, including vararg and
/// non-default calling conventions.
pub fn globals_functions(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "globals_functions");
    errdefer b.deinit();
    _ = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("decl_void"), .default);
    _ = try b.addFunction(try b.fnType(.i32, &.{ .ptr, .i64 }, .vararg), try b.strtabString("decl_vararg"), .default);
    const fast = try b.addFunction(try b.fnType(.double, &.{.double}, .normal), try b.strtabString("decl_fastcc"), .default);
    fast.setCallConv(.fastcc, &b);

    const def = try b.addFunction(try b.fnType(.i64, &.{.i64}, .normal), try b.strtabString("def_identity"), .default);
    def.setLinkage(.internal, &b);
    var wip = try Builder.WipFunction.init(&b, .{ .function = def, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    _ = try wip.ret(wip.arg(0));
    try wip.finish();
    return b;
}

/// Anonymous globals (`.empty` names become `@0`, `@1`, ...) and name
/// collisions (`name.2`), plus names that need quoting.
pub fn globals_names(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "globals_names");
    errdefer b.deinit();
    const anon0 = try b.addVariable(.empty, .i8, .default);
    try anon0.setInitializer(try b.intConst(.i8, 0), &b);
    anon0.ptrConst(&b).global.setLinkage(.private, &b);
    const anon1 = try b.addVariable(.empty, .i8, .default);
    try anon1.setInitializer(try b.intConst(.i8, 1), &b);
    anon1.ptrConst(&b).global.setLinkage(.private, &b);

    const dup1 = try b.addVariable(try b.strtabString("dup"), .i8, .default);
    try dup1.setInitializer(try b.intConst(.i8, 2), &b);
    const dup2 = try b.addVariable(try b.strtabString("dup"), .i8, .default);
    try dup2.setInitializer(try b.intConst(.i8, 3), &b);
    const dup3 = try b.addVariable(try b.strtabString("dup"), .i8, .default);
    try dup3.setInitializer(try b.intConst(.i8, 4), &b);

    const quoted = try b.addVariable(try b.strtabString("needs quoting \"here\""), .i8, .default);
    try quoted.setInitializer(try b.intConst(.i8, 5), &b);
    const digits = try b.addVariable(try b.strtabString("1starts_with_digit"), .i8, .default);
    try digits.setInitializer(try b.intConst(.i8, 6), &b);
    const dotted = try b.addVariable(try b.strtabString("$valid.name-with_chars"), .i8, .default);
    try dotted.setInitializer(try b.intConst(.i8, 7), &b);
    const fmt_named = try b.addVariable(try b.strtabStringFmt("fmt_{s}_{d}", .{ "name", 42 }), .i8, .default);
    try fmt_named.setInitializer(try b.intConst(.i8, 8), &b);

    // Lookups.
    std.debug.assert(b.getGlobal(try b.strtabString("dup")).? == dup1.ptrConst(&b).global);
    std.debug.assert(b.strtabStringIfExists("never added") == null);
    return b;
}

/// `delete` on globals owned by a variable, a function declaration, a
/// function definition and an alias, between globals that are kept. Deleted
/// globals are neither printed nor encoded. gleamx fix: `print` and
/// `toBitcode` indexed `globals` with `.none` for every deleted global.
pub fn globals_delete(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "globals_delete");
    errdefer b.deinit();
    const kept = try b.addVariable(try b.strtabString("kept"), .i32, .default);
    try kept.setInitializer(try b.intConst(.i32, 1), &b);

    const dead_var = try b.addVariable(try b.strtabString("dead_var"), .i32, .default);
    try dead_var.setInitializer(try b.intConst(.i32, 2), &b);
    dead_var.ptrConst(&b).global.delete(&b);

    const dead_decl = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("dead_decl"), .default);
    dead_decl.ptrConst(&b).global.delete(&b);

    const dead_def = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("dead_def"), .default);
    {
        var wip = try Builder.WipFunction.init(&b, .{ .function = dead_def, .strip = false });
        defer wip.deinit();
        wip.cursor = .{ .block = try wip.block(0, "entry") };
        _ = try wip.retVoid();
        try wip.finish();
    }
    dead_def.ptrConst(&b).global.delete(&b);

    const dead_alias = try b.addAlias(try b.strtabString("dead_alias"), .ptr, .default, kept.toConst(&b));
    dead_alias.ptrConst(&b).global.delete(&b);

    const kept_fn = try b.addFunction(try b.fnType(.i32, &.{}, .normal), try b.strtabString("kept_fn"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = kept_fn, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    _ = try wip.ret(try wip.load(.normal, .i32, kept.toValue(&b), .default, "loaded"));
    try wip.finish();
    return b;
}

/// `rename`, `takeName`, `replace`, `delete` and `toNew*` on globals.
pub fn globals_manipulation(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "globals_manipulation");
    errdefer b.deinit();
    // rename
    const renamed = try b.addVariable(try b.strtabString("old_name"), .i32, .default);
    try renamed.setInitializer(try b.intConst(.i32, 1), &b);
    try renamed.rename(try b.strtabString("new_name"), &b);

    // replace: uses of `replaced` now refer to `replacement`.
    const replaced = try b.addVariable(try b.strtabString("replaced"), .i32, .default);
    const replacement = try b.addVariable(try b.strtabString("replacement"), .i32, .default);
    try replacement.setInitializer(try b.intConst(.i32, 4), &b);
    const user = try b.addVariable(try b.strtabString("user"), .ptr, .default);
    try user.setInitializer(replaced.toConst(&b), &b);
    try replaced.ptrConst(&b).global.replace(replacement.ptrConst(&b).global, &b);

    // delete a placeholder global that no variable, function or alias owns.
    // (Deleting the others is `globals_delete`.)
    const placeholder = try b.addGlobal(try b.strtabString("placeholder"), .{
        .type = .void,
        .kind = .{ .alias = .none },
    });
    placeholder.delete(&b);

    // toNewVariable / toNewFunction / toNewAlias reuse a global.
    const reused_var = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("was_function"), .default);
    const new_var = try reused_var.ptrConst(&b).global.toNewVariable(&b);
    reused_var.ptrConst(&b).global.ptr(&b).type = .i16;
    try new_var.setInitializer(try b.intConst(.i16, 5), &b);

    const reused_fn = try b.addVariable(try b.strtabString("was_variable"), .i32, .default);
    const reused_fn_global = reused_fn.ptrConst(&b).global;
    const new_fn = try reused_fn_global.toNewFunction(&b);
    reused_fn_global.ptr(&b).type = try b.fnType(.void, &.{}, .normal);
    new_fn.ptr(&b).strip = true;

    const alias_target = try b.addVariable(try b.strtabString("alias_target"), .i32, .default);
    try alias_target.setInitializer(try b.intConst(.i32, 6), &b);
    const reused_alias = try b.addVariable(try b.strtabString("was_variable_now_alias"), .i32, .default);
    const reused_alias_global = reused_alias.ptrConst(&b).global;
    const new_alias = try reused_alias_global.toNewAlias(&b);
    reused_alias_global.ptr(&b).type = .ptr;
    new_alias.setAliasee(alias_target.toConst(&b), &b);

    // addGlobal with an explicit `Global`, then give it a variable.
    const explicit = try b.addGlobal(try b.strtabString("explicit_global"), .{
        .linkage = .internal,
        .unnamed_addr = .unnamed_addr,
        .type = .i8,
        .kind = .{ .alias = .none }, // placeholder, replaced below
    });
    const explicit_var = try explicit.toNewVariable(&b);
    try explicit_var.setInitializer(try b.intConst(.i8, 7), &b);
    return b;
}

/// `takeName`: `taker` ends up named `donor` and the donor unnamed (`@0`).
/// (gleamx fix: upstream renamed the donor to the empty string, printed as
/// `@`, which LLVM rejects.)
pub fn globals_take_name(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "globals_take_name");
    errdefer b.deinit();
    const donor = try b.addVariable(try b.strtabString("donor"), .i32, .default);
    try donor.setInitializer(try b.intConst(.i32, 2), &b);
    donor.ptrConst(&b).global.setLinkage(.private, &b);
    const taker = try b.addVariable(try b.strtabString("taker"), .i32, .default);
    try taker.setInitializer(try b.intConst(.i32, 3), &b);
    try taker.ptrConst(&b).global.takeName(donor.ptrConst(&b).global, &b);
    return b;
}

/// Unnamed globals created out of print order: a function, an alias, a
/// deleted variable, then variables. gleamx fix: `print` wrote the id
/// `addGlobal` assigned to each (`@3`, `@4`, `@1`, `@0`), which LLVM rejects
/// ("global expected to be numbered '@5' or greater"); they are now numbered
/// in print order (variables, aliases, functions), as LLVM numbers them.
pub fn globals_unnamed_out_of_order(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "globals_unnamed_out_of_order");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.ptr, &.{}, .normal), .empty, .default);
    f.setLinkage(.internal, &b);
    const a = try b.addAlias(.empty, .ptr, .default, f.toConst(&b));
    a.ptrConst(&b).global.setLinkage(.private, &b);

    const dead = try b.addVariable(.empty, .i32, .default);
    try dead.setInitializer(try b.intConst(.i32, 0), &b);
    dead.ptrConst(&b).global.setLinkage(.private, &b);
    dead.ptrConst(&b).global.delete(&b);

    const v = try b.addVariable(.empty, .ptr, .default);
    try v.setInitializer(a.toConst(&b), &b);
    v.ptrConst(&b).global.setLinkage(.private, &b);
    const named = try b.addVariable(try b.strtabString("named"), .ptr, .default);
    try named.setInitializer(v.toConst(&b), &b);
    const w = try b.addVariable(.empty, .ptr, .default);
    try w.setInitializer(named.toConst(&b), &b);
    w.ptrConst(&b).global.setLinkage(.internal, &b);

    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    _ = try wip.ret(try wip.load(.normal, .ptr, w.toValue(&b), .default, "loaded"));
    try wip.finish();
    return b;
}

/// `takeName` with an unnamed receiver (the case `gleamx_test.zig` pins):
/// `receiver` takes `x`'s name, and `x` takes the unnamed id `receiver`
/// released, which is lower than `other`'s although `x` prints after it.
/// gleamx fix: that printed `@1` before `@0` ("global expected to be
/// numbered '@2' or greater"); unnamed globals are now numbered in print
/// order.
pub fn globals_take_name_unnamed(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "globals_take_name_unnamed");
    errdefer b.deinit();
    const receiver = try b.addVariable(.empty, .i32, .default);
    try receiver.setInitializer(try b.intConst(.i32, 1), &b);
    const other = try b.addVariable(.empty, .i32, .default);
    try other.setInitializer(try b.intConst(.i32, 2), &b);
    other.ptrConst(&b).global.setLinkage(.private, &b);
    const x = try b.addVariable(try b.strtabString("x"), .i32, .default);
    try x.setInitializer(try b.intConst(.i32, 3), &b);
    x.ptrConst(&b).global.setLinkage(.private, &b);
    try receiver.ptrConst(&b).global.takeName(x.ptrConst(&b).global, &b);
    return b;
}
