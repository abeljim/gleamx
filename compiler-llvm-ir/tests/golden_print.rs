//! Oracle goldens: each test rebuilds one oracle case (see
//! `oracle/cases/*.zig`, same name) and compares `Builder::print` byte for byte
//! with `tests/golden/<case>.ll` and `Builder::to_bitcode` byte for byte with
//! `tests/golden/<case>.bc`, both written by the Zig reference builder
//! (`oracle/main.zig`).

use gleam_llvm_ir::builder::*;
use num_bigint::BigInt;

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

fn void_fn(b: &mut Builder) -> Type {
    b.fn_type(Type::VOID, &[], TypeFunctionKind::Normal)
}

/// A variable with an initializer.
fn var_init(b: &mut Builder, name: &str, ty: Type, init: Constant) -> VariableIndex {
    let name = s(b, name);
    let v = b.add_variable(name, ty, AddrSpace::DEFAULT);
    v.set_initializer(init, b);
    v
}

/// `constants.zig`'s `global`: `@name = global <init>` with `init`'s type.
fn global(b: &mut Builder, name: &str, init: Constant) {
    let ty = init.type_of(b);
    var_init(b, name, ty, init);
}

fn global_of(b: &mut Builder, v: VariableIndex) -> GlobalIndex {
    v.ptr_const(b).global
}

// module.zig

#[test]
fn module_named_metadata_escaped() {
    let mut b = init("module_named_metadata_escaped");
    let x = ms(&mut b, "x").to_metadata();
    let t = b.metadata_tuple(&[x]);
    let name = b.string(b"needs\\escape");
    b.add_named_metadata(name, &[t]);
    check("module_named_metadata_escaped", b);
}

#[test]
fn module_named_metadata() {
    let mut b = init("module_named_metadata");
    let s = ms(&mut b, "hello").to_metadata();
    let t1 = b.metadata_tuple(&[s]);
    let minus_one = b.int_const(Type::I64, -1);
    let c = b.metadata_constant(minus_one);
    let t2 = b.metadata_tuple(&[s, c]);
    let empty = b.metadata_tuple(&[]);
    let my_named = b.string(b"my.named");
    b.add_named_metadata(my_named, &[t1, t2, empty]);
    let empty_named = b.string(b"empty.named");
    b.add_named_metadata(empty_named, &[]);
    check("module_named_metadata", b);
}

#[test]
fn module_flags() {
    let mut b = init("module_flags");
    let flag = |b: &mut Builder, behavior: i64, name: &str, value: Option<i64>| {
        let behavior = b.int_const(Type::I32, behavior);
        let behavior = b.metadata_constant(behavior);
        let name = ms(b, name).to_metadata();
        let value = match value {
            Some(value) => {
                let value = b.int_const(Type::I32, value);
                b.metadata_constant(value)
            }
            None => {
                let a = ms(b, "a").to_metadata();
                b.metadata_tuple(&[a])
            }
        };
        b.metadata_tuple(&[behavior, name, value])
    };
    let error_flag = flag(&mut b, 1, "error flag", Some(1));
    let warning_flag = flag(&mut b, 2, "Debug Info Version", Some(3));
    let append_flag = flag(&mut b, 5, "append list", None);
    let max_flag = flag(&mut b, 7, "Dwarf Version", Some(5));
    let min_flag = flag(&mut b, 8, "min flag", Some(4));
    let override_flag = flag(&mut b, 4, "PIC Level", Some(2));
    let name = b.string(b"llvm.module.flags");
    b.add_named_metadata(
        name,
        &[
            error_flag,
            warning_flag,
            append_flag,
            max_flag,
            min_flag,
            override_flag,
        ],
    );
    check("module_flags", b);
}

#[test]
fn module_asm_single() {
    let mut b = init("module_asm_single");
    b.finish_module_asm(b".globl marker\nmarker:\n  nop".to_vec());
    check("module_asm_single", b);
}

#[test]
fn module_basic() {
    let mut b = init_with(b"module_basic.c", TRIPLE, DATA_LAYOUT, false);
    let answer = b.int_const(Type::I32, 42);
    var_init(&mut b, "answer", Type::I32, answer);
    check("module_basic", b);
}

#[test]
fn module_no_source_filename() {
    let mut b = init_with(b"", TRIPLE, DATA_LAYOUT, false);
    let x = s(&mut b, "x");
    b.add_variable(x, Type::I8, AddrSpace::DEFAULT);
    check("module_no_source_filename", b);
}

#[test]
fn module_source_filename_escaped() {
    let mut b = init_with(
        "dir with space/quote\"back\\slash\ttab\u{e9}.c".as_bytes(),
        TRIPLE,
        DATA_LAYOUT,
        false,
    );
    let x = s(&mut b, "x");
    b.add_variable(x, Type::I8, AddrSpace::DEFAULT);
    check("module_source_filename_escaped", b);
}

#[test]
fn module_data_layout_all_specs() {
    let mut b = init_with(
        b"module_data_layout_all_specs",
        TRIPLE,
        b"E-m:e-p:64:64:64:32-p1:32:32-p2:128:128:128:64-i1:8:8-i8:8:32-i16:16:32-i64:64-i128:128-f16:16-f80:128-f128:128-v64:64-v128:128:128-a:0:64-n8:16:32:64-ni:2-S128",
        false,
    );
    let x = s(&mut b, "x");
    b.add_variable(x, Type::I64, AddrSpace::DEFAULT);
    check("module_data_layout_all_specs", b);
}

/// The body of `module_strip` and `module_no_strip`.
fn add_doubled_sum(b: &mut Builder, strip: bool) {
    let ty = b.fn_type(Type::I32, &[Type::I32, Type::I32], TypeFunctionKind::Normal);
    let name = s(b, "add");
    let f = b.add_function(ty, name, AddrSpace::DEFAULT);
    let mut wip = WipFunction::init(b, WipFunctionInitOptions { function: f, strip });
    let entry = wip.block(0, b"entry");
    let exit = wip.block(1, b"exit");
    wip.cursor = WipFunctionCursor {
        block: entry,
        instruction: 0,
    };
    let (a0, a1) = (wip.arg(0), wip.arg(1));
    let sum = wip.bin(FunctionInstructionTag::Add, a0, a1, b"sum");
    wip.br(exit);
    wip.cursor = WipFunctionCursor {
        block: exit,
        instruction: 0,
    };
    let two = wip.builder.int_value(Type::I32, 2);
    let doubled = wip.bin(FunctionInstructionTag::Mul, sum, two, b"doubled");
    wip.ret(doubled);
    wip.finish();
    wip.deinit();
}

#[test]
fn module_strip() {
    let mut b = init_with(b"module_strip", TRIPLE, DATA_LAYOUT, true);
    add_doubled_sum(&mut b, true);
    check("module_strip", b);
}

#[test]
fn module_no_strip() {
    let mut b = init("module_no_strip");
    add_doubled_sum(&mut b, false);
    check("module_no_strip", b);
}

// globals.zig

#[test]
fn globals_linkage() {
    let mut b = init("globals_linkage");
    let one = b.int_const(Type::I32, 1);
    let linked = |b: &mut Builder, name: &str, linkage: Linkage| {
        let v = var_init(b, name, Type::I32, one);
        global_of(b, v).set_linkage(linkage, b);
        v
    };
    let v_private = linked(&mut b, "v_private", Linkage::Private);
    let v_internal = linked(&mut b, "v_internal", Linkage::Internal);
    linked(&mut b, "v_weak", Linkage::Weak);
    linked(&mut b, "v_weak_odr", Linkage::WeakOdr);
    linked(&mut b, "v_linkonce", Linkage::Linkonce);
    linked(&mut b, "v_linkonce_odr", Linkage::LinkonceOdr);
    linked(
        &mut b,
        "v_available_externally",
        Linkage::AvailableExternally,
    );

    let appending_ty = b.array_type(2, Type::PTR);
    let name = s(&mut b, "v_appending");
    let v_appending = b.add_variable(name, appending_ty, AddrSpace::DEFAULT);
    let elems = [v_internal.to_const(&b), v_private.to_const(&b)];
    let init = b.array_const(appending_ty, &elems);
    v_appending.set_initializer(init, &mut b);
    global_of(&mut b, v_appending).set_linkage(Linkage::Appending, &mut b);

    let zero = b.zero_init_const(Type::I32);
    let v_common = var_init(&mut b, "v_common", Type::I32, zero);
    global_of(&mut b, v_common).set_linkage(Linkage::Common, &mut b);

    let name = s(&mut b, "v_extern_weak");
    let v_extern_weak = b.add_variable(name, Type::I32, AddrSpace::DEFAULT);
    global_of(&mut b, v_extern_weak).set_linkage(Linkage::ExternWeak, &mut b);

    linked(&mut b, "v_external_def", Linkage::External);

    let name = s(&mut b, "v_external_decl");
    let v_external_decl = b.add_variable(name, Type::I32, AddrSpace::DEFAULT);
    global_of(&mut b, v_external_decl).set_linkage(Linkage::External, &mut b);
    check("globals_linkage", b);
}

#[test]
fn globals_visibility() {
    let mut b = init("globals_visibility");
    let zero = b.int_const(Type::I32, 0);
    for (name, visibility) in [
        ("v_default", Visibility::Default),
        ("v_hidden", Visibility::Hidden),
        ("v_protected", Visibility::Protected),
    ] {
        let v = var_init(&mut b, name, Type::I32, zero);
        global_of(&mut b, v).set_visibility(visibility, &mut b);
    }
    let name = s(&mut b, "v_hidden_decl");
    let v_hidden_decl = b.add_variable(name, Type::I32, AddrSpace::DEFAULT);
    global_of(&mut b, v_hidden_decl).set_visibility(Visibility::Hidden, &mut b);

    let v_internal_hidden = var_init(&mut b, "v_internal_hidden", Type::I32, zero);
    global_of(&mut b, v_internal_hidden).set_visibility(Visibility::Hidden, &mut b);
    global_of(&mut b, v_internal_hidden).set_linkage(Linkage::Internal, &mut b);

    let ty = void_fn(&mut b);
    let name = s(&mut b, "f_protected");
    let f = b.add_function(ty, name, AddrSpace::DEFAULT);
    f.ptr_const(&b)
        .global
        .set_visibility(Visibility::Protected, &mut b);
    check("globals_visibility", b);
}

#[test]
fn globals_dll_storage() {
    let mut b = init_with(
        b"globals_dll_storage",
        b"x86_64-pc-windows-msvc",
        b"e-m:w-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128",
        false,
    );
    let zero = b.int_const(Type::I32, 0);
    let v_default = var_init(&mut b, "v_default", Type::I32, zero);
    global_of(&mut b, v_default).set_dll_storage_class(DllStorageClass::Default, &mut b);
    let name = s(&mut b, "v_import");
    let v_import = b.add_variable(name, Type::I32, AddrSpace::DEFAULT);
    global_of(&mut b, v_import).set_dll_storage_class(DllStorageClass::Dllimport, &mut b);
    let v_export = var_init(&mut b, "v_export", Type::I32, zero);
    global_of(&mut b, v_export).set_dll_storage_class(DllStorageClass::Dllexport, &mut b);
    let ty = void_fn(&mut b);
    let name = s(&mut b, "f_import");
    let f_import = b.add_function(ty, name, AddrSpace::DEFAULT);
    f_import
        .ptr_const(&b)
        .global
        .set_dll_storage_class(DllStorageClass::Dllimport, &mut b);
    check("globals_dll_storage", b);
}

