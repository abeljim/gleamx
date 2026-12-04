//! Oracle goldens for the instruction, intrinsic and combined cases: each test
//! rebuilds one oracle case (see `oracle/cases/{instructions,intrinsics,
//! combined}.zig`, same name) and compares `Builder::print` byte for byte with
//! `tests/golden/<case>.ll` and `Builder::to_bitcode` byte for byte with
//! `tests/golden/<case>.bc`, both written by the Zig reference builder
//! (`oracle/main.zig`).
//!
//! Every call is made in Zig's evaluation order (arguments left to right,
//! inner calls first), since interning order shows in the output.

use gleam_llvm_ir::builder::*;

/// `common.triple`.
const TRIPLE: &[u8] = b"x86_64-unknown-linux-gnu";
/// `common.data_layout`.
const DATA_LAYOUT: &[u8] =
    b"e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128";

/// `oracle/main.zig`'s `producer`, recorded in the IDENTIFICATION block.
const PRODUCER: Producer<'static> = Producer {
    name: b"gleam-llvm-ir-oracle",
    version: SemanticVersion {
        major: 1,
        minor: 0,
        patch: 0,
    },
};

/// `Builder.init` with Roc's `Options.triple` and `Options.data_layout`
/// overrides. The oracle runs on (and defaults `target` to) x86_64 Linux.
fn init_with(name: &[u8], triple: &[u8], data_layout: &[u8], strip: bool) -> Builder {
    let target = Target::x86_64_linux_gnu();
    Builder::init(Options {
        strip,
        name,
        triple,
        data_layout,
        ..Options::new(&target)
    })
}

/// `common.init`.
fn init(name: &str) -> Builder {
    init_with(name.as_bytes(), TRIPLE, DATA_LAYOUT, false)
}

fn golden_path(name: &str, extension: &str) -> std::string::String {
    format!(
        "{}/tests/golden/{name}.{extension}",
        env!("CARGO_MANIFEST_DIR")
    )
}

/// Prints `b` and compares it with `<name>.ll`, then writes its bitcode and
/// compares it with `<name>.bc`, in the oracle's order (text first).
fn check(name: &str, mut b: Builder) {
    let mut text = std::string::String::new();
    b.print(&mut text).unwrap();
    let path = golden_path(name, "ll");
    let expected = std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("{path}: {err}"));
    pretty_assertions::assert_eq!(text, expected);

    // `oracle/main.zig`: each word as 4 little-endian bytes.
    let bytes: Vec<u8> = b
        .to_bitcode(PRODUCER)
        .iter()
        .flat_map(|word| word.to_le_bytes())
        .collect();
    let path = golden_path(name, "bc");
    let expected = std::fs::read(&path).unwrap_or_else(|err| panic!("{path}: {err}"));
    if bytes != expected {
        let word = bytes
            .chunks(4)
            .zip(expected.chunks(4))
            .position(|(a, b)| a != b)
            .unwrap_or(bytes.len().min(expected.len()) / 4);
        panic!(
            "{name}.bc differs: {} bytes, expected {}; first differing word {word}",
            bytes.len(),
            expected.len()
        );
    }
}

fn s(b: &mut Builder, name: &str) -> StrtabString {
    b.strtab_string(name.as_bytes())
}

fn ms(b: &mut Builder, text: &str) -> MetadataString {
    b.metadata_string(text.as_bytes())
}

/// `b.addFunction(try b.fnType(ret, params, kind), try b.strtabString(name), .default)`.
fn add_fn(
    b: &mut Builder,
    ret: Type,
    params: &[Type],
    kind: TypeFunctionKind,
    name: &str,
) -> FunctionIndex {
    let ty = b.fn_type(ret, params, kind);
    let name = s(b, name);
    b.add_function(ty, name, AddrSpace::DEFAULT)
}

/// `add_fn` with `.normal` kind.
fn add_normal_fn(b: &mut Builder, ret: Type, params: &[Type], name: &str) -> FunctionIndex {
    add_fn(b, ret, params, TypeFunctionKind::Normal, name)
}

fn wip_init(b: &mut Builder, function: FunctionIndex) -> WipFunction<'_> {
    WipFunction::init(
        b,
        WipFunctionInitOptions {
            function,
            strip: false,
        },
    )
}

fn at(block: WipFunctionBlockIndex) -> WipFunctionCursor {
    WipFunctionCursor {
        block,
        instruction: 0,
    }
}

/// `wip.store(.normal, val, ptr, .default)`.
fn store(wip: &mut WipFunction<'_>, val: Value, ptr: Value) {
    wip.store(MemoryAccessKind::Normal, val, ptr, Alignment::DEFAULT);
}

fn align(bytes: u64) -> Alignment {
    Alignment::from_byte_units(bytes)
}

fn finish(mut wip: WipFunction<'_>) {
    wip.finish();
    wip.deinit();
}

// instructions.zig

#[test]
fn inst_ret_unreachable() {
    let mut b = init("inst_ret_unreachable");
    let f = add_normal_fn(&mut b, Type::I64, &[Type::I64], "ret_value");
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let a0 = wip.arg(0);
    wip.ret(a0);
    finish(wip);

    let g = add_normal_fn(&mut b, Type::VOID, &[], "ret_void");
    let mut wip_g = wip_init(&mut b, g);
    wip_g.cursor = at(wip_g.block(0, b"entry"));
    wip_g.ret_void();
    finish(wip_g);

    let h = add_normal_fn(&mut b, Type::VOID, &[], "never_returns");
    let mut wip_h = wip_init(&mut b, h);
    wip_h.cursor = at(wip_h.block(0, b"entry"));
    wip_h.unreachable();
    finish(wip_h);

    let struct_ty = b.struct_type(TypeStructureKind::Normal, &[Type::I32, Type::FLOAT]);
    let s_fn = add_normal_fn(&mut b, struct_ty, &[], "ret_struct");
    let mut wip_s = wip_init(&mut b, s_fn);
    wip_s.cursor = at(wip_s.block(0, b"entry"));
    let ty = wip_s
        .builder
        .struct_type(TypeStructureKind::Normal, &[Type::I32, Type::FLOAT]);
    let one = wip_s.builder.int_const(Type::I32, 1);
    let two = wip_s.builder.float_const(2.0);
    let val = wip_s.builder.struct_value(ty, &[one, two]);
    wip_s.ret(val);
    finish(wip_s);
    check("inst_ret_unreachable", b);
}

#[test]
fn inst_br() {
    let mut b = init("inst_br");
    let f = add_normal_fn(&mut b, Type::I32, &[Type::I1, Type::I1], "branches");
    let mut wip = wip_init(&mut b, f);
    let entry = wip.block(0, b"entry");
    let b1 = wip.block(2, b"b1");
    let b2 = wip.block(2, b"b2");
    let exit = wip.block(1, b"exit");
    wip.cursor = at(entry);
    let a0 = wip.arg(0);
    wip.br_cond(a0, b1, b2, WipFunctionBrCondWeights::None);
    wip.cursor = at(b1);
    let a1 = wip.arg(1);
    wip.br_cond(a1, b2, exit, WipFunctionBrCondWeights::Unpredictable);
    wip.cursor = at(b2);
    wip.br(b1);
    wip.cursor = at(exit);
    let zero = wip.builder.int_value(Type::I32, 0);
    wip.ret(zero);
    finish(wip);
    check("inst_br", b);
}

#[test]
fn inst_switch() {
    let mut b = init("inst_switch");
    let f = add_normal_fn(
        &mut b,
        Type::I32,
        &[Type::I32, Type::I8, Type::I64],
        "switches",
    );
    let mut wip = wip_init(&mut b, f);
    let entry = wip.block(0, b"entry");
    let s2 = wip.block(1, b"s2");
    let case_a = wip.block(3, b"case_a");
    let case_b = wip.block(2, b"case_b");
    let default = wip.block(1, b"default");

    wip.cursor = at(entry);
    let a0 = wip.arg(0);
    let mut sw1 = wip.switch(a0, s2, 3, FunctionInstructionBrCondWeights::NONE);
    let c = wip.builder.int_const(Type::I32, 1);
    sw1.add_case(c, case_a, &mut wip);
    let c = wip.builder.int_const(Type::I32, 2);
    sw1.add_case(c, case_b, &mut wip);
    let c = wip.builder.int_const(Type::I32, -7);
    sw1.add_case(c, case_a, &mut wip);
    sw1.finish(&mut wip);

    wip.cursor = at(s2);
    let branch_weights = ms(wip.builder, "branch_weights").to_metadata();
    let w: Vec<Metadata> = [10, 90, 5]
        .into_iter()
        .map(|weight| {
            let weight = wip.builder.int_const(Type::I32, weight);
            wip.builder.metadata_constant(weight)
        })
        .collect();
    let weights = wip
        .builder
        .metadata_tuple(&[branch_weights, w[0], w[1], w[2]]);
    let a1 = wip.arg(1);
    let mut sw2 = wip.switch(
        a1,
        default,
        2,
        FunctionInstructionBrCondWeights::from_metadata(weights),
    );
    let c = wip.builder.int_const(Type::I8, 0);
    sw2.add_case(c, case_a, &mut wip);
    let c = wip.builder.int_const(Type::I8, -1);
    sw2.add_case(c, case_b, &mut wip);
    sw2.finish(&mut wip);

    wip.cursor = at(case_a);
    let one = wip.builder.int_value(Type::I32, 1);
    wip.ret(one);
    wip.cursor = at(case_b);
    let two = wip.builder.int_value(Type::I32, 2);
    wip.ret(two);
    wip.cursor = at(default);
    let zero = wip.builder.int_value(Type::I32, 0);
    wip.ret(zero);
    finish(wip);
    check("inst_switch", b);
}

#[test]
fn inst_switch_unpredictable() {
    let mut b = init("inst_switch_unpredictable");
    let f = add_normal_fn(
        &mut b,
        Type::I32,
        &[Type::I64, Type::I64],
        "unpredictable_switch",
    );
    let mut wip = wip_init(&mut b, f);
    let entry = wip.block(0, b"entry");
    let next = wip.block(1, b"next");
    let one = wip.block(1, b"one");
    let default = wip.block(2, b"default");
    wip.cursor = at(entry);
    let a0 = wip.arg(0);
    let empty = wip.switch(a0, next, 0, FunctionInstructionBrCondWeights::UNPREDICTABLE);
    empty.finish(&mut wip);
    wip.cursor = at(next);
    let a1 = wip.arg(1);
    let mut sw = wip.switch(
        a1,
        default,
        2,
        FunctionInstructionBrCondWeights::UNPREDICTABLE,
    );
    let c = wip.builder.int_const(Type::I64, 1);
    sw.add_case(c, one, &mut wip);
    let c = wip.builder.int_const(Type::I64, 2);
    sw.add_case(c, default, &mut wip);
    sw.finish(&mut wip);
    wip.cursor = at(one);
    let v = wip.builder.int_value(Type::I32, 1);
    wip.ret(v);
    wip.cursor = at(default);
    let v = wip.builder.int_value(Type::I32, 0);
    wip.ret(v);
    finish(wip);
    check("inst_switch_unpredictable", b);
}

#[test]
fn inst_indirectbr() {
    let mut b = init("inst_indirectbr");
    let f = add_normal_fn(&mut b, Type::I32, &[Type::I1], "computed_goto");
    let mut wip = wip_init(&mut b, f);
    let entry = wip.block(0, b"entry");
    let first = wip.block(1, b"first");
    let second = wip.block(1, b"second");
    wip.cursor = at(entry);
    let a0 = wip.arg(0);
    let addr1 = wip.builder.block_addr_value(f, WipFunctionBlockIndex(1));
    let addr2 = wip.builder.block_addr_value(f, WipFunctionBlockIndex(2));
    let target = wip.select(FastMathKind::Normal, a0, addr1, addr2, b"target");
    wip.indirectbr(target, &[first, second]);
    wip.cursor = at(first);
    let v = wip.builder.int_value(Type::I32, 1);
    wip.ret(v);
    wip.cursor = at(second);
    let v = wip.builder.int_value(Type::I32, 2);
    wip.ret(v);
    finish(wip);
    check("inst_indirectbr", b);
}

#[test]
fn inst_binary_int() {
    use FunctionInstructionTag as T;
    let mut b = init("inst_binary_int");
    let v4 = b.vector_type(TypeVectorKind::Normal, 4, Type::I32);
    let f = add_normal_fn(
        &mut b,
        Type::VOID,
        &[Type::I32, Type::I32, v4, v4, Type::PTR],
        "int_ops",
    );
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let x = wip.arg(0);
    let y = wip.arg(1);
    let out = wip.arg(4);
    // The `nuw nsw` tags: `inst_binary_nuw_nsw`.
    for tag in [
        T::Add,
        T::AddNsw,
        T::AddNuw,
        T::Sub,
        T::SubNsw,
        T::SubNuw,
        T::Mul,
        T::MulNsw,
        T::MulNuw,
        T::Sdiv,
        T::SdivExact,
        T::Udiv,
        T::UdivExact,
        T::Srem,
        T::Urem,
        T::Shl,
        T::ShlNsw,
        T::ShlNuw,
        T::Lshr,
        T::LshrExact,
        T::Ashr,
        T::AshrExact,
        T::And,
        T::Or,
        T::Xor,
    ] {
        let r = wip.bin(tag, x, y, b"r");
        store(&mut wip, r, out);
    }
    let (a2, a3) = (wip.arg(2), wip.arg(3));
    let vr = wip.bin(T::AddNsw, a2, a3, b"vr");
    let vs = wip.bin(T::Xor, vr, a3, b"vs");
    store(&mut wip, vs, out);
    wip.ret_void();
    finish(wip);
    check("inst_binary_int", b);
}

