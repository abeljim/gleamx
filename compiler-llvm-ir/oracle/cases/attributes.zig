//! Every `Attribute` kind on parameters, return values and functions, call
//! site attributes, `FunctionAttributes.Wip`, alignment forward references,
//! and every `CallConv`.

const std = @import("std");
const Allocator = std.mem.Allocator;
const Builder = @import("../reference/Builder.zig");
const common = @import("common.zig");

/// Declares `void @name(param_ty)` with `attribute` on the parameter.
fn declareParam(b: *Builder, name: []const u8, param_ty: Builder.Type, attribute: Builder.Attribute) !void {
    const f = try b.addFunction(try b.fnType(.void, &.{param_ty}, .normal), try b.strtabString(name), .default);
    var param_attrs = [_]Builder.Attribute.Index{try b.attr(attribute)};
    f.setAttributes(try b.fnAttrs(&.{ .none, .none, try b.attrs(&param_attrs) }), b);
}

/// Declares `ret_ty @name()` with `attribute` on the return value.
fn declareRet(b: *Builder, name: []const u8, ret_ty: Builder.Type, attribute: Builder.Attribute) !void {
    const f = try b.addFunction(try b.fnType(ret_ty, &.{}, .normal), try b.strtabString(name), .default);
    var ret_attrs = [_]Builder.Attribute.Index{try b.attr(attribute)};
    f.setAttributes(try b.fnAttrs(&.{ .none, try b.attrs(&ret_attrs) }), b);
}

/// Declares `void @name()` with the function attribute `attribute`.
fn declareFn(b: *Builder, name: []const u8, attribute: Builder.Attribute) !void {
    const f = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString(name), .default);
    var fn_attrs = [_]Builder.Attribute.Index{try b.attr(attribute)};
    f.setAttributes(try b.fnAttrs(&.{try b.attrs(&fn_attrs)}), b);
}

/// Every parameter attribute, one declaration each.
pub fn attributes_param(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "attributes_param");
    errdefer b.deinit();
    const big = try b.structType(.normal, &.{ .i64, .i64, .i64 });
    try declareParam(&b, "p_zeroext", .i8, .zeroext);
    try declareParam(&b, "p_signext", .i8, .signext);
    try declareParam(&b, "p_noext", .i8, .noext);
    try declareParam(&b, "p_inreg", .i32, .inreg);
    try declareParam(&b, "p_byval", .ptr, .{ .byval = big });
    try declareParam(&b, "p_byref", .ptr, .{ .byref = big });
    try declareParam(&b, "p_preallocated", .ptr, .{ .preallocated = big });
    try declareParam(&b, "p_inalloca", .ptr, .{ .inalloca = big });
    try declareParam(&b, "p_sret", .ptr, .{ .sret = big });
    try declareParam(&b, "p_align", .ptr, .{ .@"align" = .wrap(.fromByteUnits(16)) });
    try declareParam(&b, "p_noalias", .ptr, .@"noalias");
    try declareParam(&b, "p_nocapture", .ptr, .nocapture);
    try declareParam(&b, "p_captures_none", .ptr, .{ .captures = .none });
    try declareParam(&b, "p_nofree", .ptr, .nofree);
    try declareParam(&b, "p_nest", .ptr, .nest);
    try declareParam(&b, "p_nonnull", .ptr, .nonnull);
    try declareParam(&b, "p_dereferenceable", .ptr, .{ .dereferenceable = 24 });
    try declareParam(&b, "p_dereferenceable_or_null", .ptr, .{ .dereferenceable_or_null = 8 });
    try declareParam(&b, "p_swiftself", .ptr, .swiftself);
    try declareParam(&b, "p_swiftasync", .ptr, .swiftasync);
    try declareParam(&b, "p_swifterror", .ptr, .swifterror);
    try declareParam(&b, "p_noundef", .i32, .noundef);
    try declareParam(&b, "p_nofpclass_nan", .double, .{ .nofpclass = .nan });
    try declareParam(&b, "p_nofpclass_pinf", .float, .{ .nofpclass = .pinf });
    try declareParam(&b, "p_alignstack", .ptr, .{ .alignstack = .wrap(.fromByteUnits(8)) });
    try declareParam(&b, "p_allocalign", .i64, .allocalign);
    try declareParam(&b, "p_allocptr", .ptr, .allocptr);
    try declareParam(&b, "p_readnone", .ptr, .readnone);
    try declareParam(&b, "p_readonly", .ptr, .readonly);
    try declareParam(&b, "p_writeonly", .ptr, .writeonly);
    try declareParam(&b, "p_writable", .ptr, .writable);
    try declareParam(&b, "p_dead_on_unwind", .ptr, .dead_on_unwind);

    // `returned` must match the return type.
    const returned = try b.addFunction(try b.fnType(.ptr, &.{.ptr}, .normal), try b.strtabString("p_returned"), .default);
    var returned_attrs = [_]Builder.Attribute.Index{try b.attr(.returned)};
    returned.setAttributes(try b.fnAttrs(&.{ .none, .none, try b.attrs(&returned_attrs) }), &b);

    // Several attributes on several parameters at once (sorted by kind).
    const multi = try b.addFunction(try b.fnType(.void, &.{ .ptr, .i32, .ptr }, .normal), try b.strtabString("p_multi"), .default);
    var first = [_]Builder.Attribute.Index{
        try b.attr(.{ .dereferenceable = 4 }),
        try b.attr(.nonnull),
        try b.attr(.@"noalias"),
        try b.attr(.{ .@"align" = .wrap(.fromByteUnits(4)) }),
    };
    var second = [_]Builder.Attribute.Index{ try b.attr(.noundef), try b.attr(.signext) };
    multi.setAttributes(try b.fnAttrs(&.{ .none, .none, try b.attrs(&first), try b.attrs(&second), .none }), &b);
    return b;
}