#[test]
fn globals_thread_local() {
    let mut b = init("globals_thread_local");
    let zero = b.int_const(Type::I32, 0);
    for (name, mode, has_init) in [
        ("tl_default", ThreadLocal::Default, true),
        ("tl_generaldynamic", ThreadLocal::Generaldynamic, true),
        ("tl_localdynamic", ThreadLocal::Localdynamic, true),
        ("tl_initialexec", ThreadLocal::Initialexec, false),
        ("tl_localexec", ThreadLocal::Localexec, true),
    ] {
        let v = if has_init {
            var_init(&mut b, name, Type::I32, zero)
        } else {
            let name = s(&mut b, name);
            b.add_variable(name, Type::I32, AddrSpace::DEFAULT)
        };
        v.set_thread_local(mode, &mut b);
    }
    check("globals_thread_local", b);
}

#[test]
fn globals_unnamed_addr() {
    let mut b = init("globals_unnamed_addr");
    let zero = b.int_const(Type::I8, 0);
    for (name, unnamed_addr) in [
        ("v_default", UnnamedAddr::Default),
        ("v_unnamed", UnnamedAddr::UnnamedAddr),
        ("v_local_unnamed", UnnamedAddr::LocalUnnamedAddr),
    ] {
        let v = var_init(&mut b, name, Type::I8, zero);
        global_of(&mut b, v).set_unnamed_addr(unnamed_addr, &mut b);
    }
    for (name, unnamed_addr) in [
        ("f_unnamed", UnnamedAddr::UnnamedAddr),
        ("f_local_unnamed", UnnamedAddr::LocalUnnamedAddr),
    ] {
        let ty = void_fn(&mut b);
        let name = s(&mut b, name);
        let f = b.add_function(ty, name, AddrSpace::DEFAULT);
        f.set_unnamed_addr(unnamed_addr, &mut b);
    }
    check("globals_unnamed_addr", b);
}

#[test]
fn globals_addr_space() {
    let mut b = init("globals_addr_space");
    let name = s(&mut b, "in_as1");
    let v1 = b.add_variable(name, Type::I32, AddrSpace(1));
    let one = b.int_const(Type::I32, 1);
    v1.set_initializer(one, &mut b);
    let name = s(&mut b, "in_as3");
    let v3 = b.add_variable(name, Type::I32, AddrSpace(3));
    global_of(&mut b, v3).set_linkage(Linkage::External, &mut b);
    let name = s(&mut b, "in_gs");
    let v_gs = b.add_variable(name, Type::I64, AddrSpaceX86::GS);
    let zero = b.int_const(Type::I64, 0);
    v_gs.set_initializer(zero, &mut b);
    let ptr_as1 = b.ptr_type(AddrSpace(1));
    let init = v1.to_const(&b);
    var_init(&mut b, "ptr_to_as1", ptr_as1, init);
    let ty = void_fn(&mut b);
    let name = s(&mut b, "f_as2");
    b.add_function(ty, name, AddrSpace(2));
    check("globals_addr_space", b);
}

#[test]
fn globals_externally_initialized() {
    let mut b = init("globals_externally_initialized");
    let five = b.int_const(Type::I32, 5);
    let v = var_init(&mut b, "ext_init", Type::I32, five);
    global_of(&mut b, v).ptr(&mut b).externally_initialized =
        ExternallyInitialized::ExternallyInitialized;
    var_init(&mut b, "not_ext_init", Type::I32, five);
    check("globals_externally_initialized", b);
}

#[test]
fn globals_partition() {
    let mut b = init("globals_partition");
    let one = b.int_const(Type::I32, 1);
    let v = var_init(&mut b, "partitioned", Type::I32, one);
    let part = b.string(b"part1");
    global_of(&mut b, v).ptr(&mut b).partition = part;

    let two = b.int_const(Type::I64, 2);
    let w = var_init(&mut b, "partitioned_tls", Type::I64, two);
    w.set_thread_local(ThreadLocal::Initialexec, &mut b);
    let section = b.string(b".tdata.p");
    w.set_section(section, &mut b);
    w.set_alignment(Alignment::from_byte_units(16), &mut b);
    global_of(&mut b, w).set_visibility(Visibility::Hidden, &mut b);
    let part = b.string(b"part \"two\"");
    global_of(&mut b, w).ptr(&mut b).partition = part;

    let ty = void_fn(&mut b);
    let name = s(&mut b, "partitioned_decl");
    let decl = b.add_function(ty, name, AddrSpace::DEFAULT);
    let part = b.string(b"part1");
    decl.ptr_const(&b).global.ptr(&mut b).partition = part;

    let ty = b.fn_type(Type::I32, &[], TypeFunctionKind::Normal);
    let name = s(&mut b, "partitioned_def");
    let def = b.add_function(ty, name, AddrSpace::DEFAULT);
    let section = b.string(b".text.p");
    def.set_section(section, &mut b);
    def.set_alignment(Alignment::from_byte_units(16), &mut b);
    def.ptr_const(&b).global.ptr(&mut b).partition = part;
    let mut wip = WipFunction::init(
        &mut b,
        WipFunctionInitOptions {
            function: def,
            strip: false,
        },
    );
    let entry = wip.block(0, b"entry");
    wip.cursor = WipFunctionCursor {
        block: entry,
        instruction: 0,
    };
    let ptr = v.to_value(wip.builder);
    let loaded = wip.load(
        MemoryAccessKind::Normal,
        Type::I32,
        ptr,
        Alignment::DEFAULT,
        b"loaded",
    );
    wip.ret(loaded);
    wip.finish();
    wip.deinit();

    let name = s(&mut b, "partitioned_alias");
    let aliasee = v.to_const(&b);
    let a = b.add_alias(name, Type::PTR, AddrSpace::DEFAULT, aliasee);
    let part = b.string(b"partitioned");
    a.ptr_const(&b).global.ptr(&mut b).partition = part;
    check("globals_partition", b);
}

#[test]
fn globals_preemption() {
    let mut b = init("globals_preemption");
    let zero = b.int_const(Type::I32, 0);
    for (name, preemption) in [
        ("preemptable", Preemption::DsoPreemptable),
        ("dso_local_var", Preemption::DsoLocal),
        ("implicit_local", Preemption::ImplicitDsoLocal),
    ] {
        let v = var_init(&mut b, name, Type::I32, zero);
        global_of(&mut b, v).ptr(&mut b).preemption = preemption;
    }
    let v_hidden = var_init(&mut b, "hidden_local", Type::I32, zero);
    let g = global_of(&mut b, v_hidden);
    g.ptr(&mut b).preemption = Preemption::DsoLocal;
    g.set_visibility(Visibility::Hidden, &mut b);

    let name = s(&mut b, "weak_local");
    let v_weak = b.add_variable(name, Type::I32, AddrSpace::DEFAULT);
    let g = global_of(&mut b, v_weak);
    g.ptr(&mut b).preemption = Preemption::ImplicitDsoLocal;
    g.set_linkage(Linkage::ExternWeak, &mut b);

    let ty = void_fn(&mut b);
    let name = s(&mut b, "f_dso_local");
    let f = b.add_function(ty, name, AddrSpace::DEFAULT);
    let g = f.ptr_const(&b).global;
    g.ptr(&mut b).preemption = Preemption::DsoLocal;
    check("globals_preemption", b);
}

#[test]
fn globals_mutability() {
    let mut b = init("globals_mutability");
    let one = b.int_const(Type::I32, 1);
    let v = var_init(&mut b, "mutable", Type::I32, one);
    v.set_mutability(Mutability::Global, &mut b);
    let two = b.int_const(Type::I32, 2);
    let c = var_init(&mut b, "immutable", Type::I32, two);
    c.set_mutability(Mutability::Constant, &mut b);
    let name = s(&mut b, "immutable_decl");
    let d = b.add_variable(name, Type::I32, AddrSpace::DEFAULT);
    d.set_mutability(Mutability::Constant, &mut b);
    check("globals_mutability", b);
}

#[test]
fn globals_all_properties() {
    let mut b = init("globals_all_properties");
    let name = s(&mut b, "everything");
    let v = b.add_variable(name, Type::I64, AddrSpace(1));
    let nine = b.int_const(Type::I64, 9);
    v.set_initializer(nine, &mut b);
    let g = global_of(&mut b, v);
    g.set_linkage(Linkage::WeakOdr, &mut b);
    g.set_visibility(Visibility::Protected, &mut b);
    g.set_unnamed_addr(UnnamedAddr::LocalUnnamedAddr, &mut b);
    g.ptr(&mut b).preemption = Preemption::DsoLocal;
    g.ptr(&mut b).externally_initialized = ExternallyInitialized::ExternallyInitialized;
    v.set_thread_local(ThreadLocal::Initialexec, &mut b);
    v.set_mutability(Mutability::Constant, &mut b);
    let section = b.string(b".tdata.everything");
    v.set_section(section, &mut b);
    v.set_alignment(Alignment::from_byte_units(32), &mut b);
    check("globals_all_properties", b);
}

#[test]
fn globals_names() {
    let mut b = init("globals_names");
    for value in 0..2 {
        let c = b.int_const(Type::I8, value);
        let v = b.add_variable(StrtabString::EMPTY, Type::I8, AddrSpace::DEFAULT);
        v.set_initializer(c, &mut b);
        global_of(&mut b, v).set_linkage(Linkage::Private, &mut b);
    }
    for value in 2..5 {
        let c = b.int_const(Type::I8, value);
        var_init(&mut b, "dup", Type::I8, c);
    }
    for (value, name) in [
        (5, "needs quoting \"here\""),
        (6, "1starts_with_digit"),
        (7, "$valid.name-with_chars"),
    ] {
        let c = b.int_const(Type::I8, value);
        var_init(&mut b, name, Type::I8, c);
    }
    let name = b.strtab_string_fmt(format_args!("fmt_{}_{}", "name", 42));
    let v = b.add_variable(name, Type::I8, AddrSpace::DEFAULT);
    let c = b.int_const(Type::I8, 8);
    v.set_initializer(c, &mut b);
    check("globals_names", b);
}