#[test]
fn inst_binary_nuw_nsw() {
    use FunctionInstructionTag as T;
    let mut b = init("inst_binary_nuw_nsw");
    let v4 = b.vector_type(TypeVectorKind::Normal, 4, Type::I32);
    let f = add_normal_fn(
        &mut b,
        Type::VOID,
        &[Type::I32, Type::I32, v4, Type::PTR],
        "nuw_nsw_ops",
    );
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let out = wip.arg(3);
    let (a0, a1, a2) = (wip.arg(0), wip.arg(1), wip.arg(2));
    for tag in [T::AddNuwNsw, T::SubNuwNsw, T::MulNuwNsw, T::ShlNuwNsw] {
        let r = wip.bin(tag, a0, a1, b"r");
        store(&mut wip, r, out);
    }
    let vr = wip.bin(T::AddNuwNsw, a2, a2, b"vr");
    store(&mut wip, vr, out);
    wip.ret_void();
    finish(wip);
    check("inst_binary_nuw_nsw", b);
}

#[test]
fn inst_binary_float() {
    use FunctionInstructionTag as T;
    let mut b = init("inst_binary_float");
    let v2 = b.vector_type(TypeVectorKind::Normal, 2, Type::DOUBLE);
    let f = add_normal_fn(
        &mut b,
        Type::VOID,
        &[Type::DOUBLE, Type::DOUBLE, v2, Type::PTR],
        "float_ops",
    );
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let x = wip.arg(0);
    let y = wip.arg(1);
    let out = wip.arg(3);
    for tag in [
        T::Fadd,
        T::FaddFast,
        T::Fsub,
        T::FsubFast,
        T::Fmul,
        T::FmulFast,
        T::Fdiv,
        T::FdivFast,
        T::Frem,
        T::FremFast,
    ] {
        let r = wip.bin(tag, x, y, b"r");
        store(&mut wip, r, out);
    }
    let a2 = wip.arg(2);
    let vr = wip.bin(T::FmulFast, a2, a2, b"vr");
    store(&mut wip, vr, out);
    wip.ret_void();
    finish(wip);
    check("inst_binary_float", b);
}

#[test]
fn inst_unary() {
    let mut b = init("inst_unary");
    let f = add_normal_fn(
        &mut b,
        Type::VOID,
        &[Type::FLOAT, Type::I64, Type::PTR],
        "unary_ops",
    );
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let out = wip.arg(2);
    let (a0, a1) = (wip.arg(0), wip.arg(1));
    let v = wip.un(FunctionInstructionTag::Fneg, a0, b"fneg");
    store(&mut wip, v, out);
    let v = wip.un(FunctionInstructionTag::FnegFast, a0, b"fneg_fast");
    store(&mut wip, v, out);
    let v = wip.not(a1, b"not");
    store(&mut wip, v, out);
    let v = wip.neg(a1, b"neg");
    store(&mut wip, v, out);
    wip.ret_void();
    finish(wip);
    check("inst_unary", b);
}

#[test]
fn inst_icmp() {
    use IntegerCondition as C;
    let mut b = init("inst_icmp");
    let v4 = b.vector_type(TypeVectorKind::Normal, 4, Type::I16);
    let f = add_normal_fn(
        &mut b,
        Type::VOID,
        &[Type::I32, Type::I32, Type::PTR, v4, Type::PTR],
        "icmps",
    );
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let out = wip.arg(4);
    let (a0, a1, a2, a3) = (wip.arg(0), wip.arg(1), wip.arg(2), wip.arg(3));
    for cond in [
        C::Eq,
        C::Ne,
        C::Ugt,
        C::Uge,
        C::Ult,
        C::Ule,
        C::Sgt,
        C::Sge,
        C::Slt,
        C::Sle,
    ] {
        let c = wip.icmp(cond, a0, a1, b"c");
        store(&mut wip, c, out);
    }
    let null = wip.builder.null_value(Type::PTR);
    let c = wip.icmp(C::Eq, a2, null, b"is_null");
    store(&mut wip, c, out);
    let zero = wip.builder.zero_init_value(v4);
    let c = wip.icmp(C::Slt, a3, zero, b"neg_lanes");
    store(&mut wip, c, out);
    wip.ret_void();
    finish(wip);
    check("inst_icmp", b);
}

#[test]
fn inst_fcmp() {
    use FloatCondition as C;
    let mut b = init("inst_fcmp");
    let v2 = b.vector_type(TypeVectorKind::Normal, 2, Type::FLOAT);
    let f = add_normal_fn(
        &mut b,
        Type::VOID,
        &[Type::DOUBLE, Type::DOUBLE, v2, Type::PTR],
        "fcmps",
    );
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let out = wip.arg(3);
    let (a0, a1, a2) = (wip.arg(0), wip.arg(1), wip.arg(2));
    let conds = [
        C::Oeq,
        C::Ogt,
        C::Oge,
        C::Olt,
        C::Ole,
        C::One,
        C::Ord,
        C::Uno,
        C::Ueq,
        C::Ugt,
        C::Uge,
        C::Ult,
        C::Ule,
        C::Une,
    ];
    for cond in conds {
        let c = wip.fcmp(FastMathKind::Normal, cond, a0, a1, b"c");
        store(&mut wip, c, out);
    }
    for cond in conds {
        let c = wip.fcmp(FastMathKind::Fast, cond, a0, a1, b"cf");
        store(&mut wip, c, out);
    }
    let c = wip.fcmp(FastMathKind::Normal, C::Olt, a2, a2, b"vc");
    store(&mut wip, c, out);
    wip.ret_void();
    finish(wip);
    check("inst_fcmp", b);
}

#[test]
fn inst_fcmp_false_true() {
    let mut b = init("inst_fcmp_false_true");
    let v2 = b.vector_type(TypeVectorKind::Normal, 2, Type::FLOAT);
    let f = add_normal_fn(
        &mut b,
        Type::VOID,
        &[Type::DOUBLE, Type::DOUBLE, v2, Type::PTR],
        "fcmp_constant",
    );
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let out = wip.arg(3);
    let (a0, a1, a2) = (wip.arg(0), wip.arg(1), wip.arg(2));
    for cond in [FloatCondition::False, FloatCondition::True] {
        let c = wip.fcmp(FastMathKind::Normal, cond, a0, a1, b"c");
        store(&mut wip, c, out);
        let c = wip.fcmp(FastMathKind::Fast, cond, a0, a1, b"cf");
        store(&mut wip, c, out);
        let c = wip.fcmp(FastMathKind::Normal, cond, a2, a2, b"vc");
        store(&mut wip, c, out);
    }
    wip.ret_void();
    finish(wip);
    check("inst_fcmp_false_true", b);
}

#[test]
fn inst_freeze() {
    let mut b = init("inst_freeze");
    let v4 = b.vector_type(TypeVectorKind::Normal, 4, Type::I32);
    let s_ty = b.struct_type(TypeStructureKind::Normal, &[Type::I32, Type::DOUBLE]);
    let f = add_normal_fn(
        &mut b,
        Type::I32,
        &[Type::I32, Type::DOUBLE, Type::PTR, v4, s_ty],
        "freezes",
    );
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let out = wip.arg(2);
    let a0 = wip.arg(0);
    let i = wip.freeze(a0, b"i");
    for (arg, name) in [(1, "d"), (2, "p"), (3, "v"), (4, "s")] {
        let val = wip.arg(arg);
        let frozen = wip.freeze(val, name.as_bytes());
        store(&mut wip, frozen, out);
    }
    let undef = wip.builder.undef_value(Type::I32);
    let u = wip.freeze(undef, b"u");
    let sum = wip.bin(FunctionInstructionTag::Add, i, u, b"sum");
    wip.ret(sum);

    // Unreachable: `uses` (laid out first) freezes `later`'s value.
    let uses = wip.block(1, b"uses");
    let later = wip.block(1, b"later");
    wip.cursor = at(later);
    let one = wip.builder.int_value(Type::I32, 1);
    let y = wip.bin(FunctionInstructionTag::Add, a0, one, b"y");
    wip.br(uses);
    wip.cursor = at(uses);
    let fy = wip.freeze(y, b"fy");
    store(&mut wip, fy, out);
    wip.br(later);
    finish(wip);
    check("inst_freeze", b);
}

#[test]
fn inst_forward_ref_arith() {
    use FunctionInstructionTag as T;
    let mut b = init("inst_forward_ref_arith");
    let f = add_normal_fn(
        &mut b,
        Type::VOID,
        &[Type::I32, Type::DOUBLE, Type::I1],
        "arith",
    );
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    wip.ret_void();
    let uses = wip.block(0, b"uses");
    let defs = wip.block(0, b"defs");
    wip.cursor = at(defs);
    let (a0, a1, a2) = (wip.arg(0), wip.arg(1), wip.arg(2));
    let one = wip.builder.int_value(Type::I32, 1);
    let x = wip.bin(T::Add, a0, one, b"x");
    let one = wip.builder.double_value(1.0);
    let d = wip.bin(T::Fadd, a1, one, b"d");
    let zero = wip.builder.int_value(Type::I32, 0);
    let c = wip.icmp(IntegerCondition::Eq, a0, zero, b"c");
    wip.unreachable();
    wip.cursor = at(uses);
    let two = wip.builder.int_value(Type::I32, 2);
    wip.bin(T::Add, x, two, b"add");
    wip.bin(T::Sub, a0, x, b"rhs_only");
    let three = wip.builder.int_value(Type::I32, 3);
    wip.bin(T::UdivExact, x, three, b"exact");
    let four = wip.builder.int_value(Type::I32, 4);
    wip.bin(T::AddNuwNsw, x, four, b"nuw_nsw");
    let two = wip.builder.double_value(2.0);
    wip.bin(T::FmulFast, d, two, b"fast");
    wip.cast(T::Trunc, x, Type::I8, b"trunc");
    wip.cast(T::TruncNuw, x, Type::I8, b"trunc_nuw");
    wip.cast(T::Sitofp, x, Type::FLOAT, b"sitofp");
    let five = wip.builder.int_value(Type::I32, 5);
    wip.icmp(IntegerCondition::Slt, x, five, b"icmp");
    wip.icmp(IntegerCondition::Ne, a0, x, b"icmp_rhs_only");
    let zero = wip.builder.double_value(0.0);
    wip.fcmp(
        FastMathKind::Fast,
        FloatCondition::Olt,
        d,
        zero,
        b"fcmp_fast",
    );
    wip.un(T::Fneg, d, b"fneg");
    wip.un(T::FnegFast, d, b"fneg_fast");
    let zero = wip.builder.int_value(Type::I32, 0);
    wip.select(FastMathKind::Normal, c, x, zero, b"select");
    wip.select(FastMathKind::Normal, a2, a0, x, b"select_false_only");
    wip.select(FastMathKind::Fast, a2, d, a1, b"select_fast");
    wip.unreachable();
    finish(wip);
    check("inst_forward_ref_arith", b);
}

#[test]
fn inst_forward_ref_aggregate() {
    use ConstantGetElementPtrKind::{Inbounds, Normal};
    let mut b = init("inst_forward_ref_aggregate");
    let v4 = b.vector_type(TypeVectorKind::Normal, 4, Type::I32);
    let s_ty = b.struct_type(TypeStructureKind::Normal, &[Type::I32, Type::DOUBLE]);
    let f = add_normal_fn(
        &mut b,
        Type::VOID,
        &[v4, s_ty, Type::PTR, Type::I64],
        "aggregates",
    );
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    wip.ret_void();
    let uses = wip.block(0, b"uses");
    let defs = wip.block(0, b"defs");
    wip.cursor = at(defs);
    let (a0, a1, a2, a3) = (wip.arg(0), wip.arg(1), wip.arg(2), wip.arg(3));
    let v = wip.bin(FunctionInstructionTag::Add, a0, a0, b"v");
    let one = wip.builder.int_value(Type::I32, 1);
    let agg = wip.insert_value(a1, one, &[0], b"agg");
    let first = wip.extract_value(a1, &[0], b"first");
    let one = wip.builder.int_value(Type::I32, 1);
    let elem = wip.bin(FunctionInstructionTag::Add, first, one, b"elem");
    let one = wip.builder.int_value(Type::I64, 1);
    let idx = wip.bin(FunctionInstructionTag::Add, a3, one, b"idx");
    let eight = wip.builder.int_value(Type::I64, 8);
    let p = wip.gep(Normal, Type::I8, a2, &[eight], b"p");
    wip.unreachable();
    wip.cursor = at(uses);
    wip.extract_value(agg, &[1], b"extractvalue");
    wip.insert_value(agg, elem, &[0], b"insertvalue");
    wip.insert_value(a1, elem, &[0], b"insertvalue_elem");
    wip.extract_element(v, idx, b"extractelement");
    wip.extract_element(a0, idx, b"extractelement_index");
    wip.insert_element(v, elem, idx, b"insertelement");
    let zero = wip.builder.int_value(Type::I64, 0);
    wip.insert_element(a0, elem, zero, b"insertelement_elem");
    let lanes: Vec<Constant> = [0, 4, 1, 5]
        .into_iter()
        .map(|lane| wip.builder.int_const(Type::I32, lane))
        .collect();
    let mask = wip.builder.vector_value(v4, &lanes);
    wip.shuffle_vector(v, a0, mask, b"shufflevector");
    wip.shuffle_vector(a0, v, mask, b"shufflevector_rhs");
    wip.gep(Inbounds, Type::I32, p, &[idx], b"gep");
    let one = wip.builder.int_value(Type::I32, 1);
    wip.gep(Normal, s_ty, a2, &[idx, one], b"gep_index");
    wip.unreachable();
    finish(wip);
    check("inst_forward_ref_aggregate", b);
}

