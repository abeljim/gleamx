//! Every constant kind and constant expression, made visible as global
//! initializers (and, for the `*Value` constructors, as instruction
//! operands).
//!
//! Unusual float types are built from bit patterns (`@bitCast` of an
//! integer) so the Rust side can transcribe them exactly.

const std = @import("std");
const Allocator = std.mem.Allocator;
const Builder = @import("../reference/Builder.zig");
const common = @import("common.zig");

/// Defines `@name = global <init>` with `init`'s type.
fn global(b: *Builder, name: []const u8, init: Builder.Constant) !void {
    const v = try b.addVariable(try b.strtabString(name), init.typeOf(b), .default);
    try v.setInitializer(init, b);
}

/// Integer constants of the preinterned widths, including the extremes.
pub fn constants_int(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "constants_int");
    errdefer b.deinit();
    try global(&b, "i1_false", .false);
    try global(&b, "i1_true", .true);
    try global(&b, "i1_one", try b.intConst(.i1, 1));
    try global(&b, "i8_min", try b.intConst(.i8, -128));
    try global(&b, "i8_max", try b.intConst(.i8, 127));
    try global(&b, "i8_255", try b.intConst(.i8, 255));
    try global(&b, "i16_neg", try b.intConst(.i16, -12345));
    try global(&b, "i29_val", try b.intConst(.i29, 0x1234567));
    try global(&b, "i32_zero", .@"0");
    try global(&b, "i32_one", .@"1");
    try global(&b, "i32_min", try b.intConst(.i32, std.math.minInt(i32)));
    try global(&b, "i32_max_u", try b.intConst(.i32, std.math.maxInt(u32)));
    try global(&b, "i64_min", try b.intConst(.i64, std.math.minInt(i64)));
    try global(&b, "i64_max", try b.intConst(.i64, std.math.maxInt(i64)));
    try global(&b, "i64_typed", try b.intConst(.i64, @as(u64, 0xdeadbeefcafebabe)));
    try global(&b, "i80_val", try b.intConst(.i80, -1));
    try global(&b, "i7_val", try b.intConst(try b.intType(7), 63));
    return b;
}

/// Big integer constants at several widths, via `bigIntConst` and via wide
/// `intConst` literals.
pub fn constants_bigint(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "constants_bigint");
    errdefer b.deinit();
    var big: std.math.big.int.Managed = try .init(gpa);
    defer big.deinit();

    try big.set(@as(i128, std.math.maxInt(i128)));
    try global(&b, "i128_max", try b.bigIntConst(.i128, big.toConst()));
    try big.set(@as(i128, std.math.minInt(i128)));
    try global(&b, "i128_min", try b.bigIntConst(.i128, big.toConst()));
    try big.set(@as(u65, 1 << 64));
    try global(&b, "i65_two_pow_64", try b.bigIntConst(try b.intType(65), big.toConst()));
    try big.set(-1);
    try global(&b, "i65_minus_one", try b.bigIntConst(try b.intType(65), big.toConst()));
    try big.set(@as(u256, 0x0123456789abcdef_fedcba9876543210_0f1e2d3c4b5a6978_8796a5b4c3d2e1f0));
    try global(&b, "i256_pattern", try b.bigIntConst(try b.intType(256), big.toConst()));
    try big.set(@as(i256, -0x0123456789abcdef_fedcba9876543210_0f1e2d3c4b5a6978));
    try global(&b, "i256_negative", try b.bigIntConst(try b.intType(256), big.toConst()));
    try big.set(1);
    try big.shiftLeft(&big, 1000);
    try global(&b, "i1024_two_pow_1000", try b.bigIntConst(try b.intType(1024), big.toConst()));
    big.negate();
    try global(&b, "i1024_minus_two_pow_1000", try b.bigIntConst(try b.intType(1024), big.toConst()));
    try big.set(0);
    try global(&b, "i4096_zero", try b.bigIntConst(try b.intType(4096), big.toConst()));
    try global(&b, "i128_literal", try b.intConst(.i128, 0x7fff_ffff_ffff_ffff_0000_0000_0000_0001));
    try global(&b, "i200_literal", try b.intConst(try b.intType(200), -0x1_0000_0000_0000_0000_0000_0000_0000));
    return b;
}