#[test]
fn globals_functions() {
    let mut b = init("globals_functions");
    let ty = void_fn(&mut b);
    let name = s(&mut b, "decl_void");
    b.add_function(ty, name, AddrSpace::DEFAULT);
    let ty = b.fn_type(Type::I32, &[Type::PTR, Type::I64], TypeFunctionKind::Vararg);
    let name = s(&mut b, "decl_vararg");
    b.add_function(ty, name, AddrSpace::DEFAULT);
    let ty = b.fn_type(Type::DOUBLE, &[Type::DOUBLE], TypeFunctionKind::Normal);
    let name = s(&mut b, "decl_fastcc");
    let fast = b.add_function(ty, name, AddrSpace::DEFAULT);
    fast.set_call_conv(CallConv::FASTCC, &mut b);

    let ty = b.fn_type(Type::I64, &[Type::I64], TypeFunctionKind::Normal);
    let name = s(&mut b, "def_identity");
    let def = b.add_function(ty, name, AddrSpace::DEFAULT);
    def.set_linkage(Linkage::Internal, &mut b);
    let mut wip = WipFunction::init(
        &mut b,
        WipFunctionInitOptions {
            function: def,
            strip: false,
        },
    );
    let entry = wip.block(0, b"entry");
    wip.cursor = WipFunctionCursor {
        block: entry,
        instruction: 0,
    };
    let arg = wip.arg(0);
    wip.ret(arg);
    wip.finish();
    wip.deinit();
    check("globals_functions", b);
}

// types.zig

#[test]
fn types_simple() {
    let mut b = init("types_simple");
    let ty = b.fn_type(
        Type::VOID,
        &[
            Type::HALF,
            Type::BFLOAT,
            Type::FLOAT,
            Type::DOUBLE,
            Type::FP128,
            Type::X86_FP80,
            Type::PPC_FP128,
        ],
        TypeFunctionKind::Normal,
    );
    let name = s(&mut b, "takes_floats");
    b.add_function(ty, name, AddrSpace::DEFAULT);
    for (ret, name) in [
        (Type::HALF, "ret_half"),
        (Type::BFLOAT, "ret_bfloat"),
        (Type::FP128, "ret_fp128"),
        (Type::X86_FP80, "ret_x86_fp80"),
        (Type::PPC_FP128, "ret_ppc_fp128"),
    ] {
        let ty = b.fn_type(ret, &[], TypeFunctionKind::Normal);
        let name = s(&mut b, name);
        b.add_function(ty, name, AddrSpace::DEFAULT);
    }
    let c = b.double_const(1.5);
    var_init(&mut b, "a_double", Type::DOUBLE, c);
    check("types_simple", b);
}

/// A declaration `void @name(param)`.
fn declare_taking(b: &mut Builder, name: &str, params: &[Type]) -> FunctionIndex {
    let ty = b.fn_type(Type::VOID, params, TypeFunctionKind::Normal);
    let name = s(b, name);
    b.add_function(ty, name, AddrSpace::DEFAULT)
}

#[test]
fn types_x86_amx() {
    let mut b = init("types_x86_amx");
    declare_taking(&mut b, "takes_amx", &[Type::X86_AMX]);
    check("types_x86_amx", b);
}

#[test]
fn types_x86_mmx() {
    let mut b = init("types_x86_mmx");
    declare_taking(&mut b, "takes_mmx", &[Type::X86_MMX]);
    check("types_x86_mmx", b);
}

#[test]
fn types_integer() {
    let mut b = init("types_integer");
    declare_taking(
        &mut b,
        "preinterned",
        &[
            Type::I1,
            Type::I8,
            Type::I16,
            Type::I29,
            Type::I32,
            Type::I64,
            Type::I80,
            Type::I128,
        ],
    );
    let params: Vec<Type> = [2, 7, 24, 33, 256, 1024, 65535]
        .into_iter()
        .map(|bits| b.int_type(bits))
        .collect();
    declare_taking(&mut b, "arbitrary", &params);
    let widest = b.int_type((1 << 23) - 1);
    let name = s(&mut b, "widest");
    b.add_variable(name, widest, AddrSpace::DEFAULT);
    check("types_integer", b);
}

#[test]
fn types_pointer() {
    let mut b = init("types_pointer");
    let params = [
        Type::PTR,
        b.ptr_type(AddrSpace(1)),
        Type::PTR_ADDRSPACE_4,
        b.ptr_type(AddrSpaceX86::FS),
        b.ptr_type(AddrSpace(0xff_ffff)),
    ];
    let ty = b.fn_type(Type::PTR, &params, TypeFunctionKind::Normal);
    let name = s(&mut b, "pointers");
    b.add_function(ty, name, AddrSpace::DEFAULT);
    check("types_pointer", b);
}

#[test]
fn types_vector() {
    let mut b = init("types_vector");
    let normal = TypeVectorKind::Normal;
    let ret = b.vector_type(normal, 4, Type::I32);
    // Interned in Zig's evaluation order: `i7` right before its vector, which
    // the bitcode type table records.
    let params = [
        b.vector_type(normal, 1, Type::I1),
        b.vector_type(normal, 16, Type::I8),
        b.vector_type(normal, 2, Type::DOUBLE),
        b.vector_type(normal, 8, Type::HALF),
        b.vector_type(normal, 4, Type::PTR),
        {
            let i7 = b.int_type(7);
            b.vector_type(normal, 3, i7)
        },
    ];
    let ty = b.fn_type(ret, &params, TypeFunctionKind::Normal);
    let name = s(&mut b, "vectors");
    b.add_function(ty, name, AddrSpace::DEFAULT);
    check("types_vector", b);
}

#[test]
fn types_scalable_vector() {
    let mut b = init("types_scalable_vector");
    let scalable = TypeVectorKind::Scalable;
    let ret = b.vector_type(scalable, 4, Type::I32);
    let params = [
        b.vector_type(scalable, 16, Type::I1),
        b.vector_type(scalable, 2, Type::DOUBLE),
        b.vector_type(scalable, 8, Type::BFLOAT),
        b.vector_type(scalable, 2, Type::PTR),
    ];
    let ty = b.fn_type(ret, &params, TypeFunctionKind::Normal);
    let name = s(&mut b, "scalable_vectors");
    b.add_function(ty, name, AddrSpace::DEFAULT);
    check("types_scalable_vector", b);
}

#[test]
fn types_array() {
    let mut b = init("types_array");
    let empty = b.array_type(0, Type::I8);
    let small = b.array_type(3, Type::I32);
    let large = b.array_type(1 << 33, Type::I8);
    let inner = b.array_type(3, Type::FLOAT);
    let nested = b.array_type(2, inner);
    let v4i16 = b.vector_type(TypeVectorKind::Normal, 4, Type::I16);
    let of_vectors = b.array_type(2, v4i16);
    for (name, ty) in [
        ("empty", empty),
        ("small", small),
        ("large", large),
        ("nested", nested),
        ("of_vectors", of_vectors),
    ] {
        let name = s(&mut b, name);
        b.add_variable(name, ty, AddrSpace::DEFAULT);
    }
    check("types_array", b);
}

#[test]
fn types_struct() {
    let mut b = init("types_struct");
    let normal = TypeStructureKind::Normal;
    let packed = TypeStructureKind::Packed;
    let empty = b.struct_type(normal, &[]);
    let flat = b.struct_type(normal, &[Type::I8, Type::I32, Type::PTR, Type::DOUBLE]);
    let a2i16 = b.array_type(2, Type::I16);
    let nested = b.struct_type(normal, &[flat, a2i16, empty]);
    let packed_ty = b.struct_type(packed, &[Type::I8, Type::I32, Type::I16]);
    let packed_empty = b.struct_type(packed, &[]);
    for (name, ty) in [
        ("s_empty", empty),
        ("s_flat", flat),
        ("s_nested", nested),
        ("s_packed", packed_ty),
        ("s_packed_empty", packed_empty),
    ] {
        let name = s(&mut b, name);
        b.add_variable(name, ty, AddrSpace::DEFAULT);
    }
    let ty = b.fn_type(flat, &[nested, packed_ty], TypeFunctionKind::Normal);
    let name = s(&mut b, "struct_fn");
    b.add_function(ty, name, AddrSpace::DEFAULT);
    check("types_struct", b);
}

#[test]
fn types_named_struct() {
    let mut b = init("types_named_struct");
    let normal = TypeStructureKind::Normal;
    let named = |b: &mut Builder, name: &str, body: Option<(TypeStructureKind, &[Type])>| {
        let name = b.string(name.as_bytes());
        let ty = b.opaque_type(name);
        if let Some((kind, fields)) = body {
            let body = b.struct_type(kind, fields);
            b.named_type_set_body(ty, body);
        }
        ty
    };
    let opaque_ty = named(&mut b, "Opaque", None);
    let node = named(&mut b, "Node", Some((normal, &[Type::PTR, Type::I32])));
    let packed_named = named(
        &mut b,
        "PackedNamed",
        Some((TypeStructureKind::Packed, &[Type::I8, Type::I64])),
    );
    let inner = named(&mut b, "Inner", Some((normal, &[Type::I16, node])));
    let inner_opaque = named(&mut b, "InnerOpaque", None);
    let quoted = named(
        &mut b,
        "needs quoting",
        Some((normal, &[inner, inner_opaque])),
    );
    let dup = named(&mut b, "Node", Some((normal, &[Type::I8])));

    let name = s(&mut b, "opaque_ext");
    b.add_variable(name, opaque_ty, AddrSpace::DEFAULT);
    let a_node = b.struct_type(normal, &[Type::PTR]);
    let name = s(&mut b, "a_node");
    b.add_variable(name, a_node, AddrSpace::DEFAULT);
    declare_taking(&mut b, "uses_named", &[packed_named, quoted, dup]);
    check("types_named_struct", b);
}

#[test]
fn types_unnamed_struct() {
    let mut b = init("types_unnamed_struct");
    let normal = TypeStructureKind::Normal;
    let unnamed = b.opaque_type(String::EMPTY);
    let body = b.struct_type(normal, &[Type::I32, Type::PTR]);
    b.named_type_set_body(unnamed, body);
    let unnamed_opaque = b.opaque_type(String::EMPTY);
    let name = b.string(b"Named");
    let named = b.opaque_type(name);
    let body = b.struct_type(normal, &[unnamed, Type::I8]);
    b.named_type_set_body(named, body);
    let name = s(&mut b, "an_unnamed");
    b.add_variable(name, unnamed, AddrSpace::DEFAULT);
    let name = s(&mut b, "an_unnamed_opaque");
    b.add_variable(name, unnamed_opaque, AddrSpace::DEFAULT);
    declare_taking(&mut b, "uses_named", &[named]);
    check("types_unnamed_struct", b);
}

// attributes.zig

fn declare_param(b: &mut Builder, name: &str, param_ty: Type, attribute: Attribute) {
    let f = declare_taking(b, name, &[param_ty]);
    let mut param_attrs = [b.attr(attribute)];
    let param_attrs = b.attrs(&mut param_attrs);
    let attributes = b.fn_attrs(&[Attributes::NONE, Attributes::NONE, param_attrs]);
    f.set_attributes(attributes, b);
}