#[test]
fn inst_forward_ref_memory() {
    use AtomicOrdering as O;
    use MemoryAccessKind::{Normal, Volatile};
    use SyncScope::{Singlethread, System};
    let mut b = init("inst_forward_ref_memory");
    let f = add_normal_fn(&mut b, Type::VOID, &[Type::PTR, Type::I32], "memory");
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    wip.ret_void();
    let uses = wip.block(0, b"uses");
    let defs = wip.block(0, b"defs");
    wip.cursor = at(defs);
    let (a0, a1) = (wip.arg(0), wip.arg(1));
    let four = wip.builder.int_value(Type::I64, 4);
    let p = wip.gep(
        ConstantGetElementPtrKind::Normal,
        Type::I8,
        a0,
        &[four],
        b"p",
    );
    let one = wip.builder.int_value(Type::I32, 1);
    let v = wip.bin(FunctionInstructionTag::Add, a1, one, b"v");
    wip.unreachable();
    wip.cursor = at(uses);
    wip.load(Normal, Type::I32, p, Alignment::DEFAULT, b"load");
    wip.load_atomic(
        Volatile,
        Type::I32,
        p,
        Singlethread,
        O::Acquire,
        align(4),
        b"load_atomic",
    );
    store(&mut wip, v, a0);
    store(&mut wip, a1, p);
    wip.store_atomic(Normal, v, p, System, O::Release, align(4));
    use FunctionInstructionAtomicRmwOperation as Op;
    wip.atomicrmw(Normal, Op::Add, p, v, System, O::SeqCst, align(4), b"rmw");
    wip.atomicrmw(
        Normal,
        Op::Xchg,
        a0,
        v,
        System,
        O::Monotonic,
        align(4),
        b"rmw_val",
    );
    use FunctionInstructionCmpXchgKind::{Strong, Weak};
    wip.cmpxchg(
        Strong,
        Normal,
        p,
        v,
        v,
        System,
        O::SeqCst,
        O::SeqCst,
        align(4),
        b"cmpxchg",
    );
    wip.cmpxchg(
        Weak,
        Normal,
        a0,
        a1,
        v,
        System,
        O::Acquire,
        O::Monotonic,
        align(4),
        b"cmpxchg_new",
    );
    wip.alloca(
        FunctionInstructionAllocaKind::Normal,
        Type::I64,
        v,
        Alignment::DEFAULT,
        AddrSpace::DEFAULT,
        b"alloca",
    );
    wip.unreachable();
    finish(wip);
    check("inst_forward_ref_memory", b);
}

#[test]
fn inst_forward_ref_control() {
    use FunctionInstructionCallKind as K;
    use FunctionInstructionTag as T;
    let mut b = init("inst_forward_ref_control");
    let int_fn = b.fn_type(Type::I32, &[Type::I32], TypeFunctionKind::Normal);
    let float_fn = b.fn_type(Type::DOUBLE, &[Type::DOUBLE], TypeFunctionKind::Normal);
    let name = s(&mut b, "callee");
    let callee = b.add_function(int_fn, name, AddrSpace::DEFAULT);
    let name = s(&mut b, "fcallee");
    let fcallee = b.add_function(float_fn, name, AddrSpace::DEFAULT);
    let vararg_ty = b.fn_type(Type::I32, &[Type::PTR], TypeFunctionKind::Vararg);
    let name = s(&mut b, "printf");
    let printf = b.add_function(vararg_ty, name, AddrSpace::DEFAULT);

    let f = add_normal_fn(&mut b, Type::I32, &[Type::I32, Type::PTR], "calls");
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let (a0, a1) = (wip.arg(0), wip.arg(1));
    wip.ret(a0);
    let uses = wip.block(1, b"uses");
    let defs = wip.block(0, b"defs");
    wip.cursor = at(defs);
    let one = wip.builder.int_value(Type::I32, 1);
    let x = wip.bin(T::Add, a0, one, b"x");
    let fp = wip.load(
        MemoryAccessKind::Normal,
        Type::PTR,
        a1,
        Alignment::DEFAULT,
        b"fp",
    );
    let d = wip.cast(T::Sitofp, a0, Type::DOUBLE, b"d");
    let list = wip.alloca(
        FunctionInstructionAllocaKind::Normal,
        Type::PTR,
        Value::NONE,
        Alignment::DEFAULT,
        AddrSpace::DEFAULT,
        b"list",
    );
    wip.br(uses);
    wip.cursor = at(uses);
    let ccc = CallConv::CCC;
    let none = FunctionAttributes::NONE;
    let callee_val = callee.to_value(wip.builder);
    wip.call(K::Normal, ccc, none, int_fn, callee_val, &[x], b"fixed_arg");
    wip.call(K::Normal, ccc, none, int_fn, fp, &[a0], b"callee");
    wip.call(K::TailFast, ccc, none, float_fn, fp, &[d], b"callee_fast");
    let fcallee_val = fcallee.to_value(wip.builder);
    wip.call(
        K::Fast,
        ccc,
        none,
        float_fn,
        fcallee_val,
        &[d],
        b"fixed_arg_fast",
    );
    let printf_val = printf.to_value(wip.builder);
    wip.call(
        K::Normal,
        ccc,
        none,
        vararg_ty,
        printf_val,
        &[a1, x, d],
        b"varargs",
    );
    wip.va_arg(list, Type::I32, b"va_arg");
    wip.ret(x);
    finish(wip);

    let g = add_normal_fn(&mut b, Type::VOID, &[Type::I32, Type::I1], "terminators");
    let mut wip_g = wip_init(&mut b, g);
    wip_g.cursor = at(wip_g.block(0, b"entry"));
    wip_g.ret_void();
    let cond_br = wip_g.block(0, b"cond_br");
    let switch_block = wip_g.block(1, b"switch");
    let indirect = wip_g.block(2, b"indirect");
    let defs_g = wip_g.block(2, b"defs");
    wip_g.cursor = at(defs_g);
    let (g0, g1) = (wip_g.arg(0), wip_g.arg(1));
    let one = wip_g.builder.int_value(Type::I32, 1);
    let y = wip_g.bin(T::Add, g0, one, b"y");
    let zero = wip_g.builder.int_value(Type::I32, 0);
    let c = wip_g.icmp(IntegerCondition::Eq, y, zero, b"c");
    let target = wip_g.builder.block_addr_value(g, WipFunctionBlockIndex(4));
    let null = wip_g.builder.null_value(Type::PTR);
    let addr = wip_g.select(FastMathKind::Normal, g1, target, null, b"addr");
    wip_g.ret_void();
    wip_g.cursor = at(cond_br);
    wip_g.br_cond(c, switch_block, indirect, WipFunctionBrCondWeights::None);
    wip_g.cursor = at(switch_block);
    let mut sw = wip_g.switch(y, indirect, 1, FunctionInstructionBrCondWeights::NONE);
    let case = wip_g.builder.int_const(Type::I32, 0);
    sw.add_case(case, defs_g, &mut wip_g);
    sw.finish(&mut wip_g);
    wip_g.cursor = at(indirect);
    wip_g.indirectbr(addr, &[defs_g]);
    finish(wip_g);

    let h = add_normal_fn(&mut b, Type::I32, &[Type::I32, Type::PTR], "same_block");
    let mut wip_h = wip_init(&mut b, h);
    wip_h.cursor = at(wip_h.block(0, b"entry"));
    let (h0, h1) = (wip_h.arg(0), wip_h.arg(1));
    wip_h.ret(h0);
    wip_h.cursor = at(wip_h.block(0, b"backwards"));
    let one = wip_h.builder.int_value(Type::I32, 1);
    let z = wip_h.bin(T::Add, h0, one, b"z");
    wip_h.ret(z);
    wip_h.cursor.instruction = 0;
    let two = wip_h.builder.int_value(Type::I32, 2);
    wip_h.bin(T::Mul, z, two, b"before");
    store(&mut wip_h, z, h1);
    finish(wip_h);
    check("inst_forward_ref_control", b);
}

#[test]
fn inst_cast() {
    use FunctionInstructionTag as T;
    let mut b = init("inst_cast");
    let f = add_normal_fn(
        &mut b,
        Type::VOID,
        &[Type::I32, Type::DOUBLE, Type::PTR, Type::PTR],
        "casts",
    );
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let i = wip.arg(0);
    let d = wip.arg(1);
    let p = wip.arg(2);
    let out = wip.arg(3);
    for (tag, val, ty, name) in [
        (T::Trunc, i, Type::I8, "trunc"),
        (T::TruncNuw, i, Type::I8, "trunc_nuw"),
        (T::TruncNsw, i, Type::I8, "trunc_nsw"),
        (T::TruncNuwNsw, i, Type::I8, "trunc_nuw_nsw"),
        (T::Zext, i, Type::I64, "zext"),
        (T::Sext, i, Type::I64, "sext"),
        (T::Fptrunc, d, Type::FLOAT, "fptrunc"),
        (T::Fpext, d, Type::FP128, "fpext"),
        (T::Fptoui, d, Type::I32, "fptoui"),
        (T::Fptosi, d, Type::I32, "fptosi"),
        (T::Uitofp, i, Type::FLOAT, "uitofp"),
        (T::Sitofp, i, Type::FLOAT, "sitofp"),
        (T::Ptrtoint, p, Type::I64, "ptrtoint"),
        (T::Inttoptr, i, Type::PTR, "inttoptr"),
        (T::Bitcast, d, Type::I64, "bitcast"),
    ] {
        let v = wip.cast(tag, val, ty, name.as_bytes());
        store(&mut wip, v, out);
    }
    let ptr1 = wip.builder.ptr_type(AddrSpace(1));
    let v = wip.cast(T::Addrspacecast, p, ptr1, b"addrspacecast");
    store(&mut wip, v, out);
    let v = wip.cast(T::Bitcast, i, Type::I32, b"bitcast_same");
    store(&mut wip, v, out);
    wip.ret_void();
    finish(wip);
    check("inst_cast", b);
}

#[test]
fn inst_conv() {
    use ConstantCastSignedness::{Signed, Unneeded, Unsigned};
    let mut b = init("inst_conv");
    let f = add_normal_fn(
        &mut b,
        Type::VOID,
        &[Type::I32, Type::FLOAT, Type::PTR, Type::PTR],
        "convs",
    );
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let i = wip.arg(0);
    let fl = wip.arg(1);
    let p = wip.arg(2);
    let out = wip.arg(3);
    for (val_signedness, val, ty_signedness, ty, name) in [
        (Unsigned, i, Unneeded, Type::I64, "zext"),
        (Signed, i, Unneeded, Type::I64, "sext"),
        (Unneeded, i, Unneeded, Type::I8, "trunc"),
        (Unsigned, i, Unsigned, Type::I8, "trunc_nuw"),
        (Signed, i, Signed, Type::I8, "trunc_nsw"),
        (Unsigned, i, Signed, Type::I8, "trunc_nuw_nsw"),
        (Unneeded, i, Signed, Type::I8, "trunc_nsw_unneeded"),
        (Unsigned, i, Unneeded, Type::DOUBLE, "uitofp"),
        (Signed, i, Unneeded, Type::DOUBLE, "sitofp"),
        (Unneeded, fl, Unsigned, Type::I16, "fptoui"),
        (Unneeded, fl, Signed, Type::I16, "fptosi"),
        (Unneeded, fl, Unneeded, Type::DOUBLE, "fpext"),
        (Unneeded, fl, Unneeded, Type::HALF, "fptrunc"),
        (Unneeded, p, Unneeded, Type::I64, "ptrtoint"),
        (Unneeded, i, Unneeded, Type::PTR, "inttoptr"),
    ] {
        let v = wip.conv(val_signedness, val, ty_signedness, ty, name.as_bytes());
        store(&mut wip, v, out);
    }
    let ptr3 = wip.builder.ptr_type(AddrSpace(3));
    let v = wip.conv(Unneeded, p, Unneeded, ptr3, b"addrspacecast");
    store(&mut wip, v, out);
    let v = wip.conv(Signed, i, Signed, Type::I32, b"same");
    store(&mut wip, v, out);
    wip.ret_void();
    finish(wip);
    check("inst_conv", b);
}