/// `half` constants, including special values.
pub fn constants_half(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "constants_half");
    errdefer b.deinit();
    try global(&b, "h_one", try b.halfConst(@bitCast(@as(u16, 0x3c00))));
    try global(&b, "h_neg_zero", try b.halfConst(@bitCast(@as(u16, 0x8000))));
    try global(&b, "h_inf", try b.halfConst(@bitCast(@as(u16, 0x7c00))));
    try global(&b, "h_neg_inf", try b.halfConst(@bitCast(@as(u16, 0xfc00))));
    try global(&b, "h_qnan", try b.halfConst(@bitCast(@as(u16, 0x7e00))));
    try global(&b, "h_snan", try b.halfConst(@bitCast(@as(u16, 0x7c01))));
    try global(&b, "h_denorm", try b.halfConst(@bitCast(@as(u16, 0x0001))));
    try global(&b, "h_max", try b.halfConst(@bitCast(@as(u16, 0x7bff))));
    return b;
}

/// `bfloat` constants (given as `f32` with a zero low half), including
/// `fpConst`, `nanConst` and `bfloatValue`. gleamx fix: the bitcode wrote
/// the low 16 bits of the `f32`, which are always zero, so every `bfloat`
/// constant read back as `0xR0000`.
pub fn constants_bfloat(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "constants_bfloat");
    errdefer b.deinit();
    try global(&b, "bf_one_and_half", try b.bfloatConst(1.5));
    try global(&b, "bf_neg_zero", try b.bfloatConst(@bitCast(@as(u32, 0x8000_0000))));
    try global(&b, "bf_inf", try b.bfloatConst(@bitCast(@as(u32, 0x7f80_0000))));
    try global(&b, "bf_nan", try b.bfloatConst(@bitCast(@as(u32, 0x7fc0_0000))));
    try global(&b, "bf_denorm", try b.bfloatConst(@bitCast(@as(u32, 0x0001_0000))));
    try global(&b, "fp_bfloat", try b.fpConst(.bfloat, -2.0));
    try global(&b, "nan_bfloat", try b.nanConst(.bfloat));
    const f = try b.addFunction(try b.fnType(.void, &.{.ptr}, .normal), try b.strtabString("store_bfloat"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    _ = try wip.store(.normal, try b.bfloatValue(2.0), wip.arg(0), .default);
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

/// `float` constants: exact and inexact values and special values.
pub fn constants_float(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "constants_float");
    errdefer b.deinit();
    try global(&b, "f_one", try b.floatConst(1.0));
    try global(&b, "f_tenth", try b.floatConst(0.1));
    try global(&b, "f_neg", try b.floatConst(-1234.5));
    try global(&b, "f_neg_zero", try b.floatConst(-0.0));
    try global(&b, "f_inf", try b.floatConst(std.math.inf(f32)));
    try global(&b, "f_neg_inf", try b.floatConst(-std.math.inf(f32)));
    try global(&b, "f_qnan", try b.floatConst(@bitCast(@as(u32, 0x7fc0_0000))));
    try global(&b, "f_nan_payload", try b.floatConst(@bitCast(@as(u32, 0x7fc0_1234))));
    try global(&b, "f_snan", try b.floatConst(@bitCast(@as(u32, 0x7f80_0001))));
    try global(&b, "f_neg_nan", try b.floatConst(@bitCast(@as(u32, 0xffc0_0000))));
    try global(&b, "f_denorm_min", try b.floatConst(@bitCast(@as(u32, 0x0000_0001))));
    try global(&b, "f_max", try b.floatConst(@bitCast(@as(u32, 0x7f7f_ffff))));
    return b;
}

/// `double` constants: exact and inexact values and special values.
pub fn constants_double(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "constants_double");
    errdefer b.deinit();
    try global(&b, "d_one", try b.doubleConst(1.0));
    try global(&b, "d_tenth", try b.doubleConst(0.1));
    try global(&b, "d_big", try b.doubleConst(1.0e300));
    try global(&b, "d_neg_zero", try b.doubleConst(-0.0));
    try global(&b, "d_inf", try b.doubleConst(std.math.inf(f64)));
    try global(&b, "d_neg_inf", try b.doubleConst(-std.math.inf(f64)));
    try global(&b, "d_qnan", try b.doubleConst(@bitCast(@as(u64, 0x7ff8_0000_0000_0000))));
    try global(&b, "d_snan", try b.doubleConst(@bitCast(@as(u64, 0x7ff0_0000_0000_0001))));
    try global(&b, "d_denorm_min", try b.doubleConst(@bitCast(@as(u64, 0x0000_0000_0000_0001))));
    try global(&b, "d_max", try b.doubleConst(@bitCast(@as(u64, 0x7fef_ffff_ffff_ffff))));
    return b;
}