fn declare_ret(b: &mut Builder, name: &str, ret_ty: Type, attribute: Attribute) {
    let ty = b.fn_type(ret_ty, &[], TypeFunctionKind::Normal);
    let name = s(b, name);
    let f = b.add_function(ty, name, AddrSpace::DEFAULT);
    let mut ret_attrs = [b.attr(attribute)];
    let ret_attrs = b.attrs(&mut ret_attrs);
    let attributes = b.fn_attrs(&[Attributes::NONE, ret_attrs]);
    f.set_attributes(attributes, b);
}

fn declare_fn(b: &mut Builder, name: &str, attribute: Attribute) {
    let f = declare_taking(b, name, &[]);
    let mut fn_attrs = [b.attr(attribute)];
    let fn_attrs = b.attrs(&mut fn_attrs);
    let attributes = b.fn_attrs(&[fn_attrs]);
    f.set_attributes(attributes, b);
}

fn align(bytes: u64) -> AlignmentLazy {
    AlignmentLazy::wrap(Alignment::from_byte_units(bytes))
}

#[test]
fn attributes_param() {
    let mut b = init("attributes_param");
    let big = b.struct_type(
        TypeStructureKind::Normal,
        &[Type::I64, Type::I64, Type::I64],
    );
    for (name, ty, attribute) in [
        ("p_zeroext", Type::I8, Attribute::Zeroext),
        ("p_signext", Type::I8, Attribute::Signext),
        ("p_noext", Type::I8, Attribute::Noext),
        ("p_inreg", Type::I32, Attribute::Inreg),
        ("p_byval", Type::PTR, Attribute::Byval(big)),
        ("p_byref", Type::PTR, Attribute::Byref(big)),
        ("p_preallocated", Type::PTR, Attribute::Preallocated(big)),
        ("p_inalloca", Type::PTR, Attribute::Inalloca(big)),
        ("p_sret", Type::PTR, Attribute::Sret(big)),
        ("p_align", Type::PTR, Attribute::Align(align(16))),
        ("p_noalias", Type::PTR, Attribute::Noalias),
        ("p_nocapture", Type::PTR, Attribute::Nocapture),
        (
            "p_captures_none",
            Type::PTR,
            Attribute::Captures(AttributeCaptures::NONE),
        ),
        ("p_nofree", Type::PTR, Attribute::Nofree),
        ("p_nest", Type::PTR, Attribute::Nest),
        ("p_nonnull", Type::PTR, Attribute::Nonnull),
        (
            "p_dereferenceable",
            Type::PTR,
            Attribute::Dereferenceable(24),
        ),
        (
            "p_dereferenceable_or_null",
            Type::PTR,
            Attribute::DereferenceableOrNull(8),
        ),
        ("p_swiftself", Type::PTR, Attribute::Swiftself),
        ("p_swiftasync", Type::PTR, Attribute::Swiftasync),
        ("p_swifterror", Type::PTR, Attribute::Swifterror),
        ("p_noundef", Type::I32, Attribute::Noundef),
        (
            "p_nofpclass_nan",
            Type::DOUBLE,
            Attribute::Nofpclass(AttributeFpClass::NAN),
        ),
        (
            "p_nofpclass_pinf",
            Type::FLOAT,
            Attribute::Nofpclass(AttributeFpClass::PINF),
        ),
        ("p_alignstack", Type::PTR, Attribute::Alignstack(align(8))),
        ("p_allocalign", Type::I64, Attribute::Allocalign),
        ("p_allocptr", Type::PTR, Attribute::Allocptr),
        ("p_readnone", Type::PTR, Attribute::Readnone),
        ("p_readonly", Type::PTR, Attribute::Readonly),
        ("p_writeonly", Type::PTR, Attribute::Writeonly),
        ("p_writable", Type::PTR, Attribute::Writable),
        ("p_dead_on_unwind", Type::PTR, Attribute::DeadOnUnwind),
    ] {
        declare_param(&mut b, name, ty, attribute);
    }

    let ty = b.fn_type(Type::PTR, &[Type::PTR], TypeFunctionKind::Normal);
    let name = s(&mut b, "p_returned");
    let returned = b.add_function(ty, name, AddrSpace::DEFAULT);
    let mut returned_attrs = [b.attr(Attribute::Returned)];
    let returned_attrs = b.attrs(&mut returned_attrs);
    let attributes = b.fn_attrs(&[Attributes::NONE, Attributes::NONE, returned_attrs]);
    returned.set_attributes(attributes, &mut b);

    let multi = declare_taking(&mut b, "p_multi", &[Type::PTR, Type::I32, Type::PTR]);
    let mut first = [
        b.attr(Attribute::Dereferenceable(4)),
        b.attr(Attribute::Nonnull),
        b.attr(Attribute::Noalias),
        b.attr(Attribute::Align(align(4))),
    ];
    let mut second = [b.attr(Attribute::Noundef), b.attr(Attribute::Signext)];
    let first = b.attrs(&mut first);
    let second = b.attrs(&mut second);
    let attributes = b.fn_attrs(&[
        Attributes::NONE,
        Attributes::NONE,
        first,
        second,
        Attributes::NONE,
    ]);
    multi.set_attributes(attributes, &mut b);
    check("attributes_param", b);
}

#[test]
fn attributes_nofpclass_multiple() {
    let mut b = init("attributes_nofpclass_multiple");
    let inf_zero = AttributeFpClass {
        negative_infinity: true,
        positive_infinity: true,
        negative_zero: true,
        positive_zero: true,
        ..AttributeFpClass::default()
    };
    declare_param(
        &mut b,
        "p_nofpclass_inf_zero",
        Type::FLOAT,
        Attribute::Nofpclass(inf_zero),
    );
    let misc = AttributeFpClass {
        signaling_nan: true,
        negative_normal: true,
        positive_subnormal: true,
        ..AttributeFpClass::default()
    };
    declare_param(
        &mut b,
        "p_nofpclass_misc",
        Type::HALF,
        Attribute::Nofpclass(misc),
    );
    check("attributes_nofpclass_multiple", b);
}

#[test]
fn attributes_captures() {
    let mut b = init("attributes_captures");
    let none = AttributeCapturesComponents::NONE;
    let address_is_null = AttributeCapturesComponents {
        address_is_null: true,
        ..none
    };
    let address = AttributeCapturesComponents {
        address: true,
        ..address_is_null
    };
    let read_provenance = AttributeCapturesComponents {
        read_provenance: true,
        ..none
    };
    let provenance = AttributeCapturesComponents {
        provenance: true,
        ..read_provenance
    };
    let captures = |other, ret| {
        Attribute::Captures(AttributeCaptures {
            other,
            ret,
            _padding: 0,
        })
    };
    for (name, attribute) in [
        (
            "p_captures_address_is_null",
            captures(address_is_null, none),
        ),
        ("p_captures_address", captures(address, none)),
        (
            "p_captures_read_provenance",
            captures(read_provenance, none),
        ),
        ("p_captures_provenance", captures(provenance, none)),
        (
            "p_captures_all",
            captures(
                AttributeCapturesComponents::ALL,
                AttributeCapturesComponents::ALL,
            ),
        ),
        ("p_captures_ret_only", captures(none, address)),
        (
            "p_captures_mixed",
            captures(address_is_null, AttributeCapturesComponents::ALL),
        ),
        ("p_captures_same", captures(address, address)),
        (
            "p_captures_implied",
            captures(
                AttributeCapturesComponents {
                    address: true,
                    provenance: true,
                    ..none
                },
                AttributeCapturesComponents::ALL,
            ),
        ),
    ] {
        declare_param(&mut b, name, Type::PTR, attribute);
    }
    check("attributes_captures", b);
}

fn memory(
    argmem: AttributeMemoryEffect,
    inaccessiblemem: AttributeMemoryEffect,
    other: AttributeMemoryEffect,
) -> Attribute {
    Attribute::Memory(AttributeMemory {
        argmem,
        inaccessiblemem,
        other,
        _padding: 0,
    })
}

#[test]
fn attributes_memory_other() {
    use AttributeMemoryEffect::{None, Read, Readwrite, Write};
    let mut b = init("attributes_memory_other");
    declare_fn(&mut b, "f_memory_read", memory(Read, Read, Read));
    declare_fn(
        &mut b,
        "f_memory_readwrite",
        memory(Readwrite, Readwrite, Readwrite),
    );
    declare_fn(&mut b, "f_memory_mixed", memory(Read, None, Write));
    check("attributes_memory_other", b);
}

#[test]
fn attributes_initializes() {
    let mut b = init("attributes_initializes");
    let ranges = b.initializes_ranges(&[[0, 4]]);
    declare_param(
        &mut b,
        "p_initializes_one",
        Type::PTR,
        Attribute::Initializes(ranges),
    );
    let ranges = b.initializes_ranges(&[[-16, -8], [0, 4], [8, 24]]);
    declare_param(
        &mut b,
        "p_initializes_many",
        Type::PTR,
        Attribute::Initializes(ranges),
    );
    let ranges = b.initializes_ranges(&[[i64::MIN, i64::MAX]]);
    declare_param(
        &mut b,
        "p_initializes_widest",
        Type::PTR,
        Attribute::Initializes(ranges),
    );
    let ranges = b.initializes_ranges(&[[0, 4]]);
    declare_param(
        &mut b,
        "p_initializes_one_again",
        Type::PTR,
        Attribute::Initializes(ranges),
    );
    check("attributes_initializes", b);
}

#[test]
fn attributes_dead_on_return() {
    let mut b = init("attributes_dead_on_return");
    declare_param(
        &mut b,
        "p_dead_on_return",
        Type::PTR,
        Attribute::DeadOnReturn(None),
    );
    check("attributes_dead_on_return", b);
}

#[test]
fn attributes_range() {
    use num_bigint::BigInt;
    let mut b = init("attributes_range");
    let range = |b: &mut Builder, ty: Type, lower: BigInt, upper: BigInt| {
        Attribute::Range([b.int_const(ty, lower), b.int_const(ty, upper)])
    };
    let attribute = range(&mut b, Type::I8, 0.into(), 10.into());
    declare_param(&mut b, "p_range_i8", Type::I8, attribute);
    let attribute = range(&mut b, Type::I32, (-5).into(), 5.into());
    declare_param(&mut b, "p_range_negative", Type::I32, attribute);
    let attribute = range(&mut b, Type::I8, 100.into(), (-100).into());
    declare_param(&mut b, "p_range_wrapping", Type::I8, attribute);
    declare_param(
        &mut b,
        "p_range_i1",
        Type::I1,
        Attribute::Range([Constant::FALSE, Constant::TRUE]),
    );
    let attribute = range(&mut b, Type::I64, i64::MIN.into(), i64::MAX.into());
    declare_param(&mut b, "p_range_i64", Type::I64, attribute);
    let vector = b.vector_type(TypeVectorKind::Normal, 4, Type::I32);
    let attribute = range(&mut b, Type::I32, 1.into(), 100.into());
    declare_param(&mut b, "p_range_vector", vector, attribute);
    let attribute = range(
        &mut b,
        Type::I128,
        -(BigInt::from(1) << 100u32),
        (BigInt::from(1) << 120u32) + 5,
    );
    declare_param(&mut b, "p_range_i128", Type::I128, attribute);
    let int100 = b.int_type(100);
    let attribute = range(&mut b, int100, (-1).into(), 7.into());
    declare_param(&mut b, "p_range_i100", int100, attribute);
    let attribute = range(&mut b, Type::I16, 1.into(), 256.into());
    declare_ret(&mut b, "r_range_i16", Type::I16, attribute);
    check("attributes_range", b);
}