#[test]
fn inst_alloca() {
    use FunctionInstructionAllocaKind::{Inalloca, Normal};
    let mut b = init("inst_alloca");
    let callee = add_normal_fn(&mut b, Type::VOID, &[Type::PTR], "takes_inalloca");
    let mut callee_attrs = [b.attr(Attribute::Inalloca(Type::I64))];
    let callee_attrs = b.attrs(&mut callee_attrs);
    let attributes = b.fn_attrs(&[Attributes::NONE, Attributes::NONE, callee_attrs]);
    callee.set_attributes(attributes, &mut b);
    let f = add_normal_fn(&mut b, Type::VOID, &[Type::I32], "allocas");
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let default = AddrSpace::DEFAULT;
    let plain = wip.alloca(
        Normal,
        Type::I32,
        Value::NONE,
        Alignment::DEFAULT,
        default,
        b"plain",
    );
    let aligned = wip.alloca(
        Normal,
        Type::I64,
        Value::NONE,
        align(32),
        default,
        b"aligned",
    );
    let sixteen = wip.builder.int_value(Type::I32, 16);
    let counted = wip.alloca(Normal, Type::I8, sixteen, align(1), default, b"counted");
    let a0 = wip.arg(0);
    let dynamic = wip.alloca(
        Normal,
        Type::DOUBLE,
        a0,
        Alignment::DEFAULT,
        default,
        b"dynamic",
    );
    let in_alloca = wip.alloca(Inalloca, Type::I64, Value::NONE, align(8), default, b"args");
    let v = wip.builder.int_value(Type::I32, 0);
    store(&mut wip, v, plain);
    let v = wip.builder.int_value(Type::I64, 0);
    store(&mut wip, v, aligned);
    let v = wip.builder.int_value(Type::I8, 0);
    store(&mut wip, v, counted);
    let v = wip.builder.double_value(0.0);
    store(&mut wip, v, dynamic);
    let attributes = callee.ptr_const(wip.builder).attributes;
    let ty = callee.type_of(wip.builder);
    let callee_val = callee.to_value(wip.builder);
    wip.call(
        FunctionInstructionCallKind::Normal,
        CallConv::CCC,
        attributes,
        ty,
        callee_val,
        &[in_alloca],
        b"",
    );
    wip.ret_void();
    finish(wip);
    check("inst_alloca", b);
}

#[test]
fn inst_load_store() {
    use MemoryAccessKind::{Normal, Volatile};
    let mut b = init("inst_load_store");
    let f = add_normal_fn(&mut b, Type::VOID, &[Type::PTR, Type::PTR], "memory");
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let src = wip.arg(0);
    let dst = wip.arg(1);
    let a = wip.load(Normal, Type::I32, src, Alignment::DEFAULT, b"a");
    let v = wip.load(Volatile, Type::I64, src, align(8), b"v");
    let s_ty = wip
        .builder
        .struct_type(TypeStructureKind::Normal, &[Type::I8, Type::DOUBLE]);
    let s = wip.load(Normal, s_ty, src, align(16), b"s");
    wip.store(Normal, a, dst, Alignment::DEFAULT);
    wip.store(Volatile, v, dst, align(8));
    wip.store(Normal, s, dst, align(1));
    wip.ret_void();
    finish(wip);
    check("inst_load_store", b);
}

#[test]
fn inst_atomic_load_store() {
    use AtomicOrdering as O;
    use MemoryAccessKind::{Normal, Volatile};
    use SyncScope::{Singlethread, System};
    let mut b = init("inst_atomic_load_store");
    let f = add_normal_fn(&mut b, Type::VOID, &[Type::PTR], "atomics");
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let p = wip.arg(0);
    for ordering in [O::Unordered, O::Monotonic, O::Acquire, O::SeqCst] {
        wip.load_atomic(Normal, Type::I32, p, System, ordering, align(4), b"l");
        wip.load_atomic(
            Normal,
            Type::I32,
            p,
            Singlethread,
            ordering,
            align(4),
            b"ls",
        );
    }
    wip.load_atomic(Volatile, Type::I64, p, System, O::SeqCst, align(8), b"lv");
    wip.load_atomic(
        Normal,
        Type::I32,
        p,
        System,
        O::None,
        align(4),
        b"not_atomic",
    );
    for ordering in [O::Unordered, O::Monotonic, O::Release, O::SeqCst] {
        let v = wip.builder.int_value(Type::I32, 1);
        wip.store_atomic(Normal, v, p, System, ordering, align(4));
        let v = wip.builder.int_value(Type::I32, 2);
        wip.store_atomic(Normal, v, p, Singlethread, ordering, align(4));
    }
    let v = wip.builder.int_value(Type::I64, 3);
    wip.store_atomic(Volatile, v, p, System, O::Release, align(8));
    let v = wip.builder.int_value(Type::I32, 4);
    wip.store_atomic(Normal, v, p, System, O::None, align(4));
    wip.ret_void();
    finish(wip);
    check("inst_atomic_load_store", b);
}

#[test]
fn inst_fence() {
    use AtomicOrdering as O;
    let mut b = init("inst_fence");
    let f = add_normal_fn(&mut b, Type::VOID, &[], "fences");
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    for ordering in [O::Acquire, O::Release, O::AcqRel, O::SeqCst] {
        wip.fence(SyncScope::System, ordering);
        wip.fence(SyncScope::Singlethread, ordering);
    }
    wip.ret_void();
    finish(wip);
    check("inst_fence", b);
}

#[test]
fn inst_cmpxchg() {
    use AtomicOrdering as O;
    use FunctionInstructionCmpXchgKind::{Strong, Weak};
    use MemoryAccessKind::{Normal, Volatile};
    use SyncScope::{Singlethread, System};
    let mut b = init("inst_cmpxchg");
    let f = add_normal_fn(&mut b, Type::I1, &[Type::PTR, Type::I32, Type::I32], "cas");
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let p = wip.arg(0);
    let cmp = wip.arg(1);
    let new = wip.arg(2);
    for success in [O::Monotonic, O::Acquire, O::Release, O::AcqRel, O::SeqCst] {
        for failure in [O::Monotonic, O::Acquire, O::SeqCst] {
            wip.cmpxchg(
                Strong,
                Normal,
                p,
                cmp,
                new,
                System,
                success,
                failure,
                align(4),
                b"cx",
            );
        }
    }
    wip.cmpxchg(
        Weak,
        Normal,
        p,
        cmp,
        new,
        System,
        O::SeqCst,
        O::Monotonic,
        align(4),
        b"weak",
    );
    wip.cmpxchg(
        Strong,
        Volatile,
        p,
        cmp,
        new,
        Singlethread,
        O::Acquire,
        O::Acquire,
        align(8),
        b"vol",
    );
    let null = wip.builder.null_value(Type::PTR);
    let pair = wip.cmpxchg(
        Weak,
        Volatile,
        p,
        null,
        p,
        Singlethread,
        O::AcqRel,
        O::Monotonic,
        align(8),
        b"ptr_cas",
    );
    wip.extract_value(pair, &[0], b"old");
    let ok = wip.extract_value(pair, &[1], b"ok");
    wip.ret(ok);
    finish(wip);
    check("inst_cmpxchg", b);
}

#[test]
fn inst_atomicrmw() {
    use AtomicOrdering as O;
    use FunctionInstructionAtomicRmwOperation as Op;
    use MemoryAccessKind::{Normal, Volatile};
    use SyncScope::{Singlethread, System};
    let mut b = init("inst_atomicrmw");
    let f = add_normal_fn(
        &mut b,
        Type::VOID,
        &[Type::PTR, Type::I32, Type::FLOAT],
        "rmw",
    );
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let p = wip.arg(0);
    let (a1, a2) = (wip.arg(1), wip.arg(2));
    for op in [
        Op::Xchg,
        Op::Add,
        Op::Sub,
        Op::And,
        Op::Nand,
        Op::Or,
        Op::Xor,
        Op::Max,
        Op::Min,
        Op::Umax,
        Op::Umin,
    ] {
        wip.atomicrmw(Normal, op, p, a1, System, O::SeqCst, align(4), b"i");
    }
    for op in [Op::Xchg, Op::Fadd, Op::Fsub, Op::Fmax, Op::Fmin] {
        wip.atomicrmw(Normal, op, p, a2, System, O::Monotonic, align(4), b"f");
    }
    for ordering in [O::Monotonic, O::Acquire, O::Release, O::AcqRel, O::SeqCst] {
        wip.atomicrmw(
            Normal,
            Op::Add,
            p,
            a1,
            Singlethread,
            ordering,
            align(4),
            b"o",
        );
    }
    let null = wip.builder.null_value(Type::PTR);
    wip.atomicrmw(
        Volatile,
        Op::Xchg,
        p,
        null,
        System,
        O::AcqRel,
        align(8),
        b"vol",
    );
    wip.ret_void();
    finish(wip);
    check("inst_atomicrmw", b);
}

#[test]
fn inst_gep() {
    use ConstantGetElementPtrKind::{Inbounds, Normal};
    let mut b = init("inst_gep");
    let arr = b.array_type(4, Type::I32);
    let s_ty = b.struct_type(TypeStructureKind::Normal, &[Type::I8, Type::I64, arr]);
    let v2 = b.vector_type(TypeVectorKind::Normal, 2, Type::I64);
    let f = add_normal_fn(
        &mut b,
        Type::VOID,
        &[Type::PTR, Type::I64, v2, Type::PTR],
        "geps",
    );
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let base = wip.arg(0);
    let out = wip.arg(3);
    let (a1, a2) = (wip.arg(1), wip.arg(2));
    let v = wip.gep(Normal, Type::I8, base, &[a1], b"byte");
    store(&mut wip, v, out);
    let zero = wip.builder.int_value(Type::I64, 0);
    let two = wip.builder.int_value(Type::I32, 2);
    let v = wip.gep(Inbounds, s_ty, base, &[zero, two, a1], b"elem");
    store(&mut wip, v, out);
    let v = wip.gep_struct(s_ty, base, 1, b"field");
    store(&mut wip, v, out);
    let v = wip.gep(Inbounds, Type::I32, base, &[a2], b"lanes");
    store(&mut wip, v, out);
    let v = wip.gep(Normal, Type::I8, base, &[], b"no_indices");
    store(&mut wip, v, out);
    wip.ret_void();
    finish(wip);
    check("inst_gep", b);
}

#[test]
fn inst_aggregate() {
    let mut b = init("inst_aggregate");
    let inner = b.struct_type(TypeStructureKind::Normal, &[Type::I32, Type::I8]);
    let arr = b.array_type(2, Type::DOUBLE);
    let outer = b.struct_type(TypeStructureKind::Normal, &[inner, arr]);
    let f = add_normal_fn(
        &mut b,
        outer,
        &[outer, Type::I32, Type::DOUBLE],
        "aggregates",
    );
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let (a0, a1, a2) = (wip.arg(0), wip.arg(1), wip.arg(2));
    let nested = wip.extract_value(a0, &[0, 1], b"nested");
    let arr_elem = wip.extract_value(a0, &[1, 0], b"arr_elem");
    let updated = wip.insert_value(a0, a1, &[0, 0], b"updated");
    let updated2 = wip.insert_value(updated, arr_elem, &[1, 1], b"updated2");
    let built_inner = wip.build_aggregate(inner, &[a1, nested], b"built_inner");
    let arr = wip.builder.array_type(2, Type::DOUBLE);
    let built_array = wip.build_aggregate(arr, &[a2, arr_elem], b"built_array");
    let built = wip.build_aggregate(outer, &[built_inner, built_array], b"built");
    let one = wip.builder.int_value(Type::I32, 1);
    let two = wip.builder.int_value(Type::I8, 2);
    wip.build_aggregate(inner, &[one, two], b"all_const");
    let first = wip.extract_value(built, &[0], b"first");
    let merged = wip.insert_value(updated2, first, &[0], b"merged");
    wip.ret(merged);
    finish(wip);
    check("inst_aggregate", b);
}

#[test]
fn inst_phi() {
    use FunctionInstructionTag as T;
    let mut b = init("inst_phi");
    let f = add_normal_fn(
        &mut b,
        Type::DOUBLE,
        &[Type::I1, Type::I32, Type::DOUBLE],
        "phis",
    );
    let mut wip = wip_init(&mut b, f);
    let entry = wip.block(0, b"entry");
    let then = wip.block(1, b"then");
    let join = wip.block(2, b"join");
    wip.cursor = at(entry);
    let (a0, a1, a2) = (wip.arg(0), wip.arg(1), wip.arg(2));
    wip.br_cond(a0, then, join, WipFunctionBrCondWeights::None);
    wip.cursor = at(then);
    let doubled = wip.bin(T::Fadd, a2, a2, b"doubled");
    let one = wip.builder.int_value(Type::I32, 1);
    let plus_one = wip.bin(T::Add, a1, one, b"plus_one");
    wip.br(join);
    wip.cursor = at(join);
    let int_phi = wip.phi(Type::I32, b"int_phi");
    let zero = wip.builder.int_value(Type::I32, 0);
    int_phi.finish(&[zero, plus_one], &[entry, then], &mut wip);
    let float_phi = wip.phi(Type::DOUBLE, b"float_phi");
    float_phi.finish(&[a2, doubled], &[entry, then], &mut wip);
    let as_float = wip.cast(T::Sitofp, int_phi.to_value(), Type::DOUBLE, b"as_float");
    let sum = wip.bin(T::FaddFast, float_phi.to_value(), as_float, b"sum");
    wip.ret(sum);
    finish(wip);
    check("inst_phi", b);
}