/// `fp128` constants.
pub fn constants_fp128(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "constants_fp128");
    errdefer b.deinit();
    try global(&b, "q_one", try b.fp128Const(@bitCast(@as(u128, 0x3fff_0000_0000_0000_0000_0000_0000_0000))));
    try global(&b, "q_third", try b.fp128Const(@bitCast(@as(u128, 0x3ffd_5555_5555_5555_5555_5555_5555_5555))));
    try global(&b, "q_neg_zero", try b.fp128Const(@bitCast(@as(u128, 0x8000_0000_0000_0000_0000_0000_0000_0000))));
    try global(&b, "q_inf", try b.fp128Const(@bitCast(@as(u128, 0x7fff_0000_0000_0000_0000_0000_0000_0000))));
    try global(&b, "q_nan", try b.fp128Const(@bitCast(@as(u128, 0x7fff_8000_0000_0000_0000_0000_0000_0000))));
    try global(&b, "q_denorm_min", try b.fp128Const(@bitCast(@as(u128, 1))));
    return b;
}

/// `x86_fp80` constants.
pub fn constants_x86_fp80(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "constants_x86_fp80");
    errdefer b.deinit();
    try global(&b, "x_one", try b.x86_fp80Const(@bitCast(@as(u80, 0x3fff_8000_0000_0000_0000))));
    try global(&b, "x_neg_two", try b.x86_fp80Const(@bitCast(@as(u80, 0xc000_8000_0000_0000_0000))));
    try global(&b, "x_neg_zero", try b.x86_fp80Const(@bitCast(@as(u80, 0x8000_0000_0000_0000_0000))));
    try global(&b, "x_inf", try b.x86_fp80Const(@bitCast(@as(u80, 0x7fff_8000_0000_0000_0000))));
    try global(&b, "x_nan", try b.x86_fp80Const(@bitCast(@as(u80, 0x7fff_c000_0000_0000_0000))));
    try global(&b, "x_denorm_min", try b.x86_fp80Const(@bitCast(@as(u80, 1))));
    return b;
}

/// `ppc_fp128` constants (pairs of doubles).
pub fn constants_ppc_fp128(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "constants_ppc_fp128");
    errdefer b.deinit();
    try global(&b, "p_one", try b.ppc_fp128Const(.{ 1.0, 0.0 }));
    try global(&b, "p_sum", try b.ppc_fp128Const(.{ 1.0, 1.0e-20 }));
    try global(&b, "p_neg_zero", try b.ppc_fp128Const(.{ -0.0, 0.0 }));
    try global(&b, "p_inf", try b.ppc_fp128Const(.{ std.math.inf(f64), 0.0 }));
    try global(&b, "p_nan", try b.ppc_fp128Const(.{ @bitCast(@as(u64, 0x7ff8_0000_0000_0000)), 0.0 }));
    return b;
}

/// `fpConst` and `nanConst` for every floating-point type but `bfloat`
/// (see `constants_bfloat`).
pub fn constants_fp_generic(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "constants_fp_generic");
    errdefer b.deinit();
    try global(&b, "fp_half", try b.fpConst(.half, 2.5));
    try global(&b, "fp_float", try b.fpConst(.float, 0.25));
    try global(&b, "fp_double", try b.fpConst(.double, 3.0e-5));
    try global(&b, "fp_fp128", try b.fpConst(.fp128, 1.0e100));
    try global(&b, "fp_x86_fp80", try b.fpConst(.x86_fp80, -7.0));
    try global(&b, "fp_ppc_fp128", try b.fpConst(.ppc_fp128, 0.5));
    try global(&b, "nan_half", try b.nanConst(.half));
    try global(&b, "nan_float", try b.nanConst(.float));
    try global(&b, "nan_double", try b.nanConst(.double));
    try global(&b, "nan_fp128", try b.nanConst(.fp128));
    try global(&b, "nan_x86_fp80", try b.nanConst(.x86_fp80));
    try global(&b, "nan_ppc_fp128", try b.nanConst(.ppc_fp128));
    return b;
}