#[test]
fn attributes_return() {
    let mut b = init("attributes_return");
    for (name, ty, attribute) in [
        ("r_zeroext", Type::I1, Attribute::Zeroext),
        ("r_signext", Type::I16, Attribute::Signext),
        ("r_noext", Type::I16, Attribute::Noext),
        ("r_inreg", Type::I32, Attribute::Inreg),
        ("r_noalias", Type::PTR, Attribute::Noalias),
        ("r_nonnull", Type::PTR, Attribute::Nonnull),
        (
            "r_dereferenceable",
            Type::PTR,
            Attribute::Dereferenceable(16),
        ),
        (
            "r_dereferenceable_or_null",
            Type::PTR,
            Attribute::DereferenceableOrNull(32),
        ),
        ("r_align", Type::PTR, Attribute::Align(align(64))),
        ("r_noundef", Type::I64, Attribute::Noundef),
        (
            "r_nofpclass",
            Type::DOUBLE,
            Attribute::Nofpclass(AttributeFpClass::ALL),
        ),
    ] {
        declare_ret(&mut b, name, ty, attribute);
    }
    check("attributes_return", b);
}

#[test]
fn attributes_function() {
    use AttributeMemoryEffect::{None, Read, Readwrite, Write};
    let mut b = init("attributes_function");
    let simple = [
        ("f_alignstack", Attribute::Alignstack(align(16))),
        ("f_alwaysinline", Attribute::Alwaysinline),
        ("f_cold", Attribute::Cold),
        ("f_convergent", Attribute::Convergent),
        (
            "f_disable_sanitizer_instrumentation",
            Attribute::DisableSanitizerInstrumentation,
        ),
        ("f_fn_ret_thunk_extern", Attribute::FnRetThunkExtern),
        ("f_hot", Attribute::Hot),
        ("f_inlinehint", Attribute::Inlinehint),
        ("f_memory_none", memory(None, None, None)),
        ("f_memory_argmem_readwrite", memory(Readwrite, None, None)),
        ("f_memory_inaccessible_write", memory(None, Write, None)),
        (
            "f_memory_argmem_inaccessible",
            memory(Read, Readwrite, None),
        ),
        ("f_minsize", Attribute::Minsize),
        ("f_naked", Attribute::Naked),
        ("f_nobuiltin", Attribute::Nobuiltin),
        ("f_nocallback", Attribute::Nocallback),
        ("f_nodivergencesource", Attribute::Nodivergencesource),
        ("f_noduplicate", Attribute::Noduplicate),
        ("f_nofree", Attribute::Nofree),
        ("f_noimplicitfloat", Attribute::Noimplicitfloat),
        ("f_noinline", Attribute::Noinline),
        ("f_nomerge", Attribute::Nomerge),
        ("f_nonlazybind", Attribute::Nonlazybind),
        ("f_noprofile", Attribute::Noprofile),
        ("f_skipprofile", Attribute::Skipprofile),
        ("f_noredzone", Attribute::Noredzone),
        ("f_noreturn", Attribute::Noreturn),
        ("f_norecurse", Attribute::Norecurse),
        ("f_willreturn", Attribute::Willreturn),
        ("f_nosync", Attribute::Nosync),
        ("f_nounwind", Attribute::Nounwind),
        ("f_nosanitize_bounds", Attribute::NosanitizeBounds),
        ("f_nosanitize_coverage", Attribute::NosanitizeCoverage),
        ("f_null_pointer_is_valid", Attribute::NullPointerIsValid),
        ("f_optdebug", Attribute::Optdebug),
        ("f_optforfuzzing", Attribute::Optforfuzzing),
        ("f_optsize", Attribute::Optsize),
        ("f_returns_twice", Attribute::ReturnsTwice),
        ("f_safestack", Attribute::Safestack),
        ("f_sanitize_address", Attribute::SanitizeAddress),
        ("f_sanitize_memory", Attribute::SanitizeMemory),
        ("f_sanitize_thread", Attribute::SanitizeThread),
        ("f_sanitize_hwaddress", Attribute::SanitizeHwaddress),
        ("f_sanitize_memtag", Attribute::SanitizeMemtag),
        ("f_sanitize_realtime", Attribute::SanitizeRealtime),
        (
            "f_sanitize_realtime_blocking",
            Attribute::SanitizeRealtimeBlocking,
        ),
        ("f_sanitize_alloc_token", Attribute::SanitizeAllocToken),
        (
            "f_speculative_load_hardening",
            Attribute::SpeculativeLoadHardening,
        ),
        ("f_speculatable", Attribute::Speculatable),
        ("f_ssp", Attribute::Ssp),
        ("f_sspstrong", Attribute::Sspstrong),
        ("f_sspreq", Attribute::Sspreq),
        ("f_strictfp", Attribute::Strictfp),
        ("f_uwtable_sync", Attribute::Uwtable(AttributeUwTable::Sync)),
        (
            "f_uwtable_async",
            Attribute::Uwtable(AttributeUwTable::Async),
        ),
        ("f_nocf_check", Attribute::NocfCheck),
        ("f_shadowcallstack", Attribute::Shadowcallstack),
        ("f_mustprogress", Attribute::Mustprogress),
        (
            "f_vscale_range",
            Attribute::VscaleRange(AttributeVScaleRange {
                min: Alignment::from_byte_units(1),
                max: Alignment::from_byte_units(16),
                _padding: 0,
            }),
        ),
        (
            "f_vscale_range_unbounded",
            Attribute::VscaleRange(AttributeVScaleRange {
                min: Alignment::from_byte_units(2),
                max: Alignment::DEFAULT,
                _padding: 0,
            }),
        ),
        ("f_nocreateundeforpoison", Attribute::Nocreateundeforpoison),
    ];
    for (name, attribute) in simple {
        declare_fn(&mut b, name, attribute);
    }
    for (name, kind, value) in [
        ("f_string_key_value", "target-cpu", Some("x86-64")),
        ("f_string_key_only", "no-trapping-math", Option::None),
        ("f_string_escaped", "odd \"key\"", Some("odd\\value")),
    ] {
        let kind = b.string(kind.as_bytes());
        let value = match value {
            Some(value) => b.string(value.as_bytes()),
            Option::None => String::EMPTY,
        };
        declare_fn(
            &mut b,
            name,
            Attribute::String(AttributeString { kind, value }),
        );
    }

    let optnone = declare_taking(&mut b, "f_optnone", &[]);
    let mut optnone_attrs = [b.attr(Attribute::Optnone), b.attr(Attribute::Noinline)];
    let optnone_attrs = b.attrs(&mut optnone_attrs);
    let attributes = b.fn_attrs(&[optnone_attrs]);
    optnone.set_attributes(attributes, &mut b);

    for (name, params, num_elems) in [
        (
            "f_allocsize_one",
            &[Type::I64][..],
            AttributeAllocSize::NONE,
        ),
        ("f_allocsize_two", &[Type::I64, Type::I64][..], 1),
    ] {
        let ty = b.fn_type(Type::PTR, params, TypeFunctionKind::Normal);
        let name = s(&mut b, name);
        let f = b.add_function(ty, name, AddrSpace::DEFAULT);
        let mut attrs = [b.attr(Attribute::Allocsize(AttributeAllocSize {
            elem_size: 0,
            num_elems,
        }))];
        let attrs = b.attrs(&mut attrs);
        let attributes = b.fn_attrs(&[attrs]);
        f.set_attributes(attributes, &mut b);
    }

    let jumptable = declare_taking(&mut b, "f_jumptable", &[]);
    jumptable.set_unnamed_addr(UnnamedAddr::UnnamedAddr, &mut b);
    let mut jumptable_attrs = [b.attr(Attribute::Jumptable)];
    let jumptable_attrs = b.attrs(&mut jumptable_attrs);
    let attributes = b.fn_attrs(&[jumptable_attrs]);
    jumptable.set_attributes(attributes, &mut b);

    let many = declare_taking(&mut b, "f_many", &[]);
    let frame_pointer = b.string(b"frame-pointer");
    let all = b.string(b"all");
    let mut many_attrs = [
        b.attr(Attribute::Nounwind),
        b.attr(Attribute::Uwtable(AttributeUwTable::Async)),
        b.attr(memory(Read, None, None)),
        b.attr(Attribute::String(AttributeString {
            kind: frame_pointer,
            value: all,
        })),
        b.attr(Attribute::Willreturn),
    ];
    let many_attrs = b.attrs(&mut many_attrs);
    let attributes = b.fn_attrs(&[many_attrs]);
    many.set_attributes(attributes, &mut b);
    let same = declare_taking(&mut b, "f_many_again", &[]);
    let attributes = many.ptr_const(&b).attributes;
    same.set_attributes(attributes, &mut b);
    check("attributes_function", b);
}

#[test]
fn attributes_function_not_in_llvm22() {
    let mut b = init("attributes_function_not_in_llvm22");
    declare_fn(&mut b, "f_nooutline", Attribute::Nooutline);
    check("attributes_function_not_in_llvm22", b);
}

#[test]
fn attributes_allockind() {
    let mut b = init("attributes_allockind");
    let kind = |alloc, uninitialized, free| {
        Attribute::Allockind(AttributeAllocKind {
            alloc,
            realloc: false,
            free,
            uninitialized,
            zeroed: false,
            aligned: false,
            _padding: 0,
        })
    };
    declare_fn(&mut b, "f_allockind_alloc", kind(true, true, false));
    declare_fn(&mut b, "f_allockind_free", kind(false, false, true));
    check("attributes_allockind", b);
}

// constants.zig

#[test]
fn constants_int() {
    let mut b = init("constants_int");
    global(&mut b, "i1_false", Constant::FALSE);
    global(&mut b, "i1_true", Constant::TRUE);
    let i7 = b.int_type(7);
    let ints: [(&str, Type, BigInt); 14] = [
        ("i1_one", Type::I1, 1.into()),
        ("i8_min", Type::I8, (-128).into()),
        ("i8_max", Type::I8, 127.into()),
        ("i8_255", Type::I8, 255.into()),
        ("i16_neg", Type::I16, (-12345).into()),
        ("i29_val", Type::I29, 0x1234567.into()),
        ("i32_zero", Type::NONE, 0.into()),
        ("i32_one", Type::NONE, 1.into()),
        ("i32_min", Type::I32, i32::MIN.into()),
        ("i32_max_u", Type::I32, u32::MAX.into()),
        ("i64_min", Type::I64, i64::MIN.into()),
        ("i64_max", Type::I64, i64::MAX.into()),
        ("i64_typed", Type::I64, 0xdeadbeefcafebabe_u64.into()),
        ("i80_val", Type::I80, (-1).into()),
    ];
    for (name, ty, value) in ints {
        let c = match name {
            "i32_zero" => Constant::ZERO,
            "i32_one" => Constant::ONE,
            _ => b.int_const(ty, value),
        };
        global(&mut b, name, c);
    }
    let c = b.int_const(i7, 63);
    global(&mut b, "i7_val", c);
    check("constants_int", b);
}