/// `nofpclass` with several class groups, separated by spaces
/// (`nofpclass(inf zero)`). (gleamx fix: upstream printed `nofpclass( infzero)`.)
pub fn attributes_nofpclass_multiple(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "attributes_nofpclass_multiple");
    errdefer b.deinit();
    try declareParam(&b, "p_nofpclass_inf_zero", .float, .{ .nofpclass = .{
        .negative_infinity = true,
        .positive_infinity = true,
        .negative_zero = true,
        .positive_zero = true,
    } });
    try declareParam(&b, "p_nofpclass_misc", .half, .{ .nofpclass = .{
        .signaling_nan = true,
        .negative_normal = true,
        .positive_subnormal = true,
    } });
    return b;
}

/// `captures(...)` with every component, in LLVM's valid combinations
/// (`address` implies `address_is_null`, `provenance` implies
/// `read_provenance`), and `address`/`provenance` without the component
/// they imply. gleamx fix: the bitcode had the `other` and `ret` nibbles
/// swapped, and the text omitted `ret: none`, which LLVM reads as "`ret` is
/// the same as the other components".
pub fn attributes_captures(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "attributes_captures");
    errdefer b.deinit();
    try declareParam(&b, "p_captures_address_is_null", .ptr, .{ .captures = .{ .other = .{ .address_is_null = true } } });
    try declareParam(&b, "p_captures_address", .ptr, .{ .captures = .{ .other = .{ .address_is_null = true, .address = true } } });
    try declareParam(&b, "p_captures_read_provenance", .ptr, .{ .captures = .{ .other = .{ .read_provenance = true } } });
    try declareParam(&b, "p_captures_provenance", .ptr, .{ .captures = .{ .other = .{ .read_provenance = true, .provenance = true } } });
    try declareParam(&b, "p_captures_all", .ptr, .{ .captures = .{ .other = .all, .ret = .all } });
    try declareParam(&b, "p_captures_ret_only", .ptr, .{ .captures = .{ .ret = .{ .address_is_null = true, .address = true } } });
    try declareParam(&b, "p_captures_mixed", .ptr, .{ .captures = .{
        .other = .{ .address_is_null = true },
        .ret = .{ .address_is_null = true, .address = true, .read_provenance = true, .provenance = true },
    } });
    try declareParam(&b, "p_captures_same", .ptr, .{ .captures = .{
        .other = .{ .address_is_null = true, .address = true },
        .ret = .{ .address_is_null = true, .address = true },
    } });
    try declareParam(&b, "p_captures_implied", .ptr, .{ .captures = .{
        .other = .{ .address = true, .provenance = true },
        .ret = .{ .address_is_null = true, .address = true, .read_provenance = true, .provenance = true },
    } });
    return b;
}