#[test]
fn inst_phi_fast() {
    let mut b = init("inst_phi_fast");
    let f = add_normal_fn(&mut b, Type::DOUBLE, &[Type::I1, Type::DOUBLE], "fast_phi");
    let mut wip = wip_init(&mut b, f);
    let entry = wip.block(0, b"entry");
    let then = wip.block(1, b"then");
    let join = wip.block(2, b"join");
    wip.cursor = at(entry);
    let (a0, a1) = (wip.arg(0), wip.arg(1));
    wip.br_cond(a0, then, join, WipFunctionBrCondWeights::None);
    wip.cursor = at(then);
    let doubled = wip.bin(FunctionInstructionTag::FaddFast, a1, a1, b"doubled");
    wip.br(join);
    wip.cursor = at(join);
    let merged = wip.phi_fast(Type::DOUBLE, b"merged");
    merged.finish(&[a1, doubled], &[entry, then], &mut wip);
    wip.ret(merged.to_value());
    finish(wip);
    check("inst_phi_fast", b);
}

#[test]
fn inst_phi_repeated_struct() {
    let mut b = init("inst_phi_repeated_struct");
    let inner = b.struct_type(TypeStructureKind::Normal, &[Type::I8]);
    let pair = b.struct_type(TypeStructureKind::Normal, &[inner, inner]);
    let f = add_normal_fn(&mut b, pair, &[Type::I1, pair], "pick_pair");
    let mut wip = wip_init(&mut b, f);
    let entry = wip.block(0, b"entry");
    let swap = wip.block(1, b"swap");
    let join = wip.block(2, b"join");
    let loop_ = wip.block(1, b"loop");
    let exit = wip.block(1, b"exit");
    wip.cursor = at(entry);
    let (a0, a1) = (wip.arg(0), wip.arg(1));
    wip.br_cond(a0, swap, join, WipFunctionBrCondWeights::None);
    wip.cursor = at(swap);
    let first = wip.extract_value(a1, &[0], b"first");
    let second = wip.extract_value(a1, &[1], b"second");
    let half = wip.insert_value(a1, second, &[0], b"half");
    let swapped = wip.insert_value(half, first, &[1], b"swapped");
    wip.br(join);
    wip.cursor = at(join);
    let merged = wip.phi(pair, b"merged");
    merged.finish(&[a1, swapped], &[entry, swap], &mut wip);
    wip.br(loop_);
    wip.cursor = at(loop_);
    let current = wip.open_phi(pair, b"current");
    wip.br_cond(a0, loop_, exit, WipFunctionBrCondWeights::None);
    current.finish_open(
        &[merged.to_value(), current.to_value()],
        &[join, loop_],
        &mut wip,
    );
    wip.cursor = at(exit);
    wip.ret(current.to_value());
    finish(wip);
    check("inst_phi_repeated_struct", b);
}

#[test]
fn inst_select() {
    use FastMathKind::{Fast, Normal};
    let mut b = init("inst_select");
    let v2 = b.vector_type(TypeVectorKind::Normal, 2, Type::I1);
    let vf = b.vector_type(TypeVectorKind::Normal, 2, Type::FLOAT);
    let f = add_normal_fn(
        &mut b,
        Type::VOID,
        &[Type::I1, v2, Type::I32, Type::FLOAT, vf, Type::PTR],
        "selects",
    );
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let out = wip.arg(5);
    let (a0, a1, a2, a3, a4) = (wip.arg(0), wip.arg(1), wip.arg(2), wip.arg(3), wip.arg(4));
    let zero = wip.builder.int_value(Type::I32, 0);
    let v = wip.select(Normal, a0, a2, zero, b"s");
    store(&mut wip, v, out);
    let zero = wip.builder.float_value(0.0);
    let v = wip.select(Fast, a0, a3, zero, b"sf");
    store(&mut wip, v, out);
    let zero = wip.builder.zero_init_value(vf);
    let v = wip.select(Normal, a1, a4, zero, b"sv");
    store(&mut wip, v, out);
    let v = wip.select(Fast, a1, a4, a4, b"svf");
    store(&mut wip, v, out);
    wip.ret_void();
    finish(wip);
    check("inst_select", b);
}

#[test]
fn inst_call() {
    use FunctionInstructionCallKind as K;
    use FunctionInstructionTag as T;
    let mut b = init("inst_call");
    let int_fn = b.fn_type(Type::I32, &[Type::I32], TypeFunctionKind::Normal);
    let float_fn = b.fn_type(Type::DOUBLE, &[Type::DOUBLE], TypeFunctionKind::Normal);
    let name = s(&mut b, "callee");
    let callee = b.add_function(int_fn, name, AddrSpace::DEFAULT);
    let name = s(&mut b, "fcallee");
    let fcallee = b.add_function(float_fn, name, AddrSpace::DEFAULT);
    let name = s(&mut b, "fast_callee");
    let fast_cc = b.add_function(int_fn, name, AddrSpace::DEFAULT);
    fast_cc.set_call_conv(CallConv::FASTCC, &mut b);
    let vararg_ty = b.fn_type(Type::I32, &[Type::PTR], TypeFunctionKind::Vararg);
    let name = s(&mut b, "printf");
    let printf = b.add_function(vararg_ty, name, AddrSpace::DEFAULT);
    let void_fn = add_normal_fn(&mut b, Type::VOID, &[], "side_effect");

    let name = s(&mut b, "calls");
    let f = b.add_function(int_fn, name, AddrSpace::DEFAULT);
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let x = wip.arg(0);
    let ccc = CallConv::CCC;
    let none = FunctionAttributes::NONE;
    let callee_val = callee.to_value(wip.builder);
    let r1 = wip.call(K::Normal, ccc, none, int_fn, callee_val, &[x], b"normal");
    let r2 = wip.call(K::Tail, ccc, none, int_fn, callee_val, &[r1], b"tail");
    let r3 = wip.call(K::Notail, ccc, none, int_fn, callee_val, &[r2], b"notail");
    let d = wip.cast(T::Sitofp, r3, Type::DOUBLE, b"d");
    let fcallee_val = fcallee.to_value(wip.builder);
    let d1 = wip.call(K::Fast, ccc, none, float_fn, fcallee_val, &[d], b"fast");
    let d2 = wip.call(
        K::TailFast,
        ccc,
        none,
        float_fn,
        fcallee_val,
        &[d1],
        b"tail_fast",
    );
    let d3 = wip.call(
        K::NotailFast,
        ccc,
        none,
        float_fn,
        fcallee_val,
        &[d2],
        b"notail_fast",
    );
    let back = wip.cast(T::Fptosi, d3, Type::I32, b"back");
    let fast_cc_val = fast_cc.to_value(wip.builder);
    let r4 = wip.call(
        K::Normal,
        CallConv::FASTCC,
        none,
        int_fn,
        fast_cc_val,
        &[back],
        b"fastcc",
    );
    let name = s(wip.builder, "fmt");
    let fmt_ty = wip.builder.array_type(4, Type::I8);
    let fmt = wip.builder.add_variable(name, fmt_ty, AddrSpace::DEFAULT);
    let text = wip.builder.string(b"%d\n\0");
    let init = wip.builder.string_const(text);
    fmt.set_initializer(init, wip.builder);
    fmt.set_mutability(Mutability::Constant, wip.builder);
    fmt.ptr_const(wip.builder)
        .global
        .set_linkage(Linkage::Private, wip.builder);
    let printf_val = printf.to_value(wip.builder);
    let fmt_val = fmt.to_value(wip.builder);
    wip.call(
        K::Normal,
        ccc,
        none,
        vararg_ty,
        printf_val,
        &[fmt_val, r4, d3],
        b"printed",
    );
    let void_ty = wip
        .builder
        .fn_type(Type::VOID, &[], TypeFunctionKind::Normal);
    let void_val = void_fn.to_value(wip.builder);
    wip.call(
        K::Normal,
        ccc,
        none,
        void_ty,
        void_val,
        &[],
        b"ignored_name",
    );
    let callee_val = callee.to_value(wip.builder);
    let r5 = wip.call(
        K::Musttail,
        ccc,
        none,
        int_fn,
        callee_val,
        &[r4],
        b"musttail",
    );
    wip.ret(r5);
    finish(wip);

    let name = s(&mut b, "musttail_fast_caller");
    let g = b.add_function(float_fn, name, AddrSpace::DEFAULT);
    let mut wip_g = wip_init(&mut b, g);
    wip_g.cursor = at(wip_g.block(0, b"entry"));
    let fcallee_val = fcallee.to_value(wip_g.builder);
    let a0 = wip_g.arg(0);
    let m = wip_g.call(
        K::MusttailFast,
        ccc,
        none,
        float_fn,
        fcallee_val,
        &[a0],
        b"m",
    );
    wip_g.ret(m);
    finish(wip_g);
    check("inst_call", b);
}

#[test]
fn inst_va_arg() {
    let mut b = init("inst_va_arg");
    let f = add_fn(
        &mut b,
        Type::I32,
        &[Type::I32],
        TypeFunctionKind::Vararg,
        "sum_varargs",
    );
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let va_list_ty = wip.builder.struct_type(
        TypeStructureKind::Normal,
        &[Type::I32, Type::I32, Type::PTR, Type::PTR],
    );
    let list_ty = wip.builder.array_type(1, va_list_ty);
    let list = wip.alloca(
        FunctionInstructionAllocaKind::Normal,
        list_ty,
        Value::NONE,
        align(16),
        AddrSpace::DEFAULT,
        b"list",
    );
    let none = FunctionAttributes::NONE;
    wip.call_intrinsic(
        FastMathKind::Normal,
        none,
        Intrinsic::VaStart,
        &[Type::PTR],
        &[list],
        b"",
    );
    let first = wip.va_arg(list, Type::I32, b"first");
    let second = wip.va_arg(list, Type::DOUBLE, b"second");
    let as_int = wip.cast(FunctionInstructionTag::Fptosi, second, Type::I32, b"as_int");
    let sum = wip.bin(FunctionInstructionTag::Add, first, as_int, b"sum");
    wip.call_intrinsic(
        FastMathKind::Normal,
        none,
        Intrinsic::VaEnd,
        &[Type::PTR],
        &[list],
        b"",
    );
    wip.ret(sum);
    finish(wip);
    check("inst_va_arg", b);
}

#[test]
fn inst_unnamed_values() {
    use FunctionInstructionTag as T;
    let mut b = init("inst_unnamed_values");
    let f = add_normal_fn(&mut b, Type::I32, &[Type::I32, Type::I32], "numbered");
    let mut wip = wip_init(&mut b, f);
    let entry = wip.block(0, b"entry");
    let next = wip.block(1, b"next");
    wip.cursor = at(entry);
    let (a0, a1) = (wip.arg(0), wip.arg(1));
    let a = wip.bin(T::Add, a0, a1, b"");
    let named = wip.bin(T::Mul, a, a, b"named");
    wip.br(next);
    wip.cursor = at(next);
    let c = wip.bin(T::Sub, named, a0, b"");
    wip.ret(c);
    finish(wip);
    check("inst_unnamed_values", b);
}

#[test]
fn inst_unnamed_blocks() {
    use FunctionInstructionTag as T;
    let mut b = init("inst_unnamed_blocks");
    let f = add_normal_fn(&mut b, Type::I32, &[Type::I1, Type::I32], "unnamed_blocks");
    let mut wip = wip_init(&mut b, f);
    let entry = wip.block(0, b"entry");
    let unnamed_then = wip.block(1, b"");
    let named_else = wip.block(1, b"else");
    let unnamed_join = wip.block(2, b"");
    wip.cursor = at(entry);
    let (a0, a1) = (wip.arg(0), wip.arg(1));
    wip.br_cond(a0, unnamed_then, named_else, WipFunctionBrCondWeights::None);
    wip.cursor = at(unnamed_then);
    let doubled = wip.bin(T::Add, a1, a1, b"");
    wip.br(unnamed_join);
    wip.cursor = at(named_else);
    let zero = wip.builder.int_value(Type::I32, 0);
    let negated = wip.bin(T::Sub, zero, a1, b"negated");
    wip.br(unnamed_join);
    wip.cursor = at(unnamed_join);
    let merged = wip.phi(Type::I32, b"");
    merged.finish(&[doubled, negated], &[unnamed_then, named_else], &mut wip);
    wip.ret(merged.to_value());
    finish(wip);
    check("inst_unnamed_blocks", b);
}

#[test]
fn inst_value_names() {
    use FunctionInstructionTag as T;
    let mut b = init("inst_value_names");
    let f = add_normal_fn(
        &mut b,
        Type::I32,
        &[Type::I32, Type::I32, Type::I32],
        "value_names",
    );
    let mut wip = wip_init(&mut b, f);
    wip.names[0] = wip.builder.string(b"lhs");
    wip.names[1] = wip.builder.string(b"needs quoting");
    let entry = wip.block(0, b"entry");
    let exit = wip.block(1, b"x");
    wip.cursor = at(entry);
    let (a0, a1, a2) = (wip.arg(0), wip.arg(1), wip.arg(2));
    let x = wip.bin(T::Add, a0, a1, b"x");
    let x_again = wip.bin(T::Mul, x, x, b"x");
    let unnamed = wip.bin(T::Sub, x_again, a2, b"");
    let quoted = wip.bin(T::Xor, unnamed, x, b"with \"quotes\" and space");
    let non_ascii = wip.bin(T::And, quoted, a0, b"caf\xc3\xa9");
    wip.br(exit);
    wip.cursor = at(exit);
    wip.ret(non_ascii);
    finish(wip);
    check("inst_value_names", b);
}