#[test]
fn constants_bigint() {
    let mut b = init("constants_bigint");
    let i65 = b.int_type(65);
    let i256 = b.int_type(256);
    let i1024 = b.int_type(1024);
    let i4096 = b.int_type(4096);
    let i200 = b.int_type(200);
    let two_pow_1000 = BigInt::from(1) << 1000u32;
    let cases: [(&str, Type, BigInt); 11] = [
        ("i128_max", Type::I128, i128::MAX.into()),
        ("i128_min", Type::I128, i128::MIN.into()),
        ("i65_two_pow_64", i65, BigInt::from(1) << 64u32),
        ("i65_minus_one", i65, (-1).into()),
        (
            "i256_pattern",
            i256,
            BigInt::parse_bytes(
                b"0123456789abcdeffedcba98765432100f1e2d3c4b5a69788796a5b4c3d2e1f0",
                16,
            )
            .unwrap(),
        ),
        (
            "i256_negative",
            i256,
            -BigInt::parse_bytes(b"0123456789abcdeffedcba98765432100f1e2d3c4b5a6978", 16).unwrap(),
        ),
        ("i1024_two_pow_1000", i1024, two_pow_1000.clone()),
        ("i1024_minus_two_pow_1000", i1024, -two_pow_1000),
        ("i4096_zero", i4096, 0.into()),
        (
            "i128_literal",
            Type::I128,
            0x7fff_ffff_ffff_ffff_0000_0000_0000_0001_i128.into(),
        ),
        ("i200_literal", i200, -(BigInt::from(1) << 112u32)),
    ];
    for (name, ty, value) in cases {
        let c = b.big_int_const(ty, &value);
        global(&mut b, name, c);
    }
    check("constants_bigint", b);
}

#[test]
fn constants_half() {
    let mut b = init("constants_half");
    for (name, bits) in [
        ("h_one", 0x3c00),
        ("h_neg_zero", 0x8000),
        ("h_inf", 0x7c00),
        ("h_neg_inf", 0xfc00),
        ("h_qnan", 0x7e00),
        ("h_snan", 0x7c01),
        ("h_denorm", 0x0001),
        ("h_max", 0x7bff),
    ] {
        let c = b.half_const(bits);
        global(&mut b, name, c);
    }
    check("constants_half", b);
}

#[test]
fn constants_float() {
    let mut b = init("constants_float");
    for (name, value) in [
        ("f_one", 1.0),
        ("f_tenth", 0.1),
        ("f_neg", -1234.5),
        ("f_neg_zero", -0.0),
        ("f_inf", f32::INFINITY),
        ("f_neg_inf", f32::NEG_INFINITY),
        ("f_qnan", f32::from_bits(0x7fc0_0000)),
        ("f_nan_payload", f32::from_bits(0x7fc0_1234)),
        ("f_snan", f32::from_bits(0x7f80_0001)),
        ("f_neg_nan", f32::from_bits(0xffc0_0000)),
        ("f_denorm_min", f32::from_bits(0x0000_0001)),
        ("f_max", f32::from_bits(0x7f7f_ffff)),
    ] {
        let c = b.float_const(value);
        global(&mut b, name, c);
    }
    check("constants_float", b);
}

#[test]
fn constants_double() {
    let mut b = init("constants_double");
    for (name, value) in [
        ("d_one", 1.0),
        ("d_tenth", 0.1),
        ("d_big", 1.0e300),
        ("d_neg_zero", -0.0),
        ("d_inf", f64::INFINITY),
        ("d_neg_inf", f64::NEG_INFINITY),
        ("d_qnan", f64::from_bits(0x7ff8_0000_0000_0000)),
        ("d_snan", f64::from_bits(0x7ff0_0000_0000_0001)),
        ("d_denorm_min", f64::from_bits(1)),
        ("d_max", f64::from_bits(0x7fef_ffff_ffff_ffff)),
    ] {
        let c = b.double_const(value);
        global(&mut b, name, c);
    }
    check("constants_double", b);
}

#[test]
fn constants_fp128() {
    let mut b = init("constants_fp128");
    for (name, bits) in [
        ("q_one", 0x3fff_0000_0000_0000_0000_0000_0000_0000_u128),
        ("q_third", 0x3ffd_5555_5555_5555_5555_5555_5555_5555),
        ("q_neg_zero", 0x8000_0000_0000_0000_0000_0000_0000_0000),
        ("q_inf", 0x7fff_0000_0000_0000_0000_0000_0000_0000),
        ("q_nan", 0x7fff_8000_0000_0000_0000_0000_0000_0000),
        ("q_denorm_min", 1),
    ] {
        let c = b.fp128_const(bits);
        global(&mut b, name, c);
    }
    check("constants_fp128", b);
}

#[test]
fn constants_x86_fp80() {
    let mut b = init("constants_x86_fp80");
    for (name, bits) in [
        ("x_one", 0x3fff_8000_0000_0000_0000_u128),
        ("x_neg_two", 0xc000_8000_0000_0000_0000),
        ("x_neg_zero", 0x8000_0000_0000_0000_0000),
        ("x_inf", 0x7fff_8000_0000_0000_0000),
        ("x_nan", 0x7fff_c000_0000_0000_0000),
        ("x_denorm_min", 1),
    ] {
        let c = b.x86_fp80_const(bits);
        global(&mut b, name, c);
    }
    check("constants_x86_fp80", b);
}

#[test]
fn constants_ppc_fp128() {
    let mut b = init("constants_ppc_fp128");
    for (name, value) in [
        ("p_one", [1.0, 0.0]),
        ("p_sum", [1.0, 1.0e-20]),
        ("p_neg_zero", [-0.0, 0.0]),
        ("p_inf", [f64::INFINITY, 0.0]),
        ("p_nan", [f64::from_bits(0x7ff8_0000_0000_0000), 0.0]),
    ] {
        let c = b.ppc_fp128_const(value);
        global(&mut b, name, c);
    }
    check("constants_ppc_fp128", b);
}

#[test]
fn constants_special() {
    let mut b = init("constants_special");
    let s_ty = b.struct_type(TypeStructureKind::Normal, &[Type::I32, Type::PTR]);
    let a_ty = b.array_type(3, Type::I16);
    let v_ty = b.vector_type(TypeVectorKind::Normal, 4, Type::FLOAT);
    let ptr_as1 = b.ptr_type(AddrSpace(1));
    let i256 = b.int_type(256);
    let c = b.null_const(Type::PTR);
    global(&mut b, "null_ptr", c);
    let c = b.null_const(ptr_as1);
    global(&mut b, "null_ptr_as1", c);
    let c = b.undef_const(Type::I32);
    global(&mut b, "undef_i32", c);
    let c = b.undef_const(s_ty);
    global(&mut b, "undef_struct", c);
    let c = b.poison_const(Type::I64);
    global(&mut b, "poison_i64", c);
    let c = b.poison_const(v_ty);
    global(&mut b, "poison_vector", c);
    for (name, ty) in [
        ("zero_i8", Type::I8),
        ("zero_double", Type::DOUBLE),
        ("zero_ptr", Type::PTR),
        ("zero_struct", s_ty),
        ("zero_array", a_ty),
        ("zero_vector", v_ty),
        ("zero_i256", i256),
        ("zero_fp128", Type::FP128),
    ] {
        let c = b.zero_init_const(ty);
        global(&mut b, name, c);
    }
    check("constants_special", b);
}

#[test]
fn constants_none() {
    let mut b = init("constants_none");
    let c = b.none_const(Type::TOKEN);
    global(&mut b, "token_none", c);
    check("constants_none", b);
}

// debug.zig

#[test]
fn debug_tuple_none_entries() {
    let mut b = init("debug_tuple_none_entries");
    let a = ms(&mut b, "a").to_metadata().to_optional();
    let none = MetadataOptional::NONE;
    let tuple = b.metadata_tuple_optionals(&[none, a, none, none]);
    let name = b.string(b"with_nulls");
    b.add_named_metadata(name, &[tuple]);
    check("debug_tuple_none_entries", b);
}

// instructions.zig

#[test]
fn inst_br_weights() {
    let mut b = init("inst_br_weights");
    let ty = b.fn_type(Type::I32, &[Type::I1, Type::I1], TypeFunctionKind::Normal);
    let name = s(&mut b, "weighted");
    let f = b.add_function(ty, name, AddrSpace::DEFAULT);
    let mut wip = WipFunction::init(
        &mut b,
        WipFunctionInitOptions {
            function: f,
            strip: false,
        },
    );
    let entry = wip.block(0, b"entry");
    let b1 = wip.block(1, b"b1");
    let exit = wip.block(2, b"exit");
    let other = wip.block(1, b"other");
    let at = |block| WipFunctionCursor {
        block,
        instruction: 0,
    };
    wip.cursor = at(entry);
    let (a0, a1) = (wip.arg(0), wip.arg(1));
    wip.br_cond(a0, b1, exit, WipFunctionBrCondWeights::ThenLikely);
    wip.cursor = at(b1);
    wip.br_cond(a1, other, exit, WipFunctionBrCondWeights::ElseLikely);
    wip.cursor = at(other);
    let one = wip.builder.int_value(Type::I32, 1);
    wip.ret(one);
    wip.cursor = at(exit);
    let zero = wip.builder.int_value(Type::I32, 0);
    wip.ret(zero);
    wip.finish();
    wip.deinit();
    check("inst_br_weights", b);
}

// Cases for the Roc additions (module.zig, instructions.zig, debug.zig).
// Every call is made in Zig's evaluation order (arguments left to right,
// inner calls first), since interning order shows in the bitcode.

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

#[test]
fn module_custom_triple_layout() {
    let mut b = init_with(
        b"module_custom_triple_layout",
        b"wasm32-unknown-unknown",
        b"e-m:e-p:32:32-i64:64-n8:16:32-S128",
        false,
    );
    let name = s(&mut b, "p");
    let v = b.add_variable(name, Type::PTR, AddrSpace::DEFAULT);
    let null = b.null_const(Type::PTR);
    v.set_initializer(null, &mut b);
    check("module_custom_triple_layout", b);
}

#[test]
fn module_asm_multiple() {
    let mut b = init("module_asm_multiple");
    b.finish_module_asm(b".section .text.first".to_vec());
    b.finish_module_asm(b".ascii \"quote\\\"d\"\n".to_vec());
    b.finish_module_asm(b"  nop\n  nop".to_vec());
    check("module_asm_multiple", b);
}