/// `null`, `undef`, `poison` and `zeroinitializer` of several types.
pub fn constants_special(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "constants_special");
    errdefer b.deinit();
    const s_ty = try b.structType(.normal, &.{ .i32, .ptr });
    const a_ty = try b.arrayType(3, .i16);
    const v_ty = try b.vectorType(.normal, 4, .float);
    try global(&b, "null_ptr", try b.nullConst(.ptr));
    try global(&b, "null_ptr_as1", try b.nullConst(try b.ptrType(@fromBackingInt(1))));
    try global(&b, "undef_i32", try b.undefConst(.i32));
    try global(&b, "undef_struct", try b.undefConst(s_ty));
    try global(&b, "poison_i64", try b.poisonConst(.i64));
    try global(&b, "poison_vector", try b.poisonConst(v_ty));
    try global(&b, "zero_i8", try b.zeroInitConst(.i8));
    try global(&b, "zero_double", try b.zeroInitConst(.double));
    try global(&b, "zero_ptr", try b.zeroInitConst(.ptr));
    try global(&b, "zero_struct", try b.zeroInitConst(s_ty));
    try global(&b, "zero_array", try b.zeroInitConst(a_ty));
    try global(&b, "zero_vector", try b.zeroInitConst(v_ty));
    try global(&b, "zero_i256", try b.zeroInitConst(try b.intType(256)));
    try global(&b, "zero_fp128", try b.zeroInitConst(.fp128));
    return b;
}

/// The `none` constant (`token none`). Invalid IR by construction: no
/// global or instruction the builder can make accepts a token. Kept to pin
/// printing and encoding.
pub fn constants_none(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "constants_none");
    errdefer b.deinit();
    try global(&b, "token_none", try b.noneConst(.token));
    return b;
}

/// Struct, packed struct, array, string, vector and splat constants.
pub fn constants_aggregate(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "constants_aggregate");
    errdefer b.deinit();
    const s_ty = try b.structType(.normal, &.{ .i8, .i32, .double });
    try global(&b, "a_struct", try b.structConst(s_ty, &.{
        try b.intConst(.i8, 1),
        try b.intConst(.i32, 2),
        try b.doubleConst(3.0),
    }));
    const p_ty = try b.structType(.@"packed", &.{ .i8, .i32 });
    try global(&b, "a_packed", try b.structConst(p_ty, &.{ try b.intConst(.i8, 4), try b.intConst(.i32, 5) }));
    const named = try b.opaqueType(try b.string("Pair"));
    b.namedTypeSetBody(named, try b.structType(.normal, &.{ .i16, .i16 }));
    try global(&b, "a_named", try b.structConst(named, &.{ try b.intConst(.i16, 6), try b.intConst(.i16, 7) }));
    try global(&b, "a_struct_zeros", try b.structConst(s_ty, &.{
        try b.intConst(.i8, 0),
        try b.intConst(.i32, 0),
        try b.doubleConst(0.0),
    }));
    const a_ty = try b.arrayType(3, .i32);
    try global(&b, "an_array", try b.arrayConst(a_ty, &.{
        try b.intConst(.i32, 10),
        try b.intConst(.i32, 20),
        try b.intConst(.i32, 30),
    }));
    try global(&b, "an_array_same", try b.arrayConst(a_ty, &.{
        try b.intConst(.i32, 9),
        try b.intConst(.i32, 9),
        try b.intConst(.i32, 9),
    }));
    try global(&b, "a_nested_array", try b.arrayConst(try b.arrayType(2, s_ty), &.{
        try b.zeroInitConst(s_ty),
        try b.undefConst(s_ty),
    }));
    try global(&b, "a_string", try b.stringConst(try b.string("hello, world\n")));
    try global(&b, "a_string_nul", try b.stringConst(try b.stringNull("with nul")));
    try global(&b, "a_string_escapes", try b.stringConst(try b.string("quote\" back\\ tab\t high\xff")));
    try global(&b, "a_string_zeros", try b.stringConst(try b.string("\x00\x00\x00")));
    const v_ty = try b.vectorType(.normal, 4, .i32);
    try global(&b, "a_vector", try b.vectorConst(v_ty, &.{
        try b.intConst(.i32, 1),
        try b.intConst(.i32, 2),
        try b.intConst(.i32, 3),
        try b.intConst(.i32, 4),
    }));
    try global(&b, "a_vector_same", try b.vectorConst(v_ty, &.{
        try b.intConst(.i32, 8),
        try b.intConst(.i32, 8),
        try b.intConst(.i32, 8),
        try b.intConst(.i32, 8),
    }));
    try global(&b, "a_splat", try b.splatConst(try b.vectorType(.normal, 8, .float), try b.floatConst(1.0)));
    try global(&b, "a_splat_i1", try b.splatConst(try b.vectorType(.normal, 2, .i1), .true));
    try global(&b, "a_float_vector", try b.vectorConst(try b.vectorType(.normal, 2, .double), &.{
        try b.doubleConst(0.5),
        try b.doubleConst(-0.5),
    }));
    return b;
}