// intrinsics.zig

/// `getIntrinsic` overloads of `intrinsics_declare_all`, in Zig's order.
fn declare_all_intrinsics(b: &mut Builder) {
    let v4i32 = b.vector_type(TypeVectorKind::Normal, 4, Type::I32);
    let v4f32 = b.vector_type(TypeVectorKind::Normal, 4, Type::FLOAT);
    let v8i32 = b.vector_type(TypeVectorKind::Normal, 8, Type::I32);
    let v2i32 = b.vector_type(TypeVectorKind::Normal, 2, Type::I32);
    let calls: &[(Intrinsic, &[Type])] = &[
        (Intrinsic::VaStart, &[Type::PTR]),
        (Intrinsic::VaEnd, &[Type::PTR]),
        (Intrinsic::VaCopy, &[Type::PTR]),
        (Intrinsic::Returnaddress, &[]),
        (Intrinsic::Addressofreturnaddress, &[Type::PTR]),
        (Intrinsic::Sponentry, &[Type::PTR]),
        (Intrinsic::Frameaddress, &[Type::PTR]),
        (Intrinsic::Prefetch, &[Type::PTR]),
        (Intrinsic::ThreadPointer, &[]),
        (Intrinsic::Abs, &[Type::I32]),
        (Intrinsic::Smax, &[Type::I32]),
        (Intrinsic::Smin, &[Type::I32]),
        (Intrinsic::Umax, &[Type::I32]),
        (Intrinsic::Umin, &[Type::I32]),
        (Intrinsic::Scmp, &[Type::I8, Type::I32]),
        (Intrinsic::Ucmp, &[Type::I8, Type::I32]),
        (Intrinsic::Memcpy, &[Type::PTR, Type::PTR, Type::I64]),
        (Intrinsic::MemcpyInline, &[Type::PTR, Type::PTR, Type::I64]),
        (Intrinsic::Memmove, &[Type::PTR, Type::PTR, Type::I64]),
        (Intrinsic::Memset, &[Type::PTR, Type::I64]),
        (Intrinsic::MemsetInline, &[Type::PTR, Type::I64]),
        (Intrinsic::LifetimeStart, &[Type::PTR]),
        (Intrinsic::LifetimeEnd, &[Type::PTR]),
        (Intrinsic::Sqrt, &[Type::DOUBLE]),
        (Intrinsic::Powi, &[Type::DOUBLE, Type::I32]),
        (Intrinsic::Sin, &[Type::FLOAT]),
        (Intrinsic::Cos, &[Type::FLOAT]),
        (Intrinsic::Tan, &[Type::FLOAT]),
        (Intrinsic::Asin, &[Type::FLOAT]),
        (Intrinsic::Acos, &[Type::FLOAT]),
        (Intrinsic::Atan, &[Type::FLOAT]),
        (Intrinsic::Atan2, &[Type::DOUBLE]),
        (Intrinsic::Sinh, &[Type::FLOAT]),
        (Intrinsic::Cosh, &[Type::FLOAT]),
        (Intrinsic::Tanh, &[Type::FLOAT]),
        (Intrinsic::Sincos, &[Type::DOUBLE]),
        (Intrinsic::Sincospi, &[Type::DOUBLE]),
        (Intrinsic::Modf, &[Type::DOUBLE]),
        (Intrinsic::Pow, &[Type::DOUBLE]),
        (Intrinsic::Exp, &[Type::DOUBLE]),
        (Intrinsic::Exp2, &[Type::DOUBLE]),
        (Intrinsic::Exp10, &[Type::DOUBLE]),
        (Intrinsic::Ldexp, &[Type::DOUBLE, Type::I32]),
        (Intrinsic::Frexp, &[Type::DOUBLE, Type::I32]),
        (Intrinsic::Log, &[Type::DOUBLE]),
        (Intrinsic::Log10, &[Type::DOUBLE]),
        (Intrinsic::Log2, &[Type::DOUBLE]),
        (Intrinsic::Fma, &[Type::DOUBLE]),
        (Intrinsic::Fabs, &[Type::DOUBLE]),
        (Intrinsic::Minnum, &[Type::DOUBLE]),
        (Intrinsic::Maxnum, &[Type::DOUBLE]),
        (Intrinsic::Minimum, &[Type::DOUBLE]),
        (Intrinsic::Maximum, &[Type::DOUBLE]),
        (Intrinsic::Minimumnum, &[Type::DOUBLE]),
        (Intrinsic::Maximumnum, &[Type::DOUBLE]),
        (Intrinsic::Copysign, &[Type::DOUBLE]),
        (Intrinsic::Floor, &[Type::DOUBLE]),
        (Intrinsic::Ceil, &[Type::DOUBLE]),
        (Intrinsic::Trunc, &[Type::DOUBLE]),
        (Intrinsic::Rint, &[Type::DOUBLE]),
        (Intrinsic::Nearbyint, &[Type::DOUBLE]),
        (Intrinsic::Round, &[Type::DOUBLE]),
        (Intrinsic::Roundeven, &[Type::DOUBLE]),
        (Intrinsic::Lround, &[Type::I64, Type::DOUBLE]),
        (Intrinsic::Llround, &[Type::I64, Type::DOUBLE]),
        (Intrinsic::Lrint, &[Type::I64, Type::DOUBLE]),
        (Intrinsic::Llrint, &[Type::I64, Type::DOUBLE]),
        (Intrinsic::Bitreverse, &[Type::I32]),
        (Intrinsic::Bswap, &[Type::I32]),
        (Intrinsic::Ctpop, &[Type::I32]),
        (Intrinsic::Ctlz, &[Type::I32]),
        (Intrinsic::Cttz, &[Type::I32]),
        (Intrinsic::Fshl, &[Type::I32]),
        (Intrinsic::Fshr, &[Type::I32]),
        (Intrinsic::Clmul, &[Type::I32]),
        (Intrinsic::SaddWithOverflow, &[Type::I32]),
        (Intrinsic::UaddWithOverflow, &[Type::I32]),
        (Intrinsic::SsubWithOverflow, &[Type::I32]),
        (Intrinsic::UsubWithOverflow, &[Type::I32]),
        (Intrinsic::SmulWithOverflow, &[Type::I32]),
        (Intrinsic::UmulWithOverflow, &[Type::I32]),
        (Intrinsic::SaddSat, &[Type::I32]),
        (Intrinsic::UaddSat, &[Type::I32]),
        (Intrinsic::SsubSat, &[Type::I32]),
        (Intrinsic::UsubSat, &[Type::I32]),
        (Intrinsic::SshlSat, &[Type::I32]),
        (Intrinsic::UshlSat, &[Type::I32]),
        (Intrinsic::SmulFix, &[Type::I32]),
        (Intrinsic::UmulFix, &[Type::I32]),
        (Intrinsic::SmulFixSat, &[Type::I32]),
        (Intrinsic::UmulFixSat, &[Type::I32]),
        (Intrinsic::SdivFix, &[Type::I32]),
        (Intrinsic::UdivFix, &[Type::I32]),
        (Intrinsic::SdivFixSat, &[Type::I32]),
        (Intrinsic::UdivFixSat, &[Type::I32]),
        (Intrinsic::Canonicalize, &[Type::DOUBLE]),
        (Intrinsic::Fmuladd, &[Type::DOUBLE]),
        (Intrinsic::VectorReduceAdd, &[v4i32]),
        (Intrinsic::VectorReduceFadd, &[v4f32]),
        (Intrinsic::VectorReduceMul, &[v4i32]),
        (Intrinsic::VectorReduceFmul, &[v4f32]),
        (Intrinsic::VectorReduceAnd, &[v4i32]),
        (Intrinsic::VectorReduceOr, &[v4i32]),
        (Intrinsic::VectorReduceXor, &[v4i32]),
        (Intrinsic::VectorReduceSmax, &[v4i32]),
        (Intrinsic::VectorReduceSmin, &[v4i32]),
        (Intrinsic::VectorReduceUmax, &[v4i32]),
        (Intrinsic::VectorReduceUmin, &[v4i32]),
        (Intrinsic::VectorReduceFmax, &[v4f32]),
        (Intrinsic::VectorReduceFmin, &[v4f32]),
        (Intrinsic::VectorReduceFmaximum, &[v4f32]),
        (Intrinsic::VectorReduceFminimum, &[v4f32]),
        (Intrinsic::VectorInsert, &[v8i32, v2i32]),
        (Intrinsic::VectorExtract, &[v2i32, v8i32]),
        (Intrinsic::IsFpclass, &[Type::DOUBLE]),
        (Intrinsic::VarAnnotation, &[Type::PTR, Type::PTR]),
        (Intrinsic::PtrAnnotation, &[Type::PTR, Type::PTR]),
        (Intrinsic::Annotation, &[Type::I32, Type::PTR]),
        (Intrinsic::CodeviewAnnotation, &[]),
        (Intrinsic::Trap, &[]),
        (Intrinsic::Debugtrap, &[]),
        (Intrinsic::Ubsantrap, &[]),
        (Intrinsic::Stackprotector, &[]),
        (Intrinsic::Stackguard, &[]),
        (Intrinsic::Objectsize, &[Type::I64, Type::PTR]),
        (Intrinsic::Expect, &[Type::I64]),
        (Intrinsic::ExpectWithProbability, &[Type::I64]),
        (Intrinsic::Assume, &[]),
        (Intrinsic::SsaCopy, &[Type::I32]),
        (Intrinsic::TypeTest, &[]),
        (Intrinsic::TypeCheckedLoad, &[]),
        (Intrinsic::TypeCheckedLoadRelative, &[]),
        (Intrinsic::ArithmeticFence, &[Type::DOUBLE]),
        (Intrinsic::Donothing, &[]),
        (Intrinsic::LoadRelative, &[Type::I32]),
        (Intrinsic::Sideeffect, &[]),
        (Intrinsic::IsConstant, &[Type::I32]),
        (Intrinsic::Ptrmask, &[Type::PTR, Type::I64]),
        (Intrinsic::ThreadlocalAddress, &[Type::PTR]),
        (Intrinsic::Vscale, &[Type::I64]),
        (Intrinsic::DbgDeclare, &[]),
        (Intrinsic::DbgValue, &[]),
        (Intrinsic::AmdgcnWorkitemIdX, &[]),
        (Intrinsic::AmdgcnWorkitemIdY, &[]),
        (Intrinsic::AmdgcnWorkitemIdZ, &[]),
        (Intrinsic::AmdgcnWorkgroupIdX, &[]),
        (Intrinsic::AmdgcnWorkgroupIdY, &[]),
        (Intrinsic::AmdgcnWorkgroupIdZ, &[]),
        (Intrinsic::AmdgcnDispatchPtr, &[]),
        (Intrinsic::NvvmReadPtxSregTidX, &[]),
        (Intrinsic::NvvmReadPtxSregTidY, &[]),
        (Intrinsic::NvvmReadPtxSregTidZ, &[]),
        (Intrinsic::NvvmReadPtxSregNtidX, &[]),
        (Intrinsic::NvvmReadPtxSregNtidY, &[]),
        (Intrinsic::NvvmReadPtxSregNtidZ, &[]),
        (Intrinsic::NvvmReadPtxSregCtaidX, &[]),
        (Intrinsic::NvvmReadPtxSregCtaidY, &[]),
        (Intrinsic::NvvmReadPtxSregCtaidZ, &[]),
        (Intrinsic::WasmMemorySize, &[Type::I32]),
        (Intrinsic::WasmMemoryGrow, &[Type::I32]),
    ];
    for &(id, overload) in calls {
        b.get_intrinsic(id, overload);
    }
}

#[test]
fn intrinsics_declare_all() {
    let mut b = init("intrinsics_declare_all");
    declare_all_intrinsics(&mut b);
    check("intrinsics_declare_all", b);
}