/// `memory(...)` where the `other` location is not `none`. gleamx fix: the
/// bitcode used the pre-LLVM-22 location layout, so LLVM 22 read
/// `target_mem0: none, target_mem1: none` into it.
pub fn attributes_memory_other(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "attributes_memory_other");
    errdefer b.deinit();
    try declareFn(&b, "f_memory_read", .{ .memory = .{ .argmem = .read, .inaccessiblemem = .read, .other = .read } });
    try declareFn(&b, "f_memory_readwrite", .{ .memory = .{ .argmem = .readwrite, .inaccessiblemem = .readwrite, .other = .readwrite } });
    try declareFn(&b, "f_memory_mixed", .{ .memory = .{ .argmem = .read, .inaccessiblemem = .none, .other = .write } });
    return b;
}

/// `initializes`: one range, several (including negative offsets), the
/// widest, and a repeat that interns to the same attribute. gleamx fix: the
/// reference panicked ("TODO") when interning, printing or encoding it.
pub fn attributes_initializes(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "attributes_initializes");
    errdefer b.deinit();
    try declareParam(&b, "p_initializes_one", .ptr, .{ .initializes = try b.initializesRanges(&.{.{ 0, 4 }}) });
    try declareParam(&b, "p_initializes_many", .ptr, .{
        .initializes = try b.initializesRanges(&.{ .{ -16, -8 }, .{ 0, 4 }, .{ 8, 24 } }),
    });
    try declareParam(&b, "p_initializes_widest", .ptr, .{
        .initializes = try b.initializesRanges(&.{.{ std.math.minInt(i64), std.math.maxInt(i64) }}),
    });
    try declareParam(&b, "p_initializes_one_again", .ptr, .{ .initializes = try b.initializesRanges(&.{.{ 0, 4 }}) });
    return b;
}

/// `dead_on_return`. gleamx fix: the reference panicked ("TODO") when
/// interning, printing or encoding it.
pub fn attributes_dead_on_return(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "attributes_dead_on_return");
    errdefer b.deinit();
    try declareParam(&b, "p_dead_on_return", .ptr, .{ .dead_on_return = null });
    return b;
}

/// `range` on parameters and a return value: small, negative, wrapping,
/// `i1`, the `i64` extremes, a vector of integers, and wide bounds (one with
/// a width that is not a multiple of 64 bits). gleamx fix: the reference
/// panicked ("TODO") when interning, printing or encoding it.
pub fn attributes_range(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "attributes_range");
    errdefer b.deinit();
    try declareParam(&b, "p_range_i8", .i8, .{ .range = .{ try b.intConst(.i8, 0), try b.intConst(.i8, 10) } });
    try declareParam(&b, "p_range_negative", .i32, .{ .range = .{ try b.intConst(.i32, -5), try b.intConst(.i32, 5) } });
    try declareParam(&b, "p_range_wrapping", .i8, .{ .range = .{ try b.intConst(.i8, 100), try b.intConst(.i8, -100) } });
    try declareParam(&b, "p_range_i1", .i1, .{ .range = .{ .false, .true } });
    try declareParam(&b, "p_range_i64", .i64, .{ .range = .{
        try b.intConst(.i64, std.math.minInt(i64)),
        try b.intConst(.i64, std.math.maxInt(i64)),
    } });
    try declareParam(&b, "p_range_vector", try b.vectorType(.normal, 4, .i32), .{ .range = .{
        try b.intConst(.i32, 1),
        try b.intConst(.i32, 100),
    } });
    try declareParam(&b, "p_range_i128", .i128, .{ .range = .{
        try b.intConst(.i128, -(1 << 100)),
        try b.intConst(.i128, (1 << 120) + 5),
    } });
    const int100 = try b.intType(100);
    try declareParam(&b, "p_range_i100", int100, .{ .range = .{ try b.intConst(int100, -1), try b.intConst(int100, 7) } });
    try declareRet(&b, "r_range_i16", .i16, .{ .range = .{ try b.intConst(.i16, 1), try b.intConst(.i16, 256) } });
    return b;
}