/// `blockaddress`, `dso_local_equivalent` and `no_cfi`.
pub fn constants_function_refs(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "constants_function_refs");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("with_blocks"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    const entry = try wip.block(0, "entry");
    const target = try wip.block(1, "target");
    wip.cursor = .{ .block = entry };
    _ = try wip.br(target);
    wip.cursor = .{ .block = target };
    _ = try wip.retVoid();
    try wip.finish();

    const decl = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("external_fn"), .default);
    try global(&b, "block_addr", try b.blockAddrConst(f, @fromBackingInt(1)));
    try global(&b, "dso_equiv", try b.dsoLocalEquivalentConst(decl));
    try global(&b, "no_cfi_ref", try b.noCfiConst(decl));
    return b;
}

/// Cast constant expressions, via `castConst` and `convConst`.
pub fn constants_cast(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "constants_cast");
    errdefer b.deinit();
    const target = try b.addVariable(try b.strtabString("target"), .i64, .default);
    try target.setInitializer(try b.intConst(.i64, 0), &b);
    const target_ptr = target.toConst(&b);
    const ptr_as1 = try b.ptrType(@fromBackingInt(1));

    try global(&b, "c_ptrtoint", try b.castConst(.ptrtoint, target_ptr, .i64));
    try global(&b, "c_trunc_ptrtoint", try b.castConst(.trunc, try b.castConst(.ptrtoint, target_ptr, .i64), .i32));
    try global(&b, "c_inttoptr", try b.castConst(.inttoptr, try b.intConst(.i64, 0x1000), .ptr));
    try global(&b, "c_addrspacecast", try b.castConst(.addrspacecast, target_ptr, ptr_as1));
    try global(&b, "c_bitcast", try b.castConst(.bitcast, try b.vectorConst(try b.vectorType(.normal, 2, .i32), &.{
        try b.intConst(.i32, 1),
        try b.intConst(.i32, 2),
    }), .i64));
    try global(&b, "conv_ptrtoint", try b.convConst(target_ptr, .i64));
    try global(&b, "conv_inttoptr", try b.convConst(try b.intConst(.i64, 0x2000), .ptr));
    try global(&b, "conv_trunc", try b.convConst(try b.castConst(.ptrtoint, target_ptr, .i64), .i16));
    try global(&b, "conv_addrspacecast", try b.convConst(target_ptr, ptr_as1));
    try global(&b, "conv_same", try b.convConst(try b.intConst(.i32, 5), .i32));
    return b;
}