#[test]
fn intrinsics_call_overloaded() {
    use FastMathKind::{Fast, Normal};
    let mut b = init("intrinsics_call_overloaded");
    let v4 = b.vector_type(TypeVectorKind::Normal, 4, Type::I32);
    let v4f = b.vector_type(TypeVectorKind::Normal, 4, Type::FLOAT);
    let f = add_normal_fn(
        &mut b,
        Type::VOID,
        &[Type::I32, Type::DOUBLE, v4, v4f, Type::PTR],
        "calls",
    );
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let x = wip.arg(0);
    let d = wip.arg(1);
    let out = wip.arg(4);
    let (a2, a3) = (wip.arg(2), wip.arg(3));
    let none = FunctionAttributes::NONE;
    let call = |wip: &mut WipFunction<'_>,
                fast: FastMathKind,
                id: Intrinsic,
                overload: &[Type],
                args: &[Value],
                name: &str| {
        wip.call_intrinsic(fast, none, id, overload, args, name.as_bytes())
    };
    let ctlz = call(
        &mut wip,
        Normal,
        Intrinsic::Ctlz,
        &[Type::I32],
        &[x, Value::FALSE],
        "ctlz",
    );
    store(&mut wip, ctlz, out);
    let smax = call(
        &mut wip,
        Normal,
        Intrinsic::Smax,
        &[Type::I32],
        &[x, ctlz],
        "smax",
    );
    store(&mut wip, smax, out);
    let smax_again = call(
        &mut wip,
        Normal,
        Intrinsic::Smax,
        &[Type::I32],
        &[smax, x],
        "smax_again",
    );
    store(&mut wip, smax_again, out);
    let ovf = call(
        &mut wip,
        Normal,
        Intrinsic::SaddWithOverflow,
        &[Type::I32],
        &[x, smax],
        "ovf",
    );
    let ovf_bit = wip.extract_value(ovf, &[1], b"ovf_bit");
    store(&mut wip, ovf_bit, out);
    let vovf = call(
        &mut wip,
        Normal,
        Intrinsic::UmulWithOverflow,
        &[v4],
        &[a2, a2],
        "vovf",
    );
    let v = wip.extract_value(vovf, &[1], b"vovf_bits");
    store(&mut wip, v, out);
    let scmp = call(
        &mut wip,
        Normal,
        Intrinsic::Scmp,
        &[Type::I8, Type::I32],
        &[x, smax],
        "scmp",
    );
    store(&mut wip, scmp, out);
    let fma = call(
        &mut wip,
        Fast,
        Intrinsic::Fma,
        &[Type::DOUBLE],
        &[d, d, d],
        "fma",
    );
    store(&mut wip, fma, out);
    let sqrt = call(
        &mut wip,
        Normal,
        Intrinsic::Sqrt,
        &[Type::DOUBLE],
        &[fma],
        "sqrt",
    );
    store(&mut wip, sqrt, out);
    let powi = call(
        &mut wip,
        Normal,
        Intrinsic::Powi,
        &[Type::DOUBLE, Type::I32],
        &[d, x],
        "powi",
    );
    store(&mut wip, powi, out);
    let frexp = call(
        &mut wip,
        Normal,
        Intrinsic::Frexp,
        &[Type::DOUBLE, Type::I32],
        &[d],
        "frexp",
    );
    let v = wip.extract_value(frexp, &[1], b"exponent");
    store(&mut wip, v, out);
    let sincos = call(
        &mut wip,
        Normal,
        Intrinsic::Sincos,
        &[Type::DOUBLE],
        &[d],
        "sincos",
    );
    let v = wip.extract_value(sincos, &[0], b"sine");
    store(&mut wip, v, out);
    let lround = call(
        &mut wip,
        Normal,
        Intrinsic::Lround,
        &[Type::I64, Type::DOUBLE],
        &[d],
        "lround",
    );
    store(&mut wip, lround, out);
    let three = wip.builder.int_value(Type::I32, 3);
    let fpclass = call(
        &mut wip,
        Normal,
        Intrinsic::IsFpclass,
        &[Type::DOUBLE],
        &[d, three],
        "is_nan",
    );
    store(&mut wip, fpclass, out);
    let reduce = call(
        &mut wip,
        Normal,
        Intrinsic::VectorReduceAdd,
        &[v4],
        &[a2],
        "reduce",
    );
    store(&mut wip, reduce, out);
    let zero = wip.builder.float_value(0.0);
    let freduce = call(
        &mut wip,
        Fast,
        Intrinsic::VectorReduceFadd,
        &[v4f],
        &[zero, a3],
        "freduce",
    );
    store(&mut wip, freduce, out);
    let fmax = call(
        &mut wip,
        Normal,
        Intrinsic::VectorReduceFmax,
        &[v4f],
        &[a3],
        "fmax",
    );
    store(&mut wip, fmax, out);
    let zero = wip.builder.int_value(Type::I32, 0);
    let expect = call(
        &mut wip,
        Normal,
        Intrinsic::Expect,
        &[Type::I32],
        &[x, zero],
        "expect",
    );
    store(&mut wip, expect, out);
    let minus_sixteen = wip.builder.int_value(Type::I64, -16);
    let ptrmask = call(
        &mut wip,
        Normal,
        Intrinsic::Ptrmask,
        &[Type::PTR, Type::I64],
        &[out, minus_sixteen],
        "masked",
    );
    store(&mut wip, ptrmask, out);
    let objsize = call(
        &mut wip,
        Normal,
        Intrinsic::Objectsize,
        &[Type::I64, Type::PTR],
        &[out, Value::FALSE, Value::TRUE, Value::FALSE],
        "objsize",
    );
    store(&mut wip, objsize, out);
    let zero = wip.builder.int_value(Type::I32, 0);
    let ret_addr = call(
        &mut wip,
        Normal,
        Intrinsic::Returnaddress,
        &[],
        &[zero],
        "ret_addr",
    );
    store(&mut wip, ret_addr, out);
    let zero = wip.builder.int_value(Type::I32, 0);
    let three = wip.builder.int_value(Type::I32, 3);
    let one = wip.builder.int_value(Type::I32, 1);
    call(
        &mut wip,
        Normal,
        Intrinsic::Prefetch,
        &[Type::PTR],
        &[out, zero, three, one],
        "",
    );
    call(&mut wip, Normal, Intrinsic::Donothing, &[], &[], "");
    call(&mut wip, Normal, Intrinsic::Sideeffect, &[], &[], "");
    wip.ret_void();
    finish(wip);
    check("intrinsics_call_overloaded", b);
}

#[test]
fn intrinsics_mem() {
    use MemoryAccessKind::{Normal, Volatile};
    let mut b = init("intrinsics_mem");
    let f = add_normal_fn(
        &mut b,
        Type::VOID,
        &[Type::PTR, Type::PTR, Type::I64, Type::I32],
        "mem",
    );
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let dst = wip.arg(0);
    let src = wip.arg(1);
    let len = wip.arg(2);
    let default = Alignment::DEFAULT;
    wip.call_mem_cpy(dst, align(8), src, align(4), len, Normal, false);
    let sixteen = wip.builder.int_value(Type::I64, 16);
    wip.call_mem_cpy(dst, align(1), src, align(1), sixteen, Normal, true);
    let a3 = wip.arg(3);
    wip.call_mem_cpy(dst, default, src, default, a3, Volatile, false);
    wip.call_mem_move(dst, align(16), src, align(16), len, Normal);
    wip.call_mem_move(dst, default, src, default, len, Volatile);
    let aa = wip.builder.int_value(Type::I8, 0xaa);
    wip.call_mem_set(dst, align(2), aa, len, Normal, false);
    let zero = wip.builder.int_value(Type::I8, 0);
    let thirty_two = wip.builder.int_value(Type::I64, 32);
    wip.call_mem_set(dst, default, zero, thirty_two, Normal, true);
    let one = wip.builder.int_value(Type::I8, 1);
    wip.call_mem_set(dst, align(4), one, len, Volatile, false);
    wip.ret_void();
    finish(wip);
    check("intrinsics_mem", b);
}

#[test]
fn intrinsics_misc() {
    let mut b = init("intrinsics_misc");
    let f = add_normal_fn(&mut b, Type::VOID, &[Type::I1, Type::PTR], "misc");
    let mut wip = wip_init(&mut b, f);
    let entry = wip.block(0, b"entry");
    let cold = wip.block(1, b"cold");
    let hot = wip.block(1, b"hot");
    wip.cursor = at(entry);
    let normal = FastMathKind::Normal;
    let none = FunctionAttributes::NONE;
    let slot = wip.alloca(
        FunctionInstructionAllocaKind::Normal,
        Type::I64,
        Value::NONE,
        align(8),
        AddrSpace::DEFAULT,
        b"slot",
    );
    wip.call_intrinsic(
        normal,
        none,
        Intrinsic::LifetimeStart,
        &[Type::PTR],
        &[slot],
        b"",
    );
    let one = wip.builder.int_value(Type::I64, 1);
    wip.store(MemoryAccessKind::Normal, one, slot, align(8));
    wip.call_intrinsic(
        normal,
        none,
        Intrinsic::LifetimeEnd,
        &[Type::PTR],
        &[slot],
        b"",
    );
    let copy = wip.alloca(
        FunctionInstructionAllocaKind::Normal,
        Type::PTR,
        Value::NONE,
        align(8),
        AddrSpace::DEFAULT,
        b"copy",
    );
    let (a0, a1) = (wip.arg(0), wip.arg(1));
    wip.call_intrinsic(
        normal,
        none,
        Intrinsic::VaCopy,
        &[Type::PTR],
        &[copy, a1],
        b"",
    );
    wip.br_cond(a0, cold, hot, WipFunctionBrCondWeights::None);
    wip.cursor = at(cold);
    wip.call_intrinsic_assume_cold();
    wip.call_intrinsic(normal, none, Intrinsic::Trap, &[], &[], b"");
    wip.unreachable();
    wip.cursor = at(hot);
    wip.call_intrinsic(normal, none, Intrinsic::Assume, &[], &[a0], b"");
    wip.ret_void();
    finish(wip);
    check("intrinsics_misc", b);
}

#[test]
fn intrinsics_metadata_params() {
    let mut b = init("intrinsics_metadata_params");
    let f = add_normal_fn(&mut b, Type::I1, &[Type::PTR], "metadata_args");
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let normal = FastMathKind::Normal;
    let none = FunctionAttributes::NONE;
    let type_id_str = ms(wip.builder, "_ZTS1A").to_metadata();
    let type_id = wip.builder.metadata_tuple(&[type_id_str]);
    let a0 = wip.arg(0);
    let ok = wip.call_intrinsic(
        normal,
        none,
        Intrinsic::TypeTest,
        &[],
        &[a0, type_id.to_value()],
        b"ok",
    );
    let eight = wip.builder.int_value(Type::I32, 8);
    let loaded = wip.call_intrinsic(
        normal,
        none,
        Intrinsic::TypeCheckedLoad,
        &[],
        &[a0, eight, type_id.to_value()],
        b"loaded",
    );
    wip.extract_value(loaded, &[0], b"fn_ptr");
    let text = ms(wip.builder, "annotation text").to_metadata();
    let annotation = wip.builder.metadata_tuple(&[text]);
    wip.call_intrinsic(
        normal,
        none,
        Intrinsic::CodeviewAnnotation,
        &[],
        &[annotation.to_value()],
        b"",
    );
    wip.ret(ok);
    finish(wip);
    check("intrinsics_metadata_params", b);
}

#[test]
fn intrinsics_metadata_string_operand() {
    let mut b = init("intrinsics_metadata_string_operand");
    let f = add_normal_fn(&mut b, Type::I1, &[Type::PTR], "type_test");
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let type_id = ms(wip.builder, "_ZTS1A");
    let a0 = wip.arg(0);
    let ok = wip.call_intrinsic(
        FastMathKind::Normal,
        FunctionAttributes::NONE,
        Intrinsic::TypeTest,
        &[],
        &[a0, type_id.to_metadata().to_value()],
        b"ok",
    );
    wip.ret(ok);
    finish(wip);
    check("intrinsics_metadata_string_operand", b);
}

// combined.zig

/// `metadataTuple(&.{ metadataConstant(intConst(.i32, behavior)),
/// metadataString(name), metadataConstant(intConst(.i32, value)) })`.
fn module_flag(b: &mut Builder, behavior: i64, name: &str, value: i64) -> Metadata {
    let behavior = b.int_const(Type::I32, behavior);
    let behavior = b.metadata_constant(behavior);
    let name = ms(b, name).to_metadata();
    let value = b.int_const(Type::I32, value);
    let value = b.metadata_constant(value);
    b.metadata_tuple(&[behavior, name, value])
}