/// `elementtype` on an inline-asm call argument (the only place LLVM allows
/// it outside intrinsics).
pub fn attributes_elementtype(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "attributes_elementtype");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.void, &.{.ptr}, .normal), try b.strtabString("asm_elementtype"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    var arg_attrs = [_]Builder.Attribute.Index{try b.attr(.{ .elementtype = .i32 })};
    _ = try wip.callAsm(
        try b.fnAttrs(&.{ .none, .none, try b.attrs(&arg_attrs) }),
        try b.fnType(.void, &.{.ptr}, .normal),
        .{ .sideeffect = true },
        try b.string("incl $0"),
        try b.string("=*m"),
        &.{wip.arg(0)},
        "",
    );
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

/// Every return-value attribute, one declaration each.
pub fn attributes_return(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "attributes_return");
    errdefer b.deinit();
    try declareRet(&b, "r_zeroext", .i1, .zeroext);
    try declareRet(&b, "r_signext", .i16, .signext);
    try declareRet(&b, "r_noext", .i16, .noext);
    try declareRet(&b, "r_inreg", .i32, .inreg);
    try declareRet(&b, "r_noalias", .ptr, .@"noalias");
    try declareRet(&b, "r_nonnull", .ptr, .nonnull);
    try declareRet(&b, "r_dereferenceable", .ptr, .{ .dereferenceable = 16 });
    try declareRet(&b, "r_dereferenceable_or_null", .ptr, .{ .dereferenceable_or_null = 32 });
    try declareRet(&b, "r_align", .ptr, .{ .@"align" = .wrap(.fromByteUnits(64)) });
    try declareRet(&b, "r_noundef", .i64, .noundef);
    try declareRet(&b, "r_nofpclass", .double, .{ .nofpclass = .all });
    return b;
}