/// `getelementptr` constant expressions: plain, inbounds, struct and array
/// indexing, and an `inrange` range (`constants_gep_inrange` has more).
/// gleamx fix: upstream's `inrange` was an operand index (`1` here, the
/// array field), stored but never emitted; `inrange(0, 32)` is the same
/// constraint in LLVM 22's form, the bytes of that field relative to the
/// result.
pub fn constants_gep(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "constants_gep");
    errdefer b.deinit();
    const s_ty = try b.structType(.normal, &.{ .i32, try b.arrayType(4, .i64) });
    const base = try b.addVariable(try b.strtabString("base"), s_ty, .default);
    try base.setInitializer(try b.zeroInitConst(s_ty), &b);
    const base_ptr = base.toConst(&b);
    try global(&b, "g_plain", try b.gepConst(.normal, .i8, base_ptr, null, &.{try b.intConst(.i64, 4)}));
    try global(&b, "g_inbounds", try b.gepConst(.inbounds, s_ty, base_ptr, null, &.{
        try b.intConst(.i64, 0),
        try b.intConst(.i32, 1),
        try b.intConst(.i64, 2),
    }));
    try global(&b, "g_negative", try b.gepConst(.normal, .i32, base_ptr, null, &.{try b.intConst(.i64, -1)}));
    try global(&b, "g_inrange", try b.gepConst(.inbounds, s_ty, base_ptr, .{ .start = 0, .end = 32 }, &.{
        try b.intConst(.i64, 0),
        try b.intConst(.i32, 1),
    }));
    try global(&b, "g_no_indices", try b.gepConst(.normal, .i8, base_ptr, null, &.{}));
    return b;
}

/// `getelementptr` constant expressions with LLVM 22's `inrange(start, end)`:
/// a vtable slot (a negative start), a plain (not inbounds) GEP, and a base
/// in address space 270, whose index type is 32 bits wide (the range is
/// encoded with that bit width). gleamx fix: upstream stored an operand index
/// and emitted nothing.
pub fn constants_gep_inrange(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "constants_gep_inrange");
    errdefer b.deinit();
    const slots_ty = try b.arrayType(4, .ptr);
    const vt_ty = try b.structType(.normal, &.{ slots_ty, slots_ty });
    const vt = try b.addVariable(try b.strtabString("vtable"), vt_ty, .default);
    try vt.setInitializer(try b.zeroInitConst(vt_ty), &b);
    vt.setMutability(.constant, &b);
    try global(&b, "vtable_slot", try b.gepConst(.inbounds, vt_ty, vt.toConst(&b), .{ .start = -16, .end = 16 }, &.{
        try b.intConst(.i64, 0),
        try b.intConst(.i32, 1),
        try b.intConst(.i64, 2),
    }));
    try global(&b, "plain_inrange", try b.gepConst(.normal, .i8, vt.toConst(&b), .{ .start = 0, .end = 8 }, &.{
        try b.intConst(.i64, 8),
    }));
    const as270: Builder.AddrSpace = @fromBackingInt(270);
    const narrow = try b.addVariable(try b.strtabString("narrow"), slots_ty, as270);
    try narrow.setInitializer(try b.zeroInitConst(slots_ty), &b);
    try global(&b, "narrow_inrange", try b.gepConst(.inbounds, .i32, narrow.toConst(&b), .{ .start = -4, .end = 4 }, &.{
        try b.intConst(.i32, 1),
    }));
    return b;
}

/// Binary constant expressions without flags: `add`, `sub` and `xor`.
pub fn constants_binary(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "constants_binary");
    errdefer b.deinit();
    const x = try b.addVariable(try b.strtabString("x"), .i8, .default);
    try x.setInitializer(try b.intConst(.i8, 0), &b);
    const y = try b.addVariable(try b.strtabString("y"), .i8, .default);
    try y.setInitializer(try b.intConst(.i8, 0), &b);
    const px = try b.castConst(.ptrtoint, x.toConst(&b), .i64);
    const py = try b.castConst(.ptrtoint, y.toConst(&b), .i64);
    try global(&b, "b_add", try b.binConst(.add, px, py));
    try global(&b, "b_sub", try b.binConst(.sub, px, py));
    try global(&b, "b_xor", try b.binConst(.xor, px, try b.intConst(.i64, -1)));
    return b;
}