/// `combined.zig`'s `buildProgram`.
fn build_program(b: &mut Builder, strip: bool) {
    b.finish_module_asm(b".globl program_marker\nprogram_marker:".to_vec());

    // Types.
    let list_name = b.string(b"List");
    let list_ty = b.opaque_type(list_name);
    let list_body = b.struct_type(TypeStructureKind::Normal, &[Type::PTR, Type::I64]);
    b.named_type_set_body(list_ty, list_body);
    let step_fn_ty = b.fn_type(Type::I64, &[Type::I64, Type::I64], TypeFunctionKind::Normal);
    let printf_ty = b.fn_type(Type::I32, &[Type::PTR], TypeFunctionKind::Vararg);

    // Globals.
    let name = s(b, "greeting");
    let ty = b.array_type(13, Type::I8);
    let greeting = b.add_variable(name, ty, AddrSpace::DEFAULT);
    let text = b.string(b"total: %lld\n\0");
    let init = b.string_const(text);
    greeting.set_initializer(init, b);
    greeting.set_mutability(Mutability::Constant, b);
    greeting
        .ptr_const(b)
        .global
        .set_linkage(Linkage::Private, b);
    greeting
        .ptr_const(b)
        .global
        .set_unnamed_addr(UnnamedAddr::UnnamedAddr, b);
    greeting.set_alignment(Alignment::from_byte_units(1), b);

    let name = s(b, "empty_list");
    let empty_list = b.add_variable(name, list_ty, AddrSpace::DEFAULT);
    let null = b.null_const(Type::PTR);
    let zero = b.int_const(Type::I64, 0);
    let init = b.struct_const(list_ty, &[null, zero]);
    empty_list.set_initializer(init, b);
    let shared_name = s(b, "shared_table");
    let shared_comdat = b.add_comdat(shared_name, ComdatSelectionKind::Any);
    let ty = b.array_type(3, Type::I64);
    let shared_table = b.add_variable(shared_name, ty, AddrSpace::DEFAULT);
    let ty = b.array_type(3, Type::I64);
    let elems = [
        b.int_const(Type::I64, 1),
        b.int_const(Type::I64, 2),
        b.int_const(Type::I64, 3),
    ];
    let init = b.array_const(ty, &elems);
    shared_table.set_initializer(init, b);
    shared_table
        .ptr_const(b)
        .global
        .set_linkage(Linkage::LinkonceOdr, b);
    shared_table.set_comdat(shared_comdat, b);

    // Declarations.
    let name = s(b, "printf");
    let printf = b.add_function(printf_ty, name, AddrSpace::DEFAULT);
    let mut printf_fn_attrs = [b.attr(Attribute::Nounwind)];
    let mut printf_param_attrs = [b.attr(Attribute::Nocapture), b.attr(Attribute::Readonly)];
    let printf_fn_attrs = b.attrs(&mut printf_fn_attrs);
    let printf_param_attrs = b.attrs(&mut printf_param_attrs);
    let attributes = b.fn_attrs(&[printf_fn_attrs, Attributes::NONE, printf_param_attrs]);
    printf.set_attributes(attributes, b);

    // Debug info.
    let mut file = None;
    let mut cu = None;
    let mut step_di = None;
    if !strip {
        let filename = ms(b, "program.gleam");
        let directory = ms(b, "/src/app");
        file = Some(b.debug_file(Some(filename), Some(directory)));
        let int_name = ms(b, "Int");
        let int_di = b.debug_signed_type(Some(int_name), 64);
        let types = b.metadata_tuple(&[int_di, int_di, int_di]);
        step_di = Some(b.debug_subroutine_type(Some(types)));
        let lower = b.int_const(Type::I64, 0);
        let lower = b.metadata_constant(lower);
        let count = b.int_const(Type::I64, 3);
        let count = b.metadata_constant(count);
        let subrange = b.debug_subrange(Some(lower), Some(count));
        let subranges = b.metadata_tuple(&[subrange]);
        let table_di =
            b.debug_array_type(None, None, None, 0, Some(int_di), 192, 64, Some(subranges));
        let globals_fwd = b.debug_forward_reference();
        let producer = ms(b, "gleam");
        cu = Some(b.debug_compile_unit(
            file,
            Some(producer),
            None,
            Some(globals_fwd),
            MetadataCompileUnitOptions { optimized: true },
        ));
        let table_name = ms(b, "shared_table");
        let table_var = b.debug_global_var(
            Some(table_name),
            None,
            file,
            cu,
            4,
            Some(table_di),
            shared_table,
            MetadataGlobalVarOptions { local: false },
        );
        let table_expression = b.debug_expression(&[]);
        let table_expr = b.debug_global_var_expression(Some(table_var), Some(table_expression));
        shared_table.set_global_variable_expression(table_expr, b);
        let globals = b.metadata_tuple(&[table_expr]);
        b.resolve_debug_forward_reference(globals_fwd, globals);
        let name = b.string(b"llvm.dbg.cu");
        b.add_named_metadata(name, &[cu.unwrap()]);
        let name = b.string(b"llvm.module.flags");
        let debug_info_version = module_flag(b, 2, "Debug Info Version", 3);
        let dwarf_version = module_flag(b, 7, "Dwarf Version", 5);
        b.add_named_metadata(name, &[debug_info_version, dwarf_version]);
    }

    let loc = |line, column, scope: Metadata| {
        DebugLocation::Location(DebugLocationLocation {
            line,
            column,
            scope: scope.to_optional(),
            inlined_at: MetadataOptional::NONE,
        })
    };

    // `step(acc, x)`: a switch on `x % 3`.
    let name = s(b, "step");
    let step = b.add_function(step_fn_ty, name, AddrSpace::DEFAULT);
    step.set_linkage(Linkage::Internal, b);
    step.set_call_conv(CallConv::FASTCC, b);
    let mut step_fn_attrs = [
        b.attr(Attribute::Nounwind),
        b.attr(Attribute::Willreturn),
        b.attr(Attribute::Memory(AttributeMemory::default())),
    ];
    let step_fn_attrs = b.attrs(&mut step_fn_attrs);
    let attributes = b.fn_attrs(&[step_fn_attrs]);
    step.set_attributes(attributes, b);
    let mut step_sp = None;
    if !strip {
        let name = ms(b, "step");
        let linkage_name = ms(b, "app$step");
        let sp = b.debug_subprogram(
            file,
            Some(name),
            Some(linkage_name),
            10,
            10,
            step_di,
            MetadataSubprogramOptions {
                di_flags: MetadataDIFlags {
                    prototyped: true,
                    ..MetadataDIFlags::default()
                },
                sp_flags: MetadataSubprogramDISPFlags {
                    definition: true,
                    local_to_unit: true,
                    optimized: true,
                    ..MetadataSubprogramDISPFlags::default()
                },
            },
            cu,
        );
        step.set_subprogram(sp, b);
        step_sp = Some(sp);
    }
    {
        use FunctionInstructionTag as T;
        let mut wip = WipFunction::init(
            b,
            WipFunctionInitOptions {
                function: step,
                strip,
            },
        );
        let entry = wip.block(0, b"entry");
        let zero = wip.block(1, b"zero");
        let one = wip.block(1, b"one");
        let other = wip.block(1, b"other");
        let done = wip.block(3, b"done");
        wip.cursor = at(entry);
        if let Some(sp) = step_sp {
            wip.debug_location = loc(11, 3, sp);
        }
        let a1 = wip.arg(1);
        let three = wip.builder.int_value(Type::I64, 3);
        let rem = wip.bin(T::Urem, a1, three, b"rem");
        let mut sw = wip.switch(rem, other, 2, FunctionInstructionBrCondWeights::NONE);
        let c = wip.builder.int_const(Type::I64, 0);
        sw.add_case(c, zero, &mut wip);
        let c = wip.builder.int_const(Type::I64, 1);
        sw.add_case(c, one, &mut wip);
        sw.finish(&mut wip);
        wip.cursor = at(zero);
        if let Some(sp) = step_sp {
            wip.debug_location = loc(12, 5, sp);
        }
        let (a0, a1) = (wip.arg(0), wip.arg(1));
        let added = wip.bin(T::AddNsw, a0, a1, b"added");
        wip.br(done);
        wip.cursor = at(one);
        if let Some(sp) = step_sp {
            wip.debug_location = loc(13, 5, sp);
        }
        let two = wip.builder.int_value(Type::I64, 2);
        let multiplied = wip.bin(T::Mul, a0, two, b"multiplied");
        wip.br(done);
        wip.cursor = at(other);
        if let Some(sp) = step_sp {
            wip.debug_location = loc(14, 5, sp);
        }
        let ty = wip.builder.array_type(3, Type::I64);
        let table = shared_table.to_value(wip.builder);
        let zero_index = wip.builder.int_value(Type::I64, 0);
        let table_elem = wip.gep(
            FunctionInstructionGetElementPtrKind::Inbounds,
            ty,
            table,
            &[zero_index, rem],
            b"table_elem",
        );
        let loaded = wip.load(
            MemoryAccessKind::Normal,
            Type::I64,
            table_elem,
            Alignment::from_byte_units(8),
            b"loaded",
        );
        let subtracted = wip.bin(T::Sub, a0, loaded, b"subtracted");
        wip.br(done);
        wip.cursor = at(done);
        if let Some(sp) = step_sp {
            wip.debug_location = loc(15, 3, sp);
        }
        let result = wip.phi(Type::I64, b"result");
        result.finish(
            &[added, multiplied, subtracted],
            &[zero, one, other],
            &mut wip,
        );
        wip.ret(result.to_value());
        finish(wip);
    }

    // `main(n)`: loop `i` from 0 to n accumulating with `step`, then print.
    let main_ty = b.fn_type(Type::I32, &[Type::I64], TypeFunctionKind::Normal);
    let name = s(b, "main");
    let main_fn = b.add_function(main_ty, name, AddrSpace::DEFAULT);
    let mut main_sp = None;
    if !strip {
        let name = ms(b, "main");
        let sp = b.debug_subprogram(
            file,
            Some(name),
            None,
            20,
            20,
            step_di,
            MetadataSubprogramOptions {
                di_flags: MetadataDIFlags::default(),
                sp_flags: MetadataSubprogramDISPFlags {
                    definition: true,
                    main_subprogram: true,
                    ..MetadataSubprogramDISPFlags::default()
                },
            },
            cu,
        );
        main_fn.set_subprogram(sp, b);
        main_sp = Some(sp);
    }
    {
        use FunctionInstructionTag as T;
        let mut wip = WipFunction::init(
            b,
            WipFunctionInitOptions {
                function: main_fn,
                strip,
            },
        );
        let entry = wip.block(0, b"entry");
        let loop_ = wip.block(0, b"loop");
        let exit = wip.block(1, b"exit");
        let normal = FastMathKind::Normal;
        let none = FunctionAttributes::NONE;
        wip.cursor = at(entry);
        if let Some(sp) = main_sp {
            wip.debug_location = loc(21, 3, sp);
        }
        let total_slot = wip.alloca_in_entry(
            Type::I64,
            Value::NONE,
            Alignment::from_byte_units(8),
            AddrSpace::DEFAULT,
            b"total_slot",
        );
        wip.call_intrinsic(
            normal,
            none,
            Intrinsic::LifetimeStart,
            &[Type::PTR],
            &[total_slot],
            b"",
        );
        wip.br(loop_);

        wip.cursor = at(loop_);
        if let Some(sp) = main_sp {
            wip.debug_location = loc(22, 5, sp);
        }
        let i = wip.open_phi(Type::I64, b"i");
        let acc = wip.open_phi(Type::I64, b"acc");
        let step_attributes = step.ptr_const(wip.builder).attributes;
        let step_val = step.to_value(wip.builder);
        let next_acc = wip.call(
            FunctionInstructionCallKind::Normal,
            CallConv::FASTCC,
            step_attributes,
            step_fn_ty,
            step_val,
            &[acc.to_value(), i.to_value()],
            b"next_acc",
        );
        let one = wip.builder.int_value(Type::I64, 1);
        let next_i = wip.bin(T::AddNuw, i.to_value(), one, b"next_i");
        let a0 = wip.arg(0);
        let more = wip.icmp(IntegerCondition::Ult, next_i, a0, b"more");
        wip.br_cond(more, loop_, exit, WipFunctionBrCondWeights::None);
        let zero = wip.builder.int_value(Type::I64, 0);
        i.finish_open(&[zero, next_i], &[entry, loop_], &mut wip);
        let zero = wip.builder.int_value(Type::I64, 0);
        acc.finish_open(&[zero, next_acc], &[entry, loop_], &mut wip);

        wip.cursor = at(exit);
        if let Some(sp) = main_sp {
            wip.debug_location = loc(23, 3, sp);
        }
        wip.store(
            MemoryAccessKind::Normal,
            next_acc,
            total_slot,
            Alignment::from_byte_units(8),
        );
        let total = wip.load(
            MemoryAccessKind::Normal,
            Type::I64,
            total_slot,
            Alignment::from_byte_units(8),
            b"total",
        );
        let printf_attributes = printf.ptr_const(wip.builder).attributes;
        let printf_val = printf.to_value(wip.builder);
        let greeting_val = greeting.to_value(wip.builder);
        wip.call(
            FunctionInstructionCallKind::Normal,
            CallConv::CCC,
            printf_attributes,
            printf_ty,
            printf_val,
            &[greeting_val, total],
            b"printed",
        );
        wip.call_intrinsic(
            normal,
            none,
            Intrinsic::LifetimeEnd,
            &[Type::PTR],
            &[total_slot],
            b"",
        );
        let code = wip.conv(
            FunctionInstructionCastSignedness::Unneeded,
            total,
            FunctionInstructionCastSignedness::Unneeded,
            Type::I32,
            b"code",
        );
        wip.ret(code);
        finish(wip);
    }
}

#[test]
fn combined_program() {
    let mut b = init("combined_program");
    build_program(&mut b, false);
    check("combined_program", b);
}

#[test]
fn combined_program_stripped() {
    let mut b = init_with(b"combined_program_stripped", TRIPLE, DATA_LAYOUT, true);
    build_program(&mut b, true);
    check("combined_program_stripped", b);
}

#[test]
fn combined_large() {
    let mut b = init("combined_large");
    for i in 0..300u32 {
        let ty = b.int_type(i + 1);
        let name = b.strtab_string_fmt(format_args!("g{i}"));
        let v = b.add_variable(name, ty, AddrSpace::DEFAULT);
        let init = b.int_const(ty, i);
        v.set_initializer(init, &mut b);
    }
    let f = add_normal_fn(&mut b, Type::I64, &[Type::I64], "chain");
    let mut wip = wip_init(&mut b, f);
    let entry = wip.block(0, b"entry");
    let exit = wip.block(1, b"exit");
    wip.cursor = at(entry);
    let a0 = wip.arg(0);
    let one = wip.builder.int_value(Type::I64, 1);
    let first = wip.bin(FunctionInstructionTag::Add, a0, one, b"v");
    let mut last = first;
    for j in 0..600u32 {
        let tag = if j % 2 == 0 {
            FunctionInstructionTag::Xor
        } else {
            FunctionInstructionTag::Add
        };
        let j = wip.builder.int_value(Type::I64, j);
        last = wip.bin(tag, last, j, b"v");
    }
    wip.br(exit);
    wip.cursor = at(exit);
    // Refer back to the first value from far away.
    let sum = wip.bin(FunctionInstructionTag::Add, last, first, b"sum");
    wip.ret(sum);
    finish(wip);
    check("combined_large", b);
}