/// One comdat named like the variable it holds (`module_comdat_any` ...
/// `module_comdat_samesize`). `ty` and `value` build the variable's type and
/// initializer at the points the Zig case does.
fn comdat_case(
    case: &str,
    name: &str,
    kind: ComdatSelectionKind,
    linkage: Option<Linkage>,
    ty: impl FnOnce(&mut Builder) -> Type,
    value: impl FnOnce(&mut Builder) -> Constant,
) {
    let mut b = init(case);
    let name = s(&mut b, name);
    let comdat = b.add_comdat(name, kind);
    let ty = ty(&mut b);
    let v = b.add_variable(name, ty, AddrSpace::DEFAULT);
    let value = value(&mut b);
    v.set_initializer(value, &mut b);
    if let Some(linkage) = linkage {
        global_of(&mut b, v).set_linkage(linkage, &mut b);
    }
    v.set_comdat(comdat, &mut b);
    check(case, b);
}

#[test]
fn module_comdat_any() {
    comdat_case(
        "module_comdat_any",
        "shared_any",
        ComdatSelectionKind::Any,
        Some(Linkage::LinkonceOdr),
        |_| Type::I32,
        |b| b.int_const(Type::I32, 1),
    );
}

#[test]
fn module_comdat_exactmatch() {
    comdat_case(
        "module_comdat_exactmatch",
        "shared_exact",
        ComdatSelectionKind::Exactmatch,
        Some(Linkage::LinkonceOdr),
        |_| Type::I32,
        |b| b.int_const(Type::I32, 2),
    );
}

#[test]
fn module_comdat_largest() {
    comdat_case(
        "module_comdat_largest",
        "shared_largest",
        ComdatSelectionKind::Largest,
        Some(Linkage::WeakOdr),
        |b| b.array_type(4, Type::I32),
        |b| {
            let ty = b.array_type(4, Type::I32);
            b.zero_init_const(ty)
        },
    );
}

#[test]
fn module_comdat_nodeduplicate() {
    comdat_case(
        "module_comdat_nodeduplicate",
        "shared_nodedup",
        ComdatSelectionKind::Nodeduplicate,
        None,
        |_| Type::I64,
        |b| b.int_const(Type::I64, 3),
    );
}

#[test]
fn module_comdat_samesize() {
    comdat_case(
        "module_comdat_samesize",
        "shared_samesize",
        ComdatSelectionKind::Samesize,
        Some(Linkage::LinkonceOdr),
        |_| Type::I16,
        |b| b.int_const(Type::I16, 4),
    );
}

#[test]
fn module_comdat_groups() {
    let mut b = init("module_comdat_groups");
    let group_name = s(&mut b, "group");
    let group = b.add_comdat(group_name, ComdatSelectionKind::Any);
    let quoted_name = s(&mut b, "needs quoting");
    let quoted = b.add_comdat(quoted_name, ComdatSelectionKind::Any);

    let name = s(&mut b, "group_data");
    let data = b.add_variable(name, Type::I32, AddrSpace::DEFAULT);
    let seven = b.int_const(Type::I32, 7);
    data.set_initializer(seven, &mut b);
    global_of(&mut b, data).set_linkage(Linkage::LinkonceOdr, &mut b);
    data.set_comdat(group, &mut b);

    let name = s(&mut b, "quoted_data");
    let quoted_data = b.add_variable(name, Type::I8, AddrSpace::DEFAULT);
    let one = b.int_const(Type::I8, 1);
    quoted_data.set_initializer(one, &mut b);
    global_of(&mut b, quoted_data).set_linkage(Linkage::LinkonceOdr, &mut b);
    quoted_data.set_comdat(quoted, &mut b);

    let f_name = s(&mut b, "group_fn");
    let f_comdat = b.add_comdat(f_name, ComdatSelectionKind::Any);
    let ty = void_fn(&mut b);
    let f = b.add_function(ty, f_name, AddrSpace::DEFAULT);
    f.set_linkage(Linkage::LinkonceOdr, &mut b);
    f.set_comdat(f_comdat, &mut b);
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    wip.ret_void();
    wip.finish();
    wip.deinit();

    let ty = b.fn_type(Type::I32, &[], TypeFunctionKind::Normal);
    let name = s(&mut b, "group_member_fn");
    let g = b.add_function(ty, name, AddrSpace::DEFAULT);
    g.set_linkage(Linkage::LinkonceOdr, &mut b);
    g.set_comdat(group, &mut b);
    let mut wip = wip_init(&mut b, g);
    wip.cursor = at(wip.block(0, b"entry"));
    let zero = wip.builder.int_value(Type::I32, 0);
    wip.ret(zero);
    wip.finish();
    wip.deinit();
    check("module_comdat_groups", b);
}

#[test]
fn inst_alloca_in_entry() {
    let mut b = init("inst_alloca_in_entry");
    let ty = b.fn_type(Type::I32, &[Type::I1], TypeFunctionKind::Normal);
    let name = s(&mut b, "entry_allocas");
    let f = b.add_function(ty, name, AddrSpace::DEFAULT);
    let mut wip = wip_init(&mut b, f);
    let entry = wip.block(0, b"entry");
    let then = wip.block(1, b"then");
    let join = wip.block(2, b"join");
    let normal = MemoryAccessKind::Normal;
    let default = Alignment::DEFAULT;
    let addr_space = AddrSpace::DEFAULT;
    wip.cursor = at(entry);
    let first = wip.alloca_in_entry(
        Type::I32,
        Value::NONE,
        Alignment::from_byte_units(4),
        addr_space,
        b"first",
    );
    let one = wip.builder.int_value(Type::I32, 1);
    wip.store(normal, one, first, default);
    wip.flush_entry_allocas();
    let second = wip.alloca_in_entry(
        Type::I64,
        Value::NONE,
        Alignment::from_byte_units(8),
        addr_space,
        b"second",
    );
    let cond = wip.arg(0);
    wip.br_cond(cond, then, join, WipFunctionBrCondWeights::None);
    wip.cursor = at(then);
    let four = wip.builder.int_value(Type::I32, 4);
    let third = wip.alloca_in_entry(Type::I8, four, default, addr_space, b"third");
    let three = wip.builder.int_value(Type::I8, 3);
    wip.store(normal, three, third, default);
    let two = wip.builder.int_value(Type::I64, 2);
    wip.store(normal, two, second, default);
    wip.br(join);
    wip.cursor = at(join);
    let fourth = wip.alloca_in_entry(
        Type::I16,
        Value::NONE,
        Alignment::from_byte_units(2),
        addr_space,
        b"fourth",
    );
    let four = wip.builder.int_value(Type::I16, 4);
    wip.store(normal, four, fourth, default);
    let r = wip.load(
        normal,
        Type::I32,
        first,
        Alignment::from_byte_units(4),
        b"r",
    );
    wip.ret(r);
    wip.finish();
    wip.deinit();
    check("inst_alloca_in_entry", b);
}

#[test]
fn inst_open_phi() {
    let mut b = init("inst_open_phi");
    let ty = b.fn_type(Type::I32, &[Type::I32], TypeFunctionKind::Normal);
    let name = s(&mut b, "count_down");
    let f = b.add_function(ty, name, AddrSpace::DEFAULT);
    let mut wip = wip_init(&mut b, f);
    let entry = wip.block(0, b"entry");
    let loop_ = wip.block(0, b"loop");
    let exit = wip.block(1, b"exit");
    wip.cursor = at(entry);
    wip.br(loop_);
    wip.cursor = at(loop_);
    let counter = wip.open_phi(Type::I32, b"counter");
    let acc = wip.open_phi(Type::I32, b"acc");
    let one = wip.builder.int_value(Type::I32, 1);
    let next = wip.bin(
        FunctionInstructionTag::Sub,
        counter.to_value(),
        one,
        b"next",
    );
    let acc_next = wip.bin(
        FunctionInstructionTag::Add,
        acc.to_value(),
        counter.to_value(),
        b"acc_next",
    );
    let zero = wip.builder.int_value(Type::I32, 0);
    let done = wip.icmp(IntegerCondition::Eq, next, zero, b"done");
    wip.br_cond(done, exit, loop_, WipFunctionBrCondWeights::None);
    let arg = wip.arg(0);
    counter.finish_open(&[arg, next], &[entry, loop_], &mut wip);
    let zero = wip.builder.int_value(Type::I32, 0);
    acc.finish_open(&[zero, acc_next], &[entry, loop_], &mut wip);
    wip.cursor = at(exit);
    wip.ret(acc_next);
    wip.finish();
    wip.deinit();
    check("inst_open_phi", b);
}

#[test]
fn inst_phi_self_reference() {
    let mut b = init("inst_phi_self_reference");
    let ty = b.fn_type(Type::I32, &[Type::I32, Type::I1], TypeFunctionKind::Normal);
    let name = s(&mut b, "self_phi");
    let f = b.add_function(ty, name, AddrSpace::DEFAULT);
    let mut wip = wip_init(&mut b, f);
    let entry = wip.block(0, b"entry");
    let loop_ = wip.block(2, b"loop");
    let exit = wip.block(1, b"exit");
    wip.cursor = at(entry);
    wip.br(loop_);
    wip.cursor = at(loop_);
    let same = wip.phi(Type::I32, b"same");
    let arg = wip.arg(0);
    same.finish(&[arg, same.to_value()], &[entry, loop_], &mut wip);
    let cond = wip.arg(1);
    wip.br_cond(cond, loop_, exit, WipFunctionBrCondWeights::None);
    wip.cursor = at(exit);
    wip.ret(same.to_value());
    wip.finish();
    wip.deinit();
    check("inst_phi_self_reference", b);
}

#[test]
fn inst_block_order() {
    let mut b = init("inst_block_order");
    let ty = b.fn_type(Type::I32, &[Type::I1, Type::I32], TypeFunctionKind::Normal);
    let name = s(&mut b, "reordered");
    let f = b.add_function(ty, name, AddrSpace::DEFAULT);
    let mut wip = wip_init(&mut b, f);
    let entry = wip.block(0, b"entry");
    let exit = wip.block(2, b"exit");
    let orphan = wip.block(0, b"orphan");
    let right = wip.block(1, b"right");
    let left = wip.block(1, b"left");
    wip.cursor = at(entry);
    let cond = wip.arg(0);
    wip.br_cond(cond, left, right, WipFunctionBrCondWeights::None);
    wip.cursor = at(left);
    let arg = wip.arg(1);
    let one = wip.builder.int_value(Type::I32, 1);
    let l = wip.bin(FunctionInstructionTag::Add, arg, one, b"l");
    wip.br(exit);
    wip.cursor = at(right);
    let arg = wip.arg(1);
    let one = wip.builder.int_value(Type::I32, 1);
    let r = wip.bin(FunctionInstructionTag::Sub, arg, one, b"r");
    wip.br(exit);
    wip.cursor = at(orphan);
    wip.unreachable();
    wip.cursor = at(exit);
    let merged = wip.phi(Type::I32, b"merged");
    merged.finish(&[l, r], &[left, right], &mut wip);
    wip.ret(merged.to_value());
    wip.finish();
    wip.deinit();
    check("inst_block_order", b);
}