/// `add`/`sub` constant expressions with `nsw`/`nuw`. gleamx fix: the
/// bitcode CE_BINOP records omitted the flags operand, so the flags were lost.
pub fn constants_binary_flags(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "constants_binary_flags");
    errdefer b.deinit();
    const x = try b.addVariable(try b.strtabString("x"), .i8, .default);
    try x.setInitializer(try b.intConst(.i8, 0), &b);
    const px = try b.castConst(.ptrtoint, x.toConst(&b), .i64);
    try global(&b, "b_add_nsw", try b.binConst(.@"add nsw", px, try b.intConst(.i64, 1)));
    try global(&b, "b_add_nuw", try b.binConst(.@"add nuw", px, try b.intConst(.i64, 2)));
    try global(&b, "b_sub_nsw", try b.binConst(.@"sub nsw", px, try b.intConst(.i64, 3)));
    try global(&b, "b_sub_nuw", try b.binConst(.@"sub nuw", px, try b.intConst(.i64, 4)));
    return b;
}

/// A shift of a constant expression. LLVM 19 removed `shl` constant
/// expressions, so the builder has no `shl` constant (gleamx fix; the
/// reference's `binConst(.shl, ...)` produced IR LLVM 22 rejects): the shift
/// is an `shl` instruction whose operands are constants.
pub fn constants_binary_shl(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "constants_binary_shl");
    errdefer b.deinit();
    const x = try b.addVariable(try b.strtabString("x"), .i8, .default);
    try x.setInitializer(try b.intConst(.i8, 0), &b);
    const px = try b.castConst(.ptrtoint, x.toConst(&b), .i64);
    const f = try b.addFunction(try b.fnType(.i64, &.{}, .normal), try b.strtabString("b_shl"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const shifted = try wip.bin(.shl, px.toValue(), try b.intValue(.i64, 3), "shifted");
    _ = try wip.ret(shifted);
    try wip.finish();
    return b;
}

/// Inline assembly constants with every combination of `Assembly.Info`
/// flags, called through `callAsm`, and `asmConst`/`asmValue` directly.
pub fn constants_asm(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "constants_asm");
    errdefer b.deinit();
    const asm_ty = try b.fnType(.void, &.{}, .normal);
    const f = try b.addFunction(asm_ty, try b.strtabString("asm_calls"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    wip.cursor = .{ .block = try wip.block(0, "entry") };
    const nop = try b.string("nop");
    const no_constraints = try b.string("");
    const infos = [_]Builder.Constant.Assembly.Info{
        .{},
        .{ .sideeffect = true },
        .{ .alignstack = true },
        .{ .sideeffect = true, .alignstack = true },
        .{ .inteldialect = true },
        .{ .sideeffect = true, .inteldialect = true },
        .{ .alignstack = true, .inteldialect = true },
        .{ .sideeffect = true, .alignstack = true, .inteldialect = true },
        .{ .unwind = true },
        .{ .sideeffect = true, .unwind = true },
        .{ .alignstack = true, .unwind = true },
        .{ .sideeffect = true, .alignstack = true, .unwind = true },
        .{ .inteldialect = true, .unwind = true },
        .{ .sideeffect = true, .inteldialect = true, .unwind = true },
        .{ .alignstack = true, .inteldialect = true, .unwind = true },
        .{ .sideeffect = true, .alignstack = true, .inteldialect = true, .unwind = true },
    };
    for (infos) |info| {
        _ = try wip.callAsm(.none, asm_ty, info, nop, no_constraints, &.{}, "");
    }
    const asm_with_operands_ty = try b.fnType(.i32, &.{ .i32, .i32 }, .normal);
    const sum = try wip.callAsm(
        .none,
        asm_with_operands_ty,
        .{},
        try b.string("lea ($1,$2), $0\n\t# \"quoted\" \\ text"),
        try b.string("=r,r,r,~{dirflag},~{fpsr},~{flags}"),
        &.{ try b.intValue(.i32, 1), try b.intValue(.i32, 2) },
        "sum",
    );
    _ = sum;
    const direct = try b.asmValue(asm_ty, .{ .sideeffect = true }, try b.string("pause"), no_constraints);
    _ = try wip.call(.normal, .ccc, .none, asm_ty, direct, &.{}, "");
    const direct_const = try b.asmConst(asm_ty, .{ .sideeffect = true }, try b.string("mfence"), no_constraints);
    _ = try wip.call(.normal, .ccc, .none, asm_ty, direct_const.toValue(), &.{}, "");
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}

/// The `*Value` constructors, used as instruction operands.
pub fn constants_values(gpa: Allocator) !Builder {
    var b = try common.init(gpa, "constants_values");
    errdefer b.deinit();
    const f = try b.addFunction(try b.fnType(.void, &.{.ptr}, .normal), try b.strtabString("stores"), .default);
    const decl = try b.addFunction(try b.fnType(.void, &.{}, .normal), try b.strtabString("decl"), .default);
    var wip = try Builder.WipFunction.init(&b, .{ .function = f, .strip = false });
    defer wip.deinit();
    const entry = try wip.block(0, "entry");
    const next = try wip.block(1, "next");
    wip.cursor = .{ .block = entry };
    const p = wip.arg(0);
    var big: std.math.big.int.Managed = try .init(gpa);
    defer big.deinit();
    try big.set(@as(i128, -170141183460469231731687303715884105728));
    _ = try wip.store(.normal, try b.intValue(.i32, 7), p, .default);
    _ = try wip.store(.normal, try b.bigIntValue(.i128, big.toConst()), p, .default);
    _ = try wip.store(.normal, try b.fpValue(.double, 2.5), p, .default);
    _ = try wip.store(.normal, try b.nanValue(.float), p, .default);
    _ = try wip.store(.normal, try b.halfValue(@bitCast(@as(u16, 0x3555))), p, .default);
    _ = try wip.store(.normal, try b.floatValue(0.75), p, .default);
    _ = try wip.store(.normal, try b.doubleValue(-0.125), p, .default);
    _ = try wip.store(.normal, try b.fp128Value(@bitCast(@as(u128, 0x4000_0000_0000_0000_0000_0000_0000_0000))), p, .default);
    _ = try wip.store(.normal, try b.x86_fp80Value(@bitCast(@as(u80, 0x4000_8000_0000_0000_0000))), p, .default);
    _ = try wip.store(.normal, try b.ppc_fp128Value(.{ 2.0, 0.0 }), p, .default);
    _ = try wip.store(.normal, try b.nullValue(.ptr), p, .default);
    const s_ty = try b.structType(.normal, &.{ .i8, .i8 });
    _ = try wip.store(.normal, try b.structValue(s_ty, &.{ try b.intConst(.i8, 1), try b.intConst(.i8, 2) }), p, .default);
    _ = try wip.store(.normal, try b.arrayValue(try b.arrayType(2, .i8), &.{ try b.intConst(.i8, 3), try b.intConst(.i8, 4) }), p, .default);
    _ = try wip.store(.normal, try b.stringValue(try b.string("abc")), p, .default);
    const v_ty = try b.vectorType(.normal, 2, .i16);
    _ = try wip.store(.normal, try b.vectorValue(v_ty, &.{ try b.intConst(.i16, 5), try b.intConst(.i16, 6) }), p, .default);
    _ = try wip.store(.normal, try b.splatValue(v_ty, try b.intConst(.i16, 7)), p, .default);
    _ = try wip.store(.normal, try b.zeroInitValue(s_ty), p, .default);
    _ = try wip.store(.normal, try b.undefValue(.i64), p, .default);
    _ = try wip.store(.normal, try b.poisonValue(.i64), p, .default);
    _ = try wip.store(.normal, try b.blockAddrValue(f, @fromBackingInt(1)), p, .default);
    _ = try wip.store(.normal, try b.dsoLocalEquivalentValue(decl), p, .default);
    _ = try wip.store(.normal, try b.noCfiValue(decl), p, .default);
    _ = try wip.store(.normal, try b.convValue(try b.intConst(.i64, 0x40), .ptr), p, .default);
    _ = try wip.store(.normal, try b.castValue(.ptrtoint, decl.toConst(&b), .i64), p, .default);
    _ = try wip.store(.normal, try b.gepValue(.inbounds, .i8, decl.toConst(&b), null, &.{try b.intConst(.i64, 1)}), p, .default);
    _ = try wip.store(.normal, try b.binValue(.add, try b.castConst(.ptrtoint, decl.toConst(&b), .i64), try b.intConst(.i64, 8)), p, .default);
    _ = try wip.br(next);
    wip.cursor = .{ .block = next };
    _ = try wip.retVoid();
    try wip.finish();
    return b;
}