/// Every function attribute, one declaration each.
pub fn attributes_function(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "attributes_function");
    errdefer b.deinit();
    try declareFn(&b, "f_alignstack", .{ .alignstack = .wrap(.fromByteUnits(16)) });
    try declareFn(&b, "f_alwaysinline", .alwaysinline);
    try declareFn(&b, "f_cold", .cold);
    try declareFn(&b, "f_convergent", .convergent);
    try declareFn(&b, "f_disable_sanitizer_instrumentation", .disable_sanitizer_instrumentation);
    try declareFn(&b, "f_fn_ret_thunk_extern", .fn_ret_thunk_extern);
    try declareFn(&b, "f_hot", .hot);
    try declareFn(&b, "f_inlinehint", .inlinehint);
    try declareFn(&b, "f_memory_none", .{ .memory = .{} });
    try declareFn(&b, "f_memory_argmem_readwrite", .{ .memory = .{ .argmem = .readwrite } });
    try declareFn(&b, "f_memory_inaccessible_write", .{ .memory = .{ .inaccessiblemem = .write } });
    try declareFn(&b, "f_memory_argmem_inaccessible", .{ .memory = .{ .argmem = .read, .inaccessiblemem = .readwrite } });
    try declareFn(&b, "f_minsize", .minsize);
    try declareFn(&b, "f_naked", .naked);
    try declareFn(&b, "f_nobuiltin", .nobuiltin);
    try declareFn(&b, "f_nocallback", .nocallback);
    try declareFn(&b, "f_nodivergencesource", .nodivergencesource);
    try declareFn(&b, "f_noduplicate", .noduplicate);
    try declareFn(&b, "f_nofree", .nofree);
    try declareFn(&b, "f_noimplicitfloat", .noimplicitfloat);
    try declareFn(&b, "f_noinline", .@"noinline");
    try declareFn(&b, "f_nomerge", .nomerge);
    try declareFn(&b, "f_nonlazybind", .nonlazybind);
    try declareFn(&b, "f_noprofile", .noprofile);
    try declareFn(&b, "f_skipprofile", .skipprofile);
    try declareFn(&b, "f_noredzone", .noredzone);
    try declareFn(&b, "f_noreturn", .noreturn);
    try declareFn(&b, "f_norecurse", .norecurse);
    try declareFn(&b, "f_willreturn", .willreturn);
    try declareFn(&b, "f_nosync", .nosync);
    try declareFn(&b, "f_nounwind", .nounwind);
    try declareFn(&b, "f_nosanitize_bounds", .nosanitize_bounds);
    try declareFn(&b, "f_nosanitize_coverage", .nosanitize_coverage);
    try declareFn(&b, "f_null_pointer_is_valid", .null_pointer_is_valid);
    try declareFn(&b, "f_optdebug", .optdebug);
    try declareFn(&b, "f_optforfuzzing", .optforfuzzing);
    try declareFn(&b, "f_optsize", .optsize);
    try declareFn(&b, "f_returns_twice", .returns_twice);
    try declareFn(&b, "f_safestack", .safestack);
    try declareFn(&b, "f_sanitize_address", .sanitize_address);
    try declareFn(&b, "f_sanitize_memory", .sanitize_memory);
    try declareFn(&b, "f_sanitize_thread", .sanitize_thread);
    try declareFn(&b, "f_sanitize_hwaddress", .sanitize_hwaddress);
    try declareFn(&b, "f_sanitize_memtag", .sanitize_memtag);
    try declareFn(&b, "f_sanitize_realtime", .sanitize_realtime);
    try declareFn(&b, "f_sanitize_realtime_blocking", .sanitize_realtime_blocking);
    try declareFn(&b, "f_sanitize_alloc_token", .sanitize_alloc_token);
    try declareFn(&b, "f_speculative_load_hardening", .speculative_load_hardening);
    try declareFn(&b, "f_speculatable", .speculatable);
    try declareFn(&b, "f_ssp", .ssp);
    try declareFn(&b, "f_sspstrong", .sspstrong);
    try declareFn(&b, "f_sspreq", .sspreq);
    try declareFn(&b, "f_strictfp", .strictfp);
    try declareFn(&b, "f_uwtable_sync", .{ .uwtable = .sync });
    try declareFn(&b, "f_uwtable_async", .{ .uwtable = .async });
    try declareFn(&b, "f_nocf_check", .nocf_check);
    try declareFn(&b, "f_shadowcallstack", .shadowcallstack);
    try declareFn(&b, "f_mustprogress", .mustprogress);
    try declareFn(&b, "f_vscale_range", .{ .vscale_range = .{ .min = .fromByteUnits(1), .max = .fromByteUnits(16) } });
    try declareFn(&b, "f_vscale_range_unbounded", .{ .vscale_range = .{ .min = .fromByteUnits(2), .max = .default } });
    try declareFn(&b, "f_nocreateundeforpoison", .nocreateundeforpoison);
    try declareFn(&b, "f_string_key_value", .{ .string = .{ .kind = try b.string("target-cpu"), .value = try b.string("x86-64") } });
    try declareFn(&b, "f_string_key_only", .{ .string = .{ .kind = try b.string("no-trapping-math"), .value = .empty } });
    try declareFn(&b, "f_string_escaped", .{ .string = .{ .kind = try b.string("odd \"key\""), .value = try b.string("odd\\value") } });

    // `optnone` requires `noinline`.
    const optnone = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("f_optnone"), .default);
    var optnone_attrs = [_]Builder.Attribute.Index{ try b.attr(.optnone), try b.attr(.@"noinline") };
    optnone.setAttributes(try b.fnAttrs(&.{try b.attrs(&optnone_attrs)}), &b);

    // `allocsize` refers to integer parameters.
    const allocsize_one = try b.addFunction(try b.fnType(.ptr, &.{.i64}, .normal), try b.strtabString("f_allocsize_one"), .default);
    var allocsize_one_attrs = [_]Builder.Attribute.Index{try b.attr(.{ .allocsize = .{ .elem_size = 0, .num_elems = Builder.Attribute.AllocSize.none } })};
    allocsize_one.setAttributes(try b.fnAttrs(&.{try b.attrs(&allocsize_one_attrs)}), &b);
    const allocsize = try b.addFunction(try b.fnType(.ptr, &.{ .i64, .i64 }, .normal), try b.strtabString("f_allocsize_two"), .default);
    var allocsize_attrs = [_]Builder.Attribute.Index{try b.attr(.{ .allocsize = .{ .elem_size = 0, .num_elems = 1 } })};
    allocsize.setAttributes(try b.fnAttrs(&.{try b.attrs(&allocsize_attrs)}), &b);

    // `jumptable` requires `unnamed_addr`.
    const jumptable = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("f_jumptable"), .default);
    jumptable.setUnnamedAddr(.unnamed_addr, &b);
    var jumptable_attrs = [_]Builder.Attribute.Index{try b.attr(.jumptable)};
    jumptable.setAttributes(try b.fnAttrs(&.{try b.attrs(&jumptable_attrs)}), &b);

    // Many attributes on one function share one attribute group.
    const many = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("f_many"), .default);
    var many_attrs = [_]Builder.Attribute.Index{
        try b.attr(.nounwind),
        try b.attr(.{ .uwtable = .async }),
        try b.attr(.{ .memory = .{ .argmem = .read } }),
        try b.attr(.{ .string = .{ .kind = try b.string("frame-pointer"), .value = try b.string("all") } }),
        try b.attr(.willreturn),
    };
    many.setAttributes(try b.fnAttrs(&.{try b.attrs(&many_attrs)}), &b);
    const same = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("f_many_again"), .default);
    same.setAttributes(many.ptrConst(&b).attributes, &b);
    return b;
}