#[test]
fn inst_vector() {
    let mut b = init("inst_vector");
    let normal = TypeVectorKind::Normal;
    let v4 = b.vector_type(normal, 4, Type::FLOAT);
    let ty = b.fn_type(
        Type::VOID,
        &[v4, v4, Type::FLOAT, Type::I32, Type::PTR],
        TypeFunctionKind::Normal,
    );
    let name = s(&mut b, "vectors");
    let f = b.add_function(ty, name, AddrSpace::DEFAULT);
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let store = |wip: &mut WipFunction<'_>, val: Value, ptr: Value| {
        wip.store(MemoryAccessKind::Normal, val, ptr, Alignment::DEFAULT);
    };
    let out = wip.arg(4);
    let (a0, a1, a2, a3) = (wip.arg(0), wip.arg(1), wip.arg(2), wip.arg(3));
    let elem = wip.extract_element(a0, a3, b"elem");
    let two = wip.builder.int_value(Type::I64, 2);
    let elem_const = wip.extract_element(a0, two, b"elem2");
    store(&mut wip, elem, out);
    store(&mut wip, elem_const, out);
    let one = wip.builder.int_value(Type::I32, 1);
    let inserted = wip.insert_element(a0, a2, one, b"inserted");
    store(&mut wip, inserted, out);
    let v8i32 = wip.builder.vector_type(normal, 8, Type::I32);
    let lanes: Vec<Constant> = [0, 4, 1, 5, 2, 6, 3, 7]
        .into_iter()
        .map(|lane| wip.builder.int_const(Type::I32, lane))
        .collect();
    let mask8 = wip.builder.vector_value(v8i32, &lanes);
    let interleaved = wip.shuffle_vector(a0, a1, mask8, b"interleaved");
    store(&mut wip, interleaved, out);
    let v2i32 = wip.builder.vector_type(normal, 2, Type::I32);
    let three = wip.builder.int_const(Type::I32, 3);
    let poison = wip.builder.poison_const(Type::I32);
    let mask2 = wip.builder.vector_value(v2i32, &[three, poison]);
    let poison_v4 = wip.builder.poison_value(v4);
    let narrowed = wip.shuffle_vector(a0, poison_v4, mask2, b"narrowed");
    store(&mut wip, narrowed, out);
    let v3 = wip.builder.vector_type(normal, 3, Type::FLOAT);
    let splat = wip.splat_vector(v3, a2, b"splat");
    store(&mut wip, splat, out);
    let one = wip.builder.float_value(1.0);
    let splat_const = wip.splat_vector(v4, one, b"splat_const");
    store(&mut wip, splat_const, out);
    wip.ret_void();
    wip.finish();
    wip.deinit();
    check("inst_vector", b);
}

/// `debug.zig`'s `addDebugModuleFlags`.
fn add_debug_module_flags(b: &mut Builder) {
    let flag = |b: &mut Builder, behavior: i64, name: &str, value: i64| {
        let behavior = b.int_const(Type::I32, behavior);
        let behavior = b.metadata_constant(behavior);
        let name = ms(b, name).to_metadata();
        let value = b.int_const(Type::I32, value);
        let value = b.metadata_constant(value);
        b.metadata_tuple(&[behavior, name, value])
    };
    let debug_info_version = flag(b, 2, "Debug Info Version", 3);
    let dwarf_version = flag(b, 7, "Dwarf Version", 4);
    let name = b.string(b"llvm.module.flags");
    b.add_named_metadata(name, &[debug_info_version, dwarf_version]);
}

#[test]
fn debug_dwarf_language() {
    let target = Target::x86_64_linux_gnu();
    let mut b = Builder::init(Options {
        name: b"debug_dwarf_language",
        triple: TRIPLE,
        data_layout: DATA_LAYOUT,
        strip: false,
        dwarf_source_language: 0x49,
        ..Options::new(&target)
    });
    let filename = ms(&mut b, "main.roc");
    let directory = ms(&mut b, ".");
    let file = b.debug_file(Some(filename), Some(directory));
    let producer = ms(&mut b, "roc");
    let cu = b.debug_compile_unit(
        Some(file),
        Some(producer),
        None,
        None,
        MetadataCompileUnitOptions { optimized: false },
    );
    let name = b.string(b"llvm.dbg.cu");
    b.add_named_metadata(name, &[cu]);
    add_debug_module_flags(&mut b);
    check("debug_dwarf_language", b);
}

#[test]
fn debug_local_vars() {
    let mut b = init("debug_local_vars");
    let filename = ms(&mut b, "locals.gleam");
    let directory = ms(&mut b, "/src");
    let file = b.debug_file(Some(filename), Some(directory));
    let producer = ms(&mut b, "gleam");
    let cu = b.debug_compile_unit(
        Some(file),
        Some(producer),
        None,
        None,
        MetadataCompileUnitOptions { optimized: false },
    );
    let name = b.string(b"llvm.dbg.cu");
    b.add_named_metadata(name, &[cu]);
    add_debug_module_flags(&mut b);
    let int_name = ms(&mut b, "Int");
    let int_ty = b.debug_signed_type(Some(int_name), 64);
    let pair_name = ms(&mut b, "Pair");
    let a = ms(&mut b, "a");
    let member_a = b.debug_member_type(Some(a), None, None, 0, Some(int_ty), 64, 64, 0);
    let b_name = ms(&mut b, "b");
    let member_b = b.debug_member_type(Some(b_name), None, None, 0, Some(int_ty), 64, 64, 64);
    let fields = b.metadata_tuple(&[member_a, member_b]);
    let pair_ty = b.debug_struct_type(
        Some(pair_name),
        None,
        Some(cu),
        0,
        None,
        128,
        64,
        Some(fields),
    );
    let types = b.metadata_tuple(&[int_ty, int_ty]);
    let fn_ty = b.debug_subroutine_type(Some(types));

    let ty = b.fn_type(Type::I64, &[Type::I64], TypeFunctionKind::Normal);
    let name = s(&mut b, "locals");
    let f = b.add_function(ty, name, AddrSpace::DEFAULT);
    let sp_name = ms(&mut b, "locals");
    let sp = b.debug_subprogram(
        Some(file),
        Some(sp_name),
        None,
        5,
        5,
        Some(fn_ty),
        MetadataSubprogramOptions {
            di_flags: MetadataDIFlags {
                prototyped: true,
                ..MetadataDIFlags::default()
            },
            sp_flags: MetadataSubprogramDISPFlags {
                definition: true,
                ..MetadataSubprogramDISPFlags::default()
            },
        },
        Some(cu),
    );
    f.set_subprogram(sp, &mut b);
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let loc = |line, column| {
        DebugLocation::Location(DebugLocationLocation {
            line,
            column,
            scope: sp.to_optional(),
            inlined_at: MetadataOptional::NONE,
        })
    };
    wip.debug_location = loc(5, 1);

    // `wip.callIntrinsic(.normal, .none, id, &.{}, &.{ value, variable, expression }, "")`.
    let debug_call =
        |wip: &mut WipFunction<'_>, id, value: Value, variable: Metadata, ops: &[u32]| {
            let value = wip.debug_value(value).to_value();
            let variable = variable.to_value();
            let expression = wip.builder.debug_expression(ops).to_value();
            wip.call_intrinsic(
                FastMathKind::Normal,
                FunctionAttributes::NONE,
                id,
                &[],
                &[value, variable, expression],
                b"",
            );
        };

    let n = ms(wip.builder, "n");
    let param = wip
        .builder
        .debug_parameter(Some(n), Some(file), Some(sp), 5, Some(int_ty), 1);
    let arg = wip.arg(0);
    debug_call(&mut wip, Intrinsic::DbgValue, arg, param, &[]);

    let slot = wip.alloca(
        FunctionInstructionAllocaKind::Normal,
        Type::I64,
        Value::NONE,
        Alignment::from_byte_units(8),
        AddrSpace::DEFAULT,
        b"slot",
    );
    wip.store(
        MemoryAccessKind::Normal,
        arg,
        slot,
        Alignment::from_byte_units(8),
    );
    let slot_name = ms(wip.builder, "slot");
    let slot_var =
        wip.builder
            .debug_local_var(Some(slot_name), Some(file), Some(sp), 6, Some(int_ty));
    // Same location as the previous instruction: Roc forces a `!dbg` on
    // debug intrinsics anyway.
    debug_call(&mut wip, Intrinsic::DbgDeclare, slot, slot_var, &[]);

    let pair_struct = wip
        .builder
        .struct_type(TypeStructureKind::Normal, &[Type::I64, Type::I64]);
    let pair = wip.alloca(
        FunctionInstructionAllocaKind::Normal,
        pair_struct,
        Value::NONE,
        Alignment::from_byte_units(8),
        AddrSpace::DEFAULT,
        b"pair",
    );
    let pair_name = ms(wip.builder, "pair");
    let pair_var =
        wip.builder
            .debug_local_var(Some(pair_name), Some(file), Some(sp), 7, Some(pair_ty));
    wip.debug_location = loc(7, 3);
    debug_call(&mut wip, Intrinsic::DbgDeclare, pair, pair_var, &[]);

    let doubled = wip.bin(FunctionInstructionTag::Add, arg, arg, b"doubled");
    let doubled_name = ms(wip.builder, "doubled");
    let doubled_var =
        wip.builder
            .debug_local_var(Some(doubled_name), Some(file), Some(sp), 8, Some(int_ty));
    wip.debug_location = loc(8, 3);
    debug_call(&mut wip, Intrinsic::DbgValue, doubled, doubled_var, &[]);

    let half_name = ms(wip.builder, "half");
    let half_var =
        wip.builder
            .debug_local_var(Some(half_name), Some(file), Some(sp), 9, Some(int_ty));
    // A fragment of a 128-bit variable: DW_OP_LLVM_fragment 64 64.
    let wide_name = ms(wip.builder, "wide");
    let frag_var =
        wip.builder
            .debug_local_var(Some(wide_name), Some(file), Some(sp), 10, Some(pair_ty));
    wip.debug_location = loc(9, 3);
    let twenty_one = wip.builder.int_value(Type::I64, 21);
    debug_call(&mut wip, Intrinsic::DbgValue, twenty_one, half_var, &[]);
    debug_call(
        &mut wip,
        Intrinsic::DbgValue,
        doubled,
        frag_var,
        &[0x1000, 64, 64],
    );
    let unnamed_var = wip
        .builder
        .debug_local_var(None, Some(file), Some(sp), 11, Some(int_ty));
    // DW_OP_constu 1, DW_OP_plus
    debug_call(
        &mut wip,
        Intrinsic::DbgValue,
        doubled,
        unnamed_var,
        &[0x10, 1, 0x22],
    );

    wip.debug_location = loc(12, 3);
    wip.ret(doubled);
    wip.finish();
    wip.deinit();
    check("debug_local_vars", b);
}