/// Function attributes the reference defines but LLVM 22 does not know as
/// attribute kinds. (gleamx fix: `nooutline` is LLVM 23's enum attribute and
/// is emitted as LLVM 22's string attribute `"nooutline"`; `denormal_fpenv`,
/// an LLVM 23 int attribute, is refused by `attr` and cannot appear here.)
pub fn attributes_function_not_in_llvm22(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "attributes_function_not_in_llvm22");
    errdefer b.deinit();
    try declareFn(&b, "f_nooutline", .nooutline);
    return b;
}

/// `allockind`, with the kinds separated by commas
/// (`allockind("alloc,uninitialized")`). (gleamx fix: upstream printed
/// `allockind(",allocuninitialized")`.)
pub fn attributes_allockind(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "attributes_allockind");
    errdefer b.deinit();
    try declareFn(&b, "f_allockind_alloc", .{ .allockind = .{
        .alloc = true,
        .realloc = false,
        .free = false,
        .uninitialized = true,
        .zeroed = false,
        .aligned = false,
    } });
    try declareFn(&b, "f_allockind_free", .{ .allockind = .{
        .alloc = false,
        .realloc = false,
        .free = true,
        .uninitialized = false,
        .zeroed = false,
        .aligned = false,
    } });
    return b;
}

/// Function, return and parameter attributes on a definition and on call
/// sites.
pub fn attributes_call_site(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "attributes_call_site");
    errdefer b.deinit();
    const callee_ty = try b.fnType(.ptr, &.{ .ptr, .i32 }, .normal);
    const callee = try b.addFunction(callee_ty, try b.strtabString("callee"), .default);

    const caller = try b.addFunction(try b.fnType(.ptr, &.{.ptr}, .normal), try b.strtabString("caller"), .default);
    var caller_fn_attrs = [_]Builder.Attribute.Index{ try b.attr(.nounwind), try b.attr(.{ .uwtable = .sync }) };
    var caller_ret_attrs = [_]Builder.Attribute.Index{try b.attr(.nonnull)};
    var caller_param_attrs = [_]Builder.Attribute.Index{ try b.attr(.nocapture), try b.attr(.readonly) };
    caller.setAttributes(try b.fnAttrs(&.{
        try b.attrs(&caller_fn_attrs),
        try b.attrs(&caller_ret_attrs),
        try b.attrs(&caller_param_attrs),
    }), &b);

    var wip = try Builder.WipFunction.init(&b, .{ .function = caller, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    var call_fn_attrs = [_]Builder.Attribute.Index{ try b.attr(.cold), try b.attr(.builtin) };
    var call_ret_attrs = [_]Builder.Attribute.Index{try b.attr(.{ .dereferenceable = 8 })};
    var call_param0_attrs = [_]Builder.Attribute.Index{try b.attr(.{ .@"align" = .wrap(.fromByteUnits(8)) })};
    var call_param1_attrs = [_]Builder.Attribute.Index{try b.attr(.zeroext)};
    const r = try wip.call(.normal, .ccc, try b.fnAttrs(&.{
        try b.attrs(&call_fn_attrs),
        try b.attrs(&call_ret_attrs),
        try b.attrs(&call_param0_attrs),
        try b.attrs(&call_param1_attrs),
    }), callee_ty, callee.toValue(&b), &.{ wip.arg(0), try b.intValue(.i32, 7) }, "r");
    _ = try wip.ret(r);
    try wip.finish();
    return b;
}

/// `FunctionAttributes.Wip`: add, remove and finish, and `toWip` on an
/// existing set; plus the `func`/`ret`/`param` accessors.
pub fn attributes_wip(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "attributes_wip");
    errdefer b.deinit();
    var wip_attrs: Builder.FunctionAttributes.Wip = .{};
    defer wip_attrs.deinit(&b);
    try wip_attrs.addFnAttr(.nounwind, &b);
    try wip_attrs.addFnAttr(.cold, &b);
    try wip_attrs.addFnAttrIndex(try b.attr(.{ .string = .{ .kind = try b.string("k"), .value = try b.string("v") } }), &b);
    _ = try wip_attrs.removeFnAttr(.cold);
    try wip_attrs.addRetAttr(.noundef, &b);
    try wip_attrs.addRetAttrIndex(try b.attr(.signext), &b);
    _ = try wip_attrs.removeRetAttr(.noundef);
    try wip_attrs.addParamAttr(1, .nonnull, &b);
    try wip_attrs.addParamAttrIndex(1, try b.attr(.{ .dereferenceable = 4 }), &b);
    try wip_attrs.addParamAttr(0, .zeroext, &b);
    _ = try wip_attrs.removeParamAttr(0, .zeroext);
    _ = try wip_attrs.removeParamAttr(5, .zeroext);
    const first = try wip_attrs.finish(&b);
    const f = try b.addFunction(try b.fnType(.i32, &.{ .i8, .ptr }, .normal), try b.strtabString("from_wip"), .default);
    f.setAttributes(first, &b);

    var again = try first.toWip(&b);
    defer again.deinit(&b);
    try again.addFnAttr(.willreturn, &b);
    try again.addParamAttr(0, .noundef, &b);
    const second = try again.finish(&b);
    const g = try b.addFunction(try b.fnType(.i32, &.{ .i8, .ptr }, .normal), try b.strtabString("from_to_wip"), .default);
    g.setAttributes(second, &b);
    std.debug.assert(g.getAttributes(&b).func(&b) != .none);
    std.debug.assert(g.getAttributes(&b).ret(&b) != .none);
    std.debug.assert(g.getAttributes(&b).param(1, &b) != .none);
    return b;
}

/// `align` and `alignstack` attributes whose alignment is a forward
/// reference resolved after the attribute is interned.
pub fn attributes_align_forward_reference(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "attributes_align_forward_reference");
    errdefer b.deinit();
    const fwd_param = try b.alignmentForwardReference();
    const fwd_fn = try b.alignmentForwardReference();
    const f = try b.addFunction(try b.fnType(.void, &.{.ptr}, .normal), try b.strtabString("fwd_align"), .default);
    var fn_attrs = [_]Builder.Attribute.Index{try b.attr(.{ .alignstack = fwd_fn })};
    var param_attrs = [_]Builder.Attribute.Index{try b.attr(.{ .@"align" = fwd_param })};
    f.setAttributes(try b.fnAttrs(&.{ try b.attrs(&fn_attrs), .none, try b.attrs(&param_attrs) }), &b);
    b.resolveAlignmentForwardReference(fwd_param, .fromByteUnits(32));
    b.resolveAlignmentForwardReference(fwd_fn, .fromByteUnits(8));
    return b;
}

/// One declaration per `CallConv`.
pub fn attributes_call_conv(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "attributes_call_conv");
    errdefer b.deinit();
    const void_fn = try b.fnType(.void, &.{}, .normal);
    const ccs = [_]Builder.CallConv{
        .ccc,                    .fastcc,           .coldcc,
        .ghccc,                  .anyregcc,         .preserve_mostcc,
        .preserve_allcc,         .swiftcc,          .cxx_fast_tlscc,
        .tailcc,                 .cfguard_checkcc,  .swifttailcc,
        .preserve_nonecc,        .x86_stdcallcc,    .x86_fastcallcc,
        .arm_apcscc,             .arm_aapcscc,      .arm_aapcs_vfpcc,
        .msp430_intrcc,          .x86_thiscallcc,   .ptx_kernel,
        .ptx_device,             .spir_func,        .spir_kernel,
        .intel_ocl_bicc,         .x86_64_sysvcc,    .win64cc,
        .x86_vectorcallcc,       .hhvmcc,           .hhvm_ccc,
        .avr_intrcc,             .avr_signalcc,     .amdgpu_vs,
        .amdgpu_gs,              .amdgpu_ps,        .amdgpu_cs,
        .amdgpu_kernel,          .x86_regcallcc,    .amdgpu_hs,
        .amdgpu_ls,              .amdgpu_es,        .aarch64_vector_pcs,
        .aarch64_sve_vector_pcs, .amdgpu_gfx,       .aarch64_sme_preservemost_from_x0,
        .aarch64_sme_preservemost_from_x2,          .m68k_rtdcc,
    };
    for (ccs) |cc| {
        const f = try b.addFunction(void_fn, try b.strtabStringFmt("cc_{s}", .{@tagName(cc)}), .default);
        f.setCallConv(cc, &b);
    }
    // `x86_intrcc` needs a byval first parameter.
    const intr = try b.addFunction(try b.fnType(.void, &.{.ptr}, .normal), try b.strtabString("cc_x86_intrcc"), .default);
    intr.setCallConv(.x86_intrcc, &b);
    var intr_attrs = [_]Builder.Attribute.Index{try b.attr(.{ .byval = .i64 })};
    intr.setAttributes(try b.fnAttrs(&.{ .none, .none, try b.attrs(&intr_attrs) }), &b);
    // A calling convention with no name is printed as `cc <n>`.
    const numbered = try b.addFunction(void_fn, try b.strtabString("cc_numbered"), .default);
    numbered.setCallConv(@fromBackingInt(1000), &b);
    return b;
}

/// Calling conventions LLVM 22 has no keyword for, printed by number:
/// `webkit_jscc`, `avr_builtincc`, `msp430_builtincc`, `m68k_intrcc` and
/// `riscv_vectorcallcc` as `cc12`, `cc86`, `cc94`, `cc101` and `cc110`.
/// (gleamx fix: upstream printed the Zig tag names, which LLVM 22 rejects.)
pub fn attributes_call_conv_not_in_llvm22(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "attributes_call_conv_not_in_llvm22");
    errdefer b.deinit();
    const void_fn = try b.fnType(.void, &.{}, .normal);
    const webkit = try b.addFunction(void_fn, try b.strtabString("cc_webkit_jscc"), .default);
    webkit.setCallConv(.webkit_jscc, &b);
    const avr = try b.addFunction(void_fn, try b.strtabString("cc_avr_builtincc"), .default);
    avr.setCallConv(.avr_builtincc, &b);
    const msp430 = try b.addFunction(void_fn, try b.strtabString("cc_msp430_builtincc"), .default);
    msp430.setCallConv(.msp430_builtincc, &b);
    const m68k = try b.addFunction(void_fn, try b.strtabString("cc_m68k_intrcc"), .default);
    m68k.setCallConv(.m68k_intrcc, &b);
    const riscv = try b.addFunction(void_fn, try b.strtabString("cc_riscv_vectorcallcc"), .default);
    riscv.setCallConv(.riscv_vectorcallcc, &b);
    return b;
}
