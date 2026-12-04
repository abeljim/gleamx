//! Oracle goldens for the module, globals, types, attributes, constants and
//! debug cases not covered by `golden_print.rs`: each test rebuilds one oracle
//! case (see `oracle/cases/*.zig`, same name) and compares `Builder::print`
//! byte for byte with `tests/golden/<case>.ll` and `Builder::to_bitcode` byte
//! for byte with `tests/golden/<case>.bc`, both written by the Zig reference
//! builder (`oracle/main.zig`).
//!
//! Every call is made in Zig's evaluation order (arguments left to right,
//! inner calls first), since interning order shows in the bitcode.

use std::collections::BTreeSet;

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

/// `b.addVariable(try b.strtabString(name), ty, .default)`.
fn add_var(b: &mut Builder, name: &str, ty: Type) -> VariableIndex {
    let name = s(b, name);
    b.add_variable(name, ty, AddrSpace::DEFAULT)
}

/// `b.addFunction(ty, try b.strtabString(name), .default)`.
fn add_fn(b: &mut Builder, ty: Type, name: &str) -> FunctionIndex {
    let name = s(b, name);
    b.add_function(ty, name, AddrSpace::DEFAULT)
}

/// `try v.setInitializer(try b.intConst(ty, value), &b)`.
fn set_int_init(b: &mut Builder, v: VariableIndex, ty: Type, value: i64) {
    let c = b.int_const(ty, value);
    v.set_initializer(c, b);
}

/// `constants.zig`'s `global`: `@name = global <init>` with `init`'s type.
fn global(b: &mut Builder, name: &str, init: Constant) {
    let name = s(b, name);
    let ty = init.type_of(b);
    let v = b.add_variable(name, ty, AddrSpace::DEFAULT);
    v.set_initializer(init, b);
}

fn global_of(b: &Builder, v: VariableIndex) -> GlobalIndex {
    v.ptr_const(b).global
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

/// A definition of `f` whose body is `entry: ret void`.
fn define_ret_void(b: &mut Builder, f: FunctionIndex) {
    let mut wip = wip_init(b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    wip.ret_void();
    wip.finish();
    wip.deinit();
}

fn align(bytes: u64) -> AlignmentLazy {
    AlignmentLazy::wrap(Alignment::from_byte_units(bytes))
}

/// `b.fnAttrs(&.{ ... try b.attrs(&list) ... })` with one attribute list per
/// slot, interned in order.
fn fn_attrs(b: &mut Builder, slots: &[&[Attribute]]) -> FunctionAttributes {
    let mut indices: Vec<Vec<AttributeIndex>> = Vec::new();
    for slot in slots {
        indices.push(slot.iter().map(|attribute| b.attr(*attribute)).collect());
    }
    let sets: Vec<Attributes> = indices
        .iter_mut()
        .map(|slot| {
            if slot.is_empty() {
                Attributes::NONE
            } else {
                b.attrs(slot)
            }
        })
        .collect();
    b.fn_attrs(&sets)
}

/// A `Global` with every Zig field default except `type` and `kind`.
fn default_global(type_: Type, kind: GlobalKind) -> Global {
    Global {
        linkage: Linkage::External,
        preemption: Preemption::DsoPreemptable,
        visibility: Visibility::Default,
        dll_storage_class: DllStorageClass::Default,
        unnamed_addr: UnnamedAddr::Default,
        addr_space: AddrSpace::DEFAULT,
        externally_initialized: ExternallyInitialized::Default,
        type_,
        partition: String::NONE,
        dbg: MetadataOptional::NONE,
        kind,
    }
}

// module.zig

/// The `std.Target` the `module_target_*` cases build:
/// `.{ .cpu = .baseline(arch, os), .os = tag.defaultVersionRange(arch, abi), .abi, .ofmt }`.
/// `version_range` and `features` are those values as Zig 0.17.1 computes
/// them, printed by `scripts/zig-probes/module_targets.zig` (the features are
/// every feature the baseline CPU model enables, dependencies included).
fn target(
    arch: TargetCpuArch,
    features: &[&str],
    tag: TargetOsTag,
    version_range: TargetOsVersionRange,
    abi: TargetAbi,
    ofmt: TargetObjectFormat,
) -> Target {
    Target {
        cpu: TargetCpu {
            arch,
            features: features
                .iter()
                .map(|f| f.to_string())
                .collect::<BTreeSet<_>>(),
        },
        os: TargetOs { tag, version_range },
        abi,
        ofmt,
    }
}

fn semver(min: (u32, u32, u32), max: (u32, u32, u32)) -> TargetOsVersionRange {
    TargetOsVersionRange::Semver(SemanticVersionRange {
        min: SemanticVersion::new(min.0, min.1, min.2),
        max: SemanticVersion::new(max.0, max.1, max.2),
    })
}

fn linux(glibc: (u32, u32, u32), android: u32) -> TargetOsVersionRange {
    TargetOsVersionRange::Linux(TargetOsLinuxVersionRange {
        range: SemanticVersionRange {
            min: SemanticVersion::new(5, 10, 0),
            max: SemanticVersion::new(7, 2, 0),
        },
        glibc: SemanticVersion::new(glibc.0, glibc.1, glibc.2),
        android,
    })
}

/// The body shared by the `module_target_*` cases.
fn module_target(name: &str, target: Target) {
    let mut b = Builder::init(Options {
        name: name.as_bytes(),
        strip: false,
        ..Options::new(&target)
    });
    add_var(&mut b, "x", Type::I32);
    check(name, b);
}

#[test]
fn module_target_x86_64_linux_gnu() {
    let target = target(
        TargetCpuArch::X86_64,
        &[
            "64bit",
            "cmov",
            "cx8",
            "fxsr",
            "idivq_to_divl",
            "macrofusion",
            "mmx",
            "nopl",
            "slow_3ops_lea",
            "slow_incdec",
            "sse",
            "sse2",
            "vzeroupper",
            "x87",
        ],
        TargetOsTag::Linux,
        linux((2, 31, 0), 29),
        TargetAbi::Gnu,
        TargetObjectFormat::Elf,
    );
    module_target("module_target_x86_64_linux_gnu", target);
}

#[test]
fn module_target_aarch64_macos() {
    let target = target(
        TargetCpuArch::Aarch64,
        &[
            "aes",
            "aggressive_fma",
            "alternate_sextload_cvt_f32_pattern",
            "altnzcv",
            "am",
            "arith_bcc_fusion",
            "arith_cbz_fusion",
            "ccdp",
            "ccidx",
            "ccpp",
            "complxnum",
            "contextidr_el2",
            "crc",
            "disable_latency_sched_heuristic",
            "dit",
            "dotprod",
            "el2vmsa",
            "el3",
            "flagm",
            "fp16fml",
            "fp_armv8",
            "fptoint",
            "fullfp16",
            "fuse_address",
            "fuse_aes",
            "fuse_arith_logic",
            "fuse_crypto_eor",
            "fuse_csel",
            "fuse_literals",
            "jsconv",
            "lor",
            "lse",
            "lse2",
            "max_interleave_factor_4",
            "mpam",
            "neon",
            "no_zcz_fpr64",
            "nv",
            "pan",
            "pan_rwv",
            "pauth",
            "perfmon",
            "predres",
            "ras",
            "rcpc",
            "rcpc_immo",
            "rdm",
            "sb",
            "sel2",
            "sha2",
            "sha3",
            "specrestrict",
            "ssbs",
            "store_pair_suppress",
            "tlb_rmi",
            "tracev8_4",
            "uaops",
            "v8_1a",
            "v8_2a",
            "v8_3a",
            "v8_4a",
            "v8a",
            "vh",
            "zcm_fpr128",
            "zcm_gpr64",
            "zcz_fpr128",
            "zcz_gpr32",
            "zcz_gpr64",
        ],
        TargetOsTag::Macos,
        semver((15, 0, 0), (27, 0, 0)),
        TargetAbi::None,
        TargetObjectFormat::Macho,
    );
    module_target("module_target_aarch64_macos", target);
}

#[test]
fn module_target_wasm32_wasi() {
    let target = target(
        TargetCpuArch::Wasm32,
        &[
            "bulk_memory_opt",
            "call_indirect_overlong",
            "extended_const",
            "multivalue",
            "mutable_globals",
            "nontrapping_fptoint",
            "sign_ext",
        ],
        TargetOsTag::Wasi,
        semver((0, 1, 0), (0, 3, 0)),
        TargetAbi::Musl,
        TargetObjectFormat::Wasm,
    );
    module_target("module_target_wasm32_wasi", target);
}

#[test]
fn module_target_x86_windows_msvc() {
    let target = target(
        TargetCpuArch::X86,
        &[
            "cmov",
            "cx8",
            "fxsr",
            "mmx",
            "nopl",
            "slow_unaligned_mem_16",
            "sse",
            "sse2",
            "vzeroupper",
            "x87",
        ],
        TargetOsTag::Windows,
        // `.win10` to `WindowsVersion.latest`.
        TargetOsVersionRange::Windows(TargetOsWindowsVersionRange {
            min: 0x0a00_0000,
            max: 0x0a00_0013,
        }),
        TargetAbi::Msvc,
        TargetObjectFormat::Coff,
    );
    module_target("module_target_x86_windows_msvc", target);
}

#[test]
fn module_target_riscv64_linux_musl() {
    let target = target(
        TargetCpuArch::Riscv64,
        &[
            "64bit", "a", "c", "d", "f", "i", "m", "zaamo", "zalrsc", "zca", "zicsr", "zmmul",
        ],
        TargetOsTag::Linux,
        linux((2, 31, 0), 35),
        TargetAbi::Musl,
        TargetObjectFormat::Elf,
    );
    module_target("module_target_riscv64_linux_musl", target);
}

#[test]
fn module_target_amdgcn_amdhsa() {
    let target = target(
        TargetCpuArch::Amdgcn,
        &[
            "16_bit_insts",
            "a16",
            "add_no_carry_insts",
            "addressablelocalmemorysize65536",
            "aperture_regs",
            "ci_insts",
            "cube_insts",
            "cvt_norm_insts",
            "cvt_pknorm_vop2_insts",
            "cvt_pknorm_vop3_insts",
            "default_component_zero",
            "dl_insts",
            "dot10_insts",
            "dot1_insts",
            "dot2_insts",
            "dot7_insts",
            "dpp",
            "ds_src2_insts",
            "extended_image_insts",
            "fast_denormal_f32",
            "fast_fmaf",
            "flat_address_space",
            "flat_global_insts",
            "flat_inst_offsets",
            "flat_scratch_insts",
            "fma_mix_insts",
            "fp64",
            "gcn3_encoding",
            "gds",
            "gfx7_gfx8_gfx9_insts",
            "gfx8_insts",
            "gfx9",
            "gfx9_insts",
            "gws",
            "half_rate_64_ops",
            "image_gather4_d16_bug",
            "image_insts",
            "int_clamp_insts",
            "inv_2pi_inline_imm",
            "ldsbankcount32",
            "lerp_inst",
            "mad_mac_f32_insts",
            "negative_scratch_offset_bug",
            "qsad_insts",
            "r128_a16",
            "s_memrealtime",
            "s_memtime_inst",
            "sad_insts",
            "scalar_atomics",
            "scalar_flat_scratch_insts",
            "scalar_stores",
            "sdwa",
            "sdwa_omod",
            "sdwa_scalar",
            "sdwa_sdst",
            "sramecc_support",
            "unaligned_buffer_access",
            "unaligned_ds_access",
            "unaligned_scratch_access",
            "vgpr_index_mode",
            "vmem_to_lds_load_insts",
            "vmem_write_vgpr_in_order",
            "vop3p",
            "wavefrontsize64",
            "xnack_support",
        ],
        TargetOsTag::Amdhsa,
        semver((6, 1, 0), (7, 2, 3)),
        TargetAbi::None,
        TargetObjectFormat::Elf,
    );
    module_target("module_target_amdgcn_amdhsa", target);
}

#[test]
fn module_strings() {
    let mut b = init("module_strings");
    let section = b.string(b".data.strings");
    assert_eq!(b.string_if_exists(b".data.strings"), Some(section));
    assert_eq!(b.string_if_exists(b"never interned"), None);
    let formatted_section = b.fmt(format_args!(".data.{}.{}", "fmt", 3));
    b.string_bytes.extend_from_slice(b".data.trailing");
    let trailing_section = b.trailing_string();
    let with_nul = b.string_null(c"nul terminated");

    let a = add_var(&mut b, "plain_name", Type::I8);
    set_int_init(&mut b, a, Type::I8, 1);
    a.set_section(section, &mut b);
    let name = b.strtab_string_fmt(format_args!("fmt_name_{}", 7));
    let c = b.add_variable(name, Type::I8, AddrSpace::DEFAULT);
    set_int_init(&mut b, c, Type::I8, 2);
    c.set_section(formatted_section, &mut b);
    b.strtab_string_bytes.extend_from_slice(b"trailing_name");
    let name = b.trailing_strtab_string();
    let d = b.add_variable(name, Type::I8, AddrSpace::DEFAULT);
    set_int_init(&mut b, d, Type::I8, 3);
    d.set_section(trailing_section, &mut b);
    let name = s(&mut b, "string_with_nul");
    let ty = b.array_type(15, Type::I8);
    let e = b.add_variable(name, ty, AddrSpace::DEFAULT);
    let init = b.string_const(with_nul);
    e.set_initializer(init, &mut b);
    assert!(b.strtab_string_if_exists(b"plain_name").is_some());
    check("module_strings", b);
}

// globals.zig

#[test]
fn globals_section() {
    let mut b = init("globals_section");
    for (name, value, section) in [
        ("in_section", 1, &b".data.custom"[..]),
        ("in_odd_section", 2, &b"__DATA,\"odd\\name\""[..]),
        ("same_section", 3, &b".data.custom"[..]),
    ] {
        let v = add_var(&mut b, name, Type::I32);
        set_int_init(&mut b, v, Type::I32, value);
        let section = b.string(section);
        v.set_section(section, &mut b);
    }
    let ty = void_fn(&mut b);
    let f = add_fn(&mut b, ty, "f_in_section");
    let section = b.string(b".text.custom");
    f.set_section(section, &mut b);
    define_ret_void(&mut b, f);
    check("globals_section", b);
}

#[test]
fn globals_alignment() {
    let mut b = init("globals_alignment");
    let a1 = add_var(&mut b, "align1", Type::I8);
    set_int_init(&mut b, a1, Type::I8, 0);
    a1.set_alignment(Alignment::from_byte_units(1), &mut b);
    let a16 = add_var(&mut b, "align16", Type::I128);
    set_int_init(&mut b, a16, Type::I128, 0);
    a16.set_alignment(Alignment::from_byte_units(16), &mut b);
    let a4096 = add_var(&mut b, "align4096", Type::I32);
    a4096.set_alignment(Alignment::from_byte_units(4096), &mut b);
    let a4g = add_var(&mut b, "align4g", Type::I32);
    set_int_init(&mut b, a4g, Type::I32, 0);
    a4g.set_alignment(Alignment::from_byte_units(1 << 32), &mut b);
    let a_default = add_var(&mut b, "align_default", Type::I32);
    set_int_init(&mut b, a_default, Type::I32, 0);
    a_default.set_alignment(Alignment::DEFAULT, &mut b);
    let ty = void_fn(&mut b);
    let f = add_fn(&mut b, ty, "f_align64");
    f.set_alignment(Alignment::from_byte_units(64), &mut b);
    define_ret_void(&mut b, f);
    check("globals_alignment", b);
}

#[test]
fn globals_alias() {
    let mut b = init("globals_alias");
    let arr_ty = b.array_type(4, Type::I32);
    let v = add_var(&mut b, "target_var", arr_ty);
    let zero = b.zero_init_const(arr_ty);
    v.set_initializer(zero, &mut b);

    let name = s(&mut b, "alias_var");
    let aliasee = v.to_const(&b);
    b.add_alias(name, Type::PTR, AddrSpace::DEFAULT, aliasee);

    let base = v.to_const(&b);
    let indices = [b.int_const(Type::I64, 0), b.int_const(Type::I64, 2)];
    let elem = b.gep_const(
        ConstantGetElementPtrKind::Inbounds,
        arr_ty,
        base,
        None,
        &indices,
    );
    let name = s(&mut b, "alias_elem");
    let a_elem = b.add_alias(name, Type::PTR, AddrSpace::DEFAULT, elem);
    a_elem
        .ptr_const(&b)
        .global
        .set_linkage(Linkage::Internal, &mut b);

    let ty = void_fn(&mut b);
    let f = add_fn(&mut b, ty, "target_fn");
    define_ret_void(&mut b, f);
    let name = s(&mut b, "alias_fn");
    let aliasee = f.to_const(&b);
    let a_fn = b.add_alias(name, Type::PTR, AddrSpace::DEFAULT, aliasee);
    a_fn.ptr_const(&b)
        .global
        .set_visibility(Visibility::Hidden, &mut b);
    a_fn.ptr_const(&b)
        .global
        .set_unnamed_addr(UnnamedAddr::UnnamedAddr, &mut b);

    let tls = add_var(&mut b, "tls_var", Type::I32);
    set_int_init(&mut b, tls, Type::I32, 0);
    tls.set_thread_local(ThreadLocal::Generaldynamic, &mut b);
    let name = s(&mut b, "alias_tls");
    let aliasee = tls.to_const(&b);
    let a_tls = b.add_alias(name, Type::PTR, AddrSpace::DEFAULT, aliasee);
    a_tls.ptr(&mut b).thread_local = ThreadLocal::Localexec;
    a_tls
        .ptr_const(&b)
        .global
        .set_linkage(Linkage::Weak, &mut b);

    let name = s(&mut b, "target_as1");
    let v_as1 = b.add_variable(name, Type::I32, AddrSpace(1));
    set_int_init(&mut b, v_as1, Type::I32, 0);
    let name = s(&mut b, "alias_as1");
    let ptr_as1 = b.ptr_type(AddrSpace(1));
    let aliasee = v_as1.to_const(&b);
    let a_as1 = b.add_alias(name, ptr_as1, AddrSpace(1), aliasee);
    let aliasee = v_as1.to_const(&b);
    a_as1.set_aliasee(aliasee, &mut b);
    check("globals_alias", b);
}

#[test]
fn globals_delete() {
    let mut b = init("globals_delete");
    let kept = add_var(&mut b, "kept", Type::I32);
    set_int_init(&mut b, kept, Type::I32, 1);

    let dead_var = add_var(&mut b, "dead_var", Type::I32);
    set_int_init(&mut b, dead_var, Type::I32, 2);
    global_of(&b, dead_var).delete(&mut b);

    let ty = void_fn(&mut b);
    let dead_decl = add_fn(&mut b, ty, "dead_decl");
    dead_decl.ptr_const(&b).global.delete(&mut b);

    let ty = void_fn(&mut b);
    let dead_def = add_fn(&mut b, ty, "dead_def");
    define_ret_void(&mut b, dead_def);
    dead_def.ptr_const(&b).global.delete(&mut b);

    let name = s(&mut b, "dead_alias");
    let aliasee = kept.to_const(&b);
    let dead_alias = b.add_alias(name, Type::PTR, AddrSpace::DEFAULT, aliasee);
    dead_alias.ptr_const(&b).global.delete(&mut b);

    let ty = b.fn_type(Type::I32, &[], TypeFunctionKind::Normal);
    let kept_fn = add_fn(&mut b, ty, "kept_fn");
    let mut wip = wip_init(&mut b, kept_fn);
    wip.cursor = at(wip.block(0, b"entry"));
    let ptr = kept.to_value(wip.builder);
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
    check("globals_delete", b);
}

#[test]
fn globals_manipulation() {
    let mut b = init("globals_manipulation");
    // rename
    let renamed = add_var(&mut b, "old_name", Type::I32);
    set_int_init(&mut b, renamed, Type::I32, 1);
    let new_name = s(&mut b, "new_name");
    renamed.rename(new_name, &mut b);

    // replace: uses of `replaced` now refer to `replacement`.
    let replaced = add_var(&mut b, "replaced", Type::I32);
    let replacement = add_var(&mut b, "replacement", Type::I32);
    set_int_init(&mut b, replacement, Type::I32, 4);
    let user = add_var(&mut b, "user", Type::PTR);
    let init = replaced.to_const(&b);
    user.set_initializer(init, &mut b);
    let replacement_global = global_of(&b, replacement);
    global_of(&b, replaced).replace(replacement_global, &mut b);

    // delete a placeholder global that no variable, function or alias owns.
    let name = s(&mut b, "placeholder");
    let placeholder = b.add_global(
        name,
        default_global(Type::VOID, GlobalKind::Alias(AliasIndex::NONE)),
    );
    placeholder.delete(&mut b);

    // toNewVariable / toNewFunction / toNewAlias reuse a global.
    let ty = void_fn(&mut b);
    let reused_var = add_fn(&mut b, ty, "was_function");
    let new_var = reused_var.ptr_const(&b).global.to_new_variable(&mut b);
    reused_var.ptr_const(&b).global.ptr(&mut b).type_ = Type::I16;
    set_int_init(&mut b, new_var, Type::I16, 5);

    let reused_fn = add_var(&mut b, "was_variable", Type::I32);
    let reused_fn_global = global_of(&b, reused_fn);
    let new_fn = reused_fn_global.to_new_function(&mut b);
    let ty = void_fn(&mut b);
    reused_fn_global.ptr(&mut b).type_ = ty;
    new_fn.ptr(&mut b).strip = true;

    let alias_target = add_var(&mut b, "alias_target", Type::I32);
    set_int_init(&mut b, alias_target, Type::I32, 6);
    let reused_alias = add_var(&mut b, "was_variable_now_alias", Type::I32);
    let reused_alias_global = global_of(&b, reused_alias);
    let new_alias = reused_alias_global.to_new_alias(&mut b);
    reused_alias_global.ptr(&mut b).type_ = Type::PTR;
    let aliasee = alias_target.to_const(&b);
    new_alias.set_aliasee(aliasee, &mut b);

    // addGlobal with an explicit `Global`, then give it a variable.
    let name = s(&mut b, "explicit_global");
    let explicit = b.add_global(
        name,
        Global {
            linkage: Linkage::Internal,
            unnamed_addr: UnnamedAddr::UnnamedAddr,
            // placeholder, replaced below
            ..default_global(Type::I8, GlobalKind::Alias(AliasIndex::NONE))
        },
    );
    let explicit_var = explicit.to_new_variable(&mut b);
    set_int_init(&mut b, explicit_var, Type::I8, 7);
    check("globals_manipulation", b);
}

#[test]
fn globals_take_name() {
    let mut b = init("globals_take_name");
    let donor = add_var(&mut b, "donor", Type::I32);
    set_int_init(&mut b, donor, Type::I32, 2);
    global_of(&b, donor).set_linkage(Linkage::Private, &mut b);
    let taker = add_var(&mut b, "taker", Type::I32);
    set_int_init(&mut b, taker, Type::I32, 3);
    let donor_global = global_of(&b, donor);
    global_of(&b, taker).take_name(donor_global, &mut b);
    check("globals_take_name", b);
}

#[test]
fn globals_unnamed_out_of_order() {
    let mut b = init("globals_unnamed_out_of_order");
    let ty = b.fn_type(Type::PTR, &[], TypeFunctionKind::Normal);
    let f = b.add_function(ty, StrtabString::EMPTY, AddrSpace::DEFAULT);
    f.set_linkage(Linkage::Internal, &mut b);
    let aliasee = f.to_const(&b);
    let a = b.add_alias(StrtabString::EMPTY, Type::PTR, AddrSpace::DEFAULT, aliasee);
    a.ptr_const(&b).global.set_linkage(Linkage::Private, &mut b);

    let dead = b.add_variable(StrtabString::EMPTY, Type::I32, AddrSpace::DEFAULT);
    set_int_init(&mut b, dead, Type::I32, 0);
    global_of(&b, dead).set_linkage(Linkage::Private, &mut b);
    global_of(&b, dead).delete(&mut b);

    let v = b.add_variable(StrtabString::EMPTY, Type::PTR, AddrSpace::DEFAULT);
    let init = a.to_const(&b);
    v.set_initializer(init, &mut b);
    global_of(&b, v).set_linkage(Linkage::Private, &mut b);
    let named = add_var(&mut b, "named", Type::PTR);
    let init = v.to_const(&b);
    named.set_initializer(init, &mut b);
    let w = b.add_variable(StrtabString::EMPTY, Type::PTR, AddrSpace::DEFAULT);
    let init = named.to_const(&b);
    w.set_initializer(init, &mut b);
    global_of(&b, w).set_linkage(Linkage::Internal, &mut b);

    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let ptr = w.to_value(wip.builder);
    let loaded = wip.load(
        MemoryAccessKind::Normal,
        Type::PTR,
        ptr,
        Alignment::DEFAULT,
        b"loaded",
    );
    wip.ret(loaded);
    wip.finish();
    wip.deinit();
    check("globals_unnamed_out_of_order", b);
}

#[test]
fn globals_take_name_unnamed() {
    let mut b = init("globals_take_name_unnamed");
    let receiver = b.add_variable(StrtabString::EMPTY, Type::I32, AddrSpace::DEFAULT);
    set_int_init(&mut b, receiver, Type::I32, 1);
    let other = b.add_variable(StrtabString::EMPTY, Type::I32, AddrSpace::DEFAULT);
    set_int_init(&mut b, other, Type::I32, 2);
    global_of(&b, other).set_linkage(Linkage::Private, &mut b);
    let x = add_var(&mut b, "x", Type::I32);
    set_int_init(&mut b, x, Type::I32, 3);
    global_of(&b, x).set_linkage(Linkage::Private, &mut b);
    let x_global = global_of(&b, x);
    global_of(&b, receiver).take_name(x_global, &mut b);
    check("globals_take_name_unnamed", b);
}

// types.zig

#[test]
fn types_function() {
    let mut b = init("types_function");
    let ty = void_fn(&mut b);
    add_fn(&mut b, ty, "no_params");
    let ty = b.fn_type(Type::VOID, &[], TypeFunctionKind::Vararg);
    add_fn(&mut b, ty, "only_varargs");
    let v2f = b.vector_type(TypeVectorKind::Normal, 2, Type::FLOAT);
    let many = b.fn_type(
        Type::I64,
        &[Type::I8, Type::PTR, v2f],
        TypeFunctionKind::Vararg,
    );
    add_fn(&mut b, many, "params_and_varargs");
    let callee_ty = b.fn_type(Type::I32, &[Type::I32], TypeFunctionKind::Normal);
    let ty = b.fn_type(Type::I32, &[Type::PTR, Type::I32], TypeFunctionKind::Normal);
    let f = add_fn(&mut b, ty, "indirect");
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let (callee, arg) = (wip.arg(0), wip.arg(1));
    let r = wip.call(
        FunctionInstructionCallKind::Normal,
        CallConv::CCC,
        FunctionAttributes::NONE,
        callee_ty,
        callee,
        &[arg],
        b"r",
    );
    wip.ret(r);
    wip.finish();
    wip.deinit();
    check("types_function", b);
}

#[test]
fn types_named_struct_later_fields() {
    use ConstantGetElementPtrKind::{Inbounds, Normal};
    use FunctionInstructionTag as T;
    let mut b = init("types_named_struct_later_fields");
    let normal = TypeStructureKind::Normal;
    let name = b.string(b"Record");
    let record = b.opaque_type(name);
    let name = b.string(b"Later");
    let later = b.opaque_type(name);
    // Types interned between `%Record` and its last fields.
    let int40 = b.int_type(40);
    let shorts = b.array_type(4, Type::I16);
    let floats = b.vector_type(TypeVectorKind::Normal, 2, Type::FLOAT);
    let asm_ty = b.fn_type(Type::VOID, &[int40], TypeFunctionKind::Normal);
    let sink_ty = b.fn_type(Type::VOID, &[Type::I32], TypeFunctionKind::Vararg);
    let take_ty = b.fn_type(Type::VOID, &[Type::PTR], TypeFunctionKind::Normal);
    let uses_ty = b.fn_type(
        int40,
        &[int40, Type::PTR, Type::I1],
        TypeFunctionKind::Normal,
    );
    // The last fields.
    let int48 = b.int_type(48);
    let longs = b.array_type(3, Type::I64);
    let inner = b.struct_type(normal, &[Type::I8, longs]);
    let laters = b.array_type(2, later);
    let body = b.struct_type(normal, &[int48, shorts, floats, inner, laters]);
    b.named_type_set_body(record, body);
    let int24 = b.int_type(24);
    let body = b.struct_type(TypeStructureKind::Packed, &[int24, Type::I8]);
    b.named_type_set_body(later, body);

    let a_record = add_var(&mut b, "a_record", record);
    let zero = b.zero_init_const(record);
    a_record.set_initializer(zero, &mut b);
    let part = b.string(b"records");
    global_of(&b, a_record).ptr(&mut b).partition = part;
    let elem = add_var(&mut b, "later_elem", Type::PTR);
    let base = a_record.to_const(&b);
    let indices = [
        b.int_const(Type::I64, 0),
        b.int_const(Type::I32, 4),
        b.int_const(Type::I64, 1),
    ];
    let c = b.gep_const(Inbounds, record, base, None, &indices);
    elem.set_initializer(c, &mut b);

    let sink = add_fn(&mut b, sink_ty, "sink");
    let take = add_fn(&mut b, take_ty, "take_record");
    let byval_attrs = fn_attrs(&mut b, &[&[], &[], &[Attribute::Byval(record)]]);
    take.set_attributes(byval_attrs, &mut b);

    let f = add_fn(&mut b, uses_ty, "uses_record");
    let mut wip = wip_init(&mut b, f);
    let entry = wip.block(0, b"entry");
    let one = wip.block(1, b"one");
    let join = wip.block(2, b"join");
    wip.cursor = at(entry);
    let slot = wip.alloca(
        FunctionInstructionAllocaKind::Normal,
        record,
        Value::NONE,
        Alignment::from_byte_units(8),
        AddrSpace::DEFAULT,
        b"slot",
    );
    let indices = [
        wip.builder.int_value(Type::I64, 0),
        wip.builder.int_value(Type::I32, 1),
    ];
    let field = wip.gep(Inbounds, record, slot, &indices, b"field");
    let arr = wip.load(
        MemoryAccessKind::Normal,
        shorts,
        field,
        Alignment::from_byte_units(2),
        b"arr",
    );
    let wide = wip.load(
        MemoryAccessKind::Normal,
        int48,
        slot,
        Alignment::from_byte_units(8),
        b"wide",
    );
    let narrow = wip.cast(T::Trunc, wide, int40, b"narrow");
    let take_value = take.to_value(wip.builder);
    wip.call(
        FunctionInstructionCallKind::Normal,
        CallConv::CCC,
        byval_attrs,
        take_ty,
        take_value,
        &[slot],
        b"",
    );
    let assembly = wip.builder.string(b"");
    let constraints = wip.builder.string(b"r");
    let asm_value = wip.builder.asm_value(
        asm_ty,
        ConstantAssemblyInfo {
            sideeffect: true,
            alignstack: false,
            inteldialect: false,
            unwind: false,
        },
        assembly,
        constraints,
    );
    let a0 = wip.arg(0);
    wip.call(
        FunctionInstructionCallKind::Normal,
        CallConv::CCC,
        FunctionAttributes::NONE,
        asm_ty,
        asm_value,
        &[a0],
        b"",
    );
    let mut sw = wip.switch(wide, join, 1, FunctionInstructionBrCondWeights::NONE);
    let c = wip.builder.int_const(int48, 1);
    sw.add_case(c, one, &mut wip);
    sw.finish(&mut wip);
    wip.cursor = at(one);
    let seven = wip.builder.int_value(Type::I16, 7);
    let changed = wip.insert_value(arr, seven, &[1], b"changed");
    wip.br(join);
    wip.cursor = at(join);
    let merged = wip.phi(shorts, b"merged");
    merged.finish(&[arr, changed], &[entry, one], &mut wip);
    wip.extract_value(merged.to_value(), &[2], b"third");
    wip.ret(narrow);
    // Forward references: `uses` is laid out before `defs`.
    let uses = wip.block(0, b"uses");
    let defs = wip.block(0, b"defs");
    wip.cursor = at(defs);
    let eight = wip.builder.int_value(Type::I64, 8);
    let a1 = wip.arg(1);
    let late_ptr = wip.gep(Normal, Type::I8, a1, &[eight], b"late_ptr");
    let late_wide = wip.load(
        MemoryAccessKind::Normal,
        int48,
        late_ptr,
        Alignment::from_byte_units(8),
        b"late_wide",
    );
    let late_narrow = wip.cast(T::Trunc, late_wide, int40, b"late_narrow");
    let late_arr = wip.load(
        MemoryAccessKind::Normal,
        shorts,
        late_ptr,
        Alignment::from_byte_units(2),
        b"late_arr",
    );
    wip.unreachable();
    wip.cursor = at(uses);
    let indices = [
        wip.builder.int_value(Type::I64, 0),
        wip.builder.int_value(Type::I32, 2),
    ];
    wip.gep(Inbounds, record, late_ptr, &indices, b"fwd_field");
    let int64 = wip.builder.int_type(64);
    wip.cast(T::Zext, late_wide, int64, b"fwd_zext");
    wip.extract_value(late_arr, &[0], b"fwd_first");
    let zero = wip.builder.int_value(Type::I32, 0);
    let sink_value = sink.to_value(wip.builder);
    wip.call(
        FunctionInstructionCallKind::Normal,
        CallConv::CCC,
        FunctionAttributes::NONE,
        sink_ty,
        sink_value,
        &[zero, late_narrow],
        b"",
    );
    wip.unreachable();
    wip.finish();
    wip.deinit();
    check("types_named_struct_later_fields", b);
}

#[test]
fn types_named_struct_self_referential() {
    let mut b = init("types_named_struct_self_referential");
    let name = b.string(b"Node");
    let node = b.opaque_type(name);
    let children = b.array_type(2, Type::PTR);
    let parent = b.struct_type(TypeStructureKind::Normal, &[Type::PTR, Type::I32]);
    let body = b.struct_type(
        TypeStructureKind::Normal,
        &[Type::I64, Type::PTR, children, parent],
    );
    b.named_type_set_body(node, body);
    add_var(&mut b, "head", node);
    let ty = b.fn_type(Type::I64, &[Type::PTR], TypeFunctionKind::Normal);
    let f = add_fn(&mut b, ty, "next_value");
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let inbounds = ConstantGetElementPtrKind::Inbounds;
    let indices = [
        wip.builder.int_value(Type::I64, 0),
        wip.builder.int_value(Type::I32, 1),
    ];
    let a0 = wip.arg(0);
    let next_field = wip.gep(inbounds, node, a0, &indices, b"next_field");
    let next = wip.load(
        MemoryAccessKind::Normal,
        Type::PTR,
        next_field,
        Alignment::from_byte_units(8),
        b"next",
    );
    let indices = [
        wip.builder.int_value(Type::I64, 0),
        wip.builder.int_value(Type::I32, 0),
    ];
    let value_field = wip.gep(inbounds, node, next, &indices, b"value_field");
    let value = wip.load(
        MemoryAccessKind::Normal,
        Type::I64,
        value_field,
        Alignment::from_byte_units(8),
        b"value",
    );
    wip.ret(value);
    wip.finish();
    wip.deinit();
    check("types_named_struct_self_referential", b);
}

#[test]
fn types_named_struct_mutually_recursive() {
    let mut b = init("types_named_struct_mutually_recursive");
    let normal = TypeStructureKind::Normal;
    let name = b.string(b"Tree");
    let tree = b.opaque_type(name);
    let name = b.string(b"Forest");
    let forest = b.opaque_type(name);
    let forests = b.array_type(2, forest);
    let body = b.struct_type(normal, &[Type::I64, forest, forests]);
    b.named_type_set_body(tree, body);
    let more = b.array_type(4, Type::PTR);
    let body = b.struct_type(normal, &[Type::PTR, more, Type::I32]);
    b.named_type_set_body(forest, body);
    add_var(&mut b, "root", tree);
    let ty = b.fn_type(Type::I64, &[Type::PTR], TypeFunctionKind::Normal);
    let f = add_fn(&mut b, ty, "first_child_value");
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let indices = [
        wip.builder.int_value(Type::I64, 0),
        wip.builder.int_value(Type::I32, 1),
        wip.builder.int_value(Type::I32, 0),
    ];
    let a0 = wip.arg(0);
    let first_field = wip.gep(
        ConstantGetElementPtrKind::Inbounds,
        tree,
        a0,
        &indices,
        b"first_field",
    );
    let first = wip.load(
        MemoryAccessKind::Normal,
        Type::PTR,
        first_field,
        Alignment::from_byte_units(8),
        b"first",
    );
    let value = wip.load(
        MemoryAccessKind::Normal,
        Type::I64,
        first,
        Alignment::from_byte_units(8),
        b"value",
    );
    wip.ret(value);
    wip.finish();
    wip.deinit();
    check("types_named_struct_mutually_recursive", b);
}

/// The size and alignment query results `layoutGlobal` records:
/// `{ bits, bits scalable, storeSize, allocSize, abi align, pref align, isSized }`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Layout {
    bits: u64,
    scalable: bool,
    store_size: u64,
    alloc_size: u64,
    abi_align: u64,
    pref_align: u64,
    sized: bool,
}

/// `types.zig`'s `layoutGlobal`: records `ty`'s layout queries as the
/// constant `@layout.<name>`. Also returns them.
fn layout_global(b: &mut Builder, name: &str, ty: Type) -> Layout {
    let record_ty = b.struct_type(
        TypeStructureKind::Normal,
        &[
            Type::I64,
            Type::I1,
            Type::I64,
            Type::I64,
            Type::I64,
            Type::I64,
            Type::I1,
        ],
    );
    let (bits_value, bits_scalable) = match ty.bits(b) {
        TypeSize::Fixed(n) => (n, false),
        TypeSize::Scalable(n) => (n, true),
    };
    let store_size = match ty.store_size(b) {
        TypeSize::Fixed(n) | TypeSize::Scalable(n) => n,
    };
    let alloc_size = match ty.alloc_size(b) {
        TypeSize::Fixed(n) | TypeSize::Scalable(n) => n,
    };
    // None of these queries interns anything, so computing them before the
    // record's `intConst`s leaves the builder in the same state.
    let layout = Layout {
        bits: bits_value,
        scalable: bits_scalable,
        store_size,
        alloc_size,
        abi_align: ty
            .alignment(TypeAlignmentKind::Abi, b)
            .to_byte_units()
            .unwrap_or(0),
        pref_align: ty
            .alignment(TypeAlignmentKind::Pref, b)
            .to_byte_units()
            .unwrap_or(0),
        sized: ty.is_sized(b),
    };
    let bool_const = |value: bool| {
        if value {
            Constant::TRUE
        } else {
            Constant::FALSE
        }
    };
    let fields = [
        b.int_const(Type::I64, layout.bits),
        bool_const(layout.scalable),
        b.int_const(Type::I64, layout.store_size),
        b.int_const(Type::I64, layout.alloc_size),
        b.int_const(Type::I64, layout.abi_align),
        b.int_const(Type::I64, layout.pref_align),
        bool_const(layout.sized),
    ];
    let record = b.struct_const(record_ty, &fields);
    let name = b.strtab_string_fmt(format_args!("layout.{name}"));
    let v = b.add_variable(name, record_ty, AddrSpace::DEFAULT);
    v.set_initializer(record, b);
    v.set_mutability(Mutability::Constant, b);
    layout
}

/// `types.zig`'s `layoutQueries`. Returns each `layoutGlobal` result by name.
fn layout_queries(b: &mut Builder) -> Vec<(&'static str, Layout)> {
    let name = b.string(b"Named");
    let named = b.opaque_type(name);
    let body = b.struct_type(TypeStructureKind::Normal, &[Type::I16, Type::DOUBLE]);
    b.named_type_set_body(named, body);
    let normal = TypeVectorKind::Normal;
    let mut layouts = Vec::new();
    let mut query = |b: &mut Builder, name: &'static str, ty: Type| {
        layouts.push((name, layout_global(b, name, ty)));
    };
    query(b, "i1", Type::I1);
    query(b, "i8", Type::I8);
    query(b, "i16", Type::I16);
    let ty = b.int_type(24);
    query(b, "i24", ty);
    query(b, "i32", Type::I32);
    query(b, "i64", Type::I64);
    query(b, "i128", Type::I128);
    let ty = b.int_type(200);
    query(b, "i200", ty);
    query(b, "half", Type::HALF);
    query(b, "bfloat", Type::BFLOAT);
    query(b, "float", Type::FLOAT);
    query(b, "double", Type::DOUBLE);
    query(b, "x86_fp80", Type::X86_FP80);
    query(b, "fp128", Type::FP128);
    query(b, "ppc_fp128", Type::PPC_FP128);
    query(b, "ptr", Type::PTR);
    let ty = b.ptr_type(AddrSpace(1));
    query(b, "ptr_as1", ty);
    let ty = b.ptr_type(AddrSpace(2));
    query(b, "ptr_as2", ty);
    let ty = b.ptr_type(AddrSpace(270));
    query(b, "ptr_as270", ty);
    let ty = b.vector_type(normal, 4, Type::I32);
    query(b, "v4i32", ty);
    let ty = b.vector_type(normal, 3, Type::I8);
    query(b, "v3i8", ty);
    let ty = b.vector_type(normal, 2, Type::I1);
    query(b, "v2i1", ty);
    let ty = b.vector_type(normal, 8, Type::DOUBLE);
    query(b, "v8f64", ty);
    let ty = b.vector_type(TypeVectorKind::Scalable, 4, Type::I32);
    query(b, "nxv4i32", ty);
    let ty = b.array_type(3, Type::I32);
    query(b, "a3i32", ty);
    let ty = b.array_type(0, Type::I8);
    query(b, "a0i8", ty);
    let ty = b.array_type(2, Type::X86_FP80);
    query(b, "a2x86_fp80", ty);
    let ty = b.struct_type(TypeStructureKind::Normal, &[Type::I8, Type::I64]);
    query(b, "s_i8_i64", ty);
    let ty = b.struct_type(TypeStructureKind::Normal, &[Type::I8, Type::I16, Type::I8]);
    query(b, "s_i8_i16_i8", ty);
    let ty = b.struct_type(TypeStructureKind::Packed, &[Type::I8, Type::I64]);
    query(b, "p_i8_i64", ty);
    let ty = b.struct_type(TypeStructureKind::Normal, &[]);
    query(b, "s_empty", ty);
    query(b, "named", named);

    let v4i32 = b.vector_type(normal, 4, Type::I32);
    let inner = b.struct_type(TypeStructureKind::Normal, &[Type::FLOAT, Type::PTR]);
    let nested = b.struct_type(TypeStructureKind::Normal, &[Type::I8, inner]);
    let params = [
        v4i32.change_scalar(Type::I8, b),
        v4i32.change_length(8, b),
        {
            let v2i64 = b.vector_type(normal, 2, Type::I64);
            v2i64.change_scalar(Type::DOUBLE, b)
        },
        nested.child_type_at(&[1, 1], b),
        nested.child_type_at(&[1], b),
        {
            let a4half = b.array_type(4, Type::HALF);
            a4half.child_type(b)
        },
        v4i32.scalar_type(b),
    ];
    let ty = b.fn_type(Type::VOID, &params, TypeFunctionKind::Normal);
    add_fn(b, ty, "derived_types");
    layouts
}

/// The `@layout.<name>` records of the golden `<case>.ll`, by name.
fn golden_layouts(case: &str) -> Vec<(std::string::String, Layout)> {
    let path = golden_path(case, "ll");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("{path}: {err}"));
    text.lines()
        .filter_map(|line| {
            let rest = line.strip_prefix("@layout.")?;
            let (name, rest) = rest.split_once(" = constant ")?;
            let values = rest.rsplit_once("} { ")?.1.strip_suffix(" }")?;
            let values: Vec<&str> = values
                .split(", ")
                .map(|field| field.split_once(' ').unwrap().1)
                .collect();
            let int = |i: usize| values[i].parse::<u64>().unwrap();
            let bool_ = |i: usize| values[i].parse::<bool>().unwrap();
            Some((
                name.to_string(),
                Layout {
                    bits: int(0),
                    scalable: bool_(1),
                    store_size: int(2),
                    alloc_size: int(3),
                    abi_align: int(4),
                    pref_align: int(5),
                    sized: bool_(6),
                },
            ))
        })
        .collect()
}

/// Builds a `types_layout_*` case, checks every layout query result against
/// the values the reference recorded, then checks the module.
fn types_layout(case: &str, mut b: Builder) {
    let layouts = layout_queries(&mut b);
    let expected = golden_layouts(case);
    assert_eq!(layouts.len(), expected.len());
    for ((name, layout), (expected_name, expected_layout)) in layouts.iter().zip(&expected) {
        assert_eq!(name, expected_name);
        assert_eq!(layout, expected_layout, "{case}: layout of {name}");
    }
    check(case, b);
}

#[test]
fn types_layout_x86_64() {
    let b = init("types_layout_x86_64");
    types_layout("types_layout_x86_64", b);
}

#[test]
fn types_layout_custom() {
    let b = init_with(
        b"types_layout_custom",
        TRIPLE,
        b"E-m:e-p:64:64:64:32-p1:32:32-p2:128:128:128:64-i1:8:8-i8:8:32-i16:16:32-i24:32-i64:64-i128:128-f16:16-f80:128-f128:128-v64:64-v128:128:128-a:0:64-n8:16:32:64-ni:2-S128",
        false,
    );
    types_layout("types_layout_custom", b);
}

#[test]
fn types_layout_32bit() {
    let b = init_with(
        b"types_layout_32bit",
        b"i386-unknown-linux-gnu",
        b"e-m:e-p:32:32-p270:32:32-p271:32:32-p272:64:64-i128:128-f64:32:64-f80:32-n8:16:32-S128",
        false,
    );
    types_layout("types_layout_32bit", b);
}

// attributes.zig

#[test]
fn attributes_elementtype() {
    let mut b = init("attributes_elementtype");
    let ty = b.fn_type(Type::VOID, &[Type::PTR], TypeFunctionKind::Normal);
    let f = add_fn(&mut b, ty, "asm_elementtype");
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let mut arg_attrs = [wip.builder.attr(Attribute::Elementtype(Type::I32))];
    let arg_attrs = wip.builder.attrs(&mut arg_attrs);
    let attributes = wip
        .builder
        .fn_attrs(&[Attributes::NONE, Attributes::NONE, arg_attrs]);
    let ty = wip
        .builder
        .fn_type(Type::VOID, &[Type::PTR], TypeFunctionKind::Normal);
    let assembly = wip.builder.string(b"incl $0");
    let constraints = wip.builder.string(b"=*m");
    let arg = wip.arg(0);
    wip.call_asm(
        attributes,
        ty,
        ConstantAssemblyInfo {
            sideeffect: true,
            alignstack: false,
            inteldialect: false,
            unwind: false,
        },
        assembly,
        constraints,
        &[arg],
        b"",
    );
    wip.ret_void();
    wip.finish();
    wip.deinit();
    check("attributes_elementtype", b);
}

#[test]
fn attributes_call_site() {
    let mut b = init("attributes_call_site");
    let callee_ty = b.fn_type(Type::PTR, &[Type::PTR, Type::I32], TypeFunctionKind::Normal);
    let callee = add_fn(&mut b, callee_ty, "callee");

    let ty = b.fn_type(Type::PTR, &[Type::PTR], TypeFunctionKind::Normal);
    let caller = add_fn(&mut b, ty, "caller");
    let attributes = fn_attrs(
        &mut b,
        &[
            &[
                Attribute::Nounwind,
                Attribute::Uwtable(AttributeUwTable::Sync),
            ],
            &[Attribute::Nonnull],
            &[Attribute::Nocapture, Attribute::Readonly],
        ],
    );
    caller.set_attributes(attributes, &mut b);

    let mut wip = wip_init(&mut b, caller);
    wip.cursor = at(wip.block(0, b"entry"));
    let attributes = fn_attrs(
        wip.builder,
        &[
            &[Attribute::Cold, Attribute::Builtin],
            &[Attribute::Dereferenceable(8)],
            &[Attribute::Align(align(8))],
            &[Attribute::Zeroext],
        ],
    );
    let callee_value = callee.to_value(wip.builder);
    let arg = wip.arg(0);
    let seven = wip.builder.int_value(Type::I32, 7);
    let r = wip.call(
        FunctionInstructionCallKind::Normal,
        CallConv::CCC,
        attributes,
        callee_ty,
        callee_value,
        &[arg, seven],
        b"r",
    );
    wip.ret(r);
    wip.finish();
    wip.deinit();
    check("attributes_call_site", b);
}

#[test]
fn attributes_wip() {
    let mut b = init("attributes_wip");
    let mut wip_attrs = FunctionAttributesWip::default();
    wip_attrs.add_fn_attr(Attribute::Nounwind, &mut b);
    wip_attrs.add_fn_attr(Attribute::Cold, &mut b);
    let kind = b.string(b"k");
    let value = b.string(b"v");
    let string_attr = b.attr(Attribute::String(AttributeString { kind, value }));
    wip_attrs.add_fn_attr_index(string_attr, &b);
    wip_attrs.remove_fn_attr(AttributeKind::COLD);
    wip_attrs.add_ret_attr(Attribute::Noundef, &mut b);
    let signext = b.attr(Attribute::Signext);
    wip_attrs.add_ret_attr_index(signext, &b);
    wip_attrs.remove_ret_attr(AttributeKind::NOUNDEF);
    wip_attrs.add_param_attr(1, Attribute::Nonnull, &mut b);
    let dereferenceable = b.attr(Attribute::Dereferenceable(4));
    wip_attrs.add_param_attr_index(1, dereferenceable, &b);
    wip_attrs.add_param_attr(0, Attribute::Zeroext, &mut b);
    wip_attrs.remove_param_attr(0, AttributeKind::ZEROEXT);
    wip_attrs.remove_param_attr(5, AttributeKind::ZEROEXT);
    let first = wip_attrs.finish(&mut b);
    let ty = b.fn_type(Type::I32, &[Type::I8, Type::PTR], TypeFunctionKind::Normal);
    let f = add_fn(&mut b, ty, "from_wip");
    f.set_attributes(first, &mut b);

    let mut again = first.to_wip(&b);
    again.add_fn_attr(Attribute::Willreturn, &mut b);
    again.add_param_attr(0, Attribute::Noundef, &mut b);
    let second = again.finish(&mut b);
    let ty = b.fn_type(Type::I32, &[Type::I8, Type::PTR], TypeFunctionKind::Normal);
    let g = add_fn(&mut b, ty, "from_to_wip");
    g.set_attributes(second, &mut b);
    assert_ne!(g.get_attributes(&mut b).func(&b), Attributes::NONE);
    assert_ne!(g.get_attributes(&mut b).ret(&b), Attributes::NONE);
    assert_ne!(g.get_attributes(&mut b).param(1, &b), Attributes::NONE);
    again.deinit(&b);
    wip_attrs.deinit(&b);
    check("attributes_wip", b);
}

#[test]
fn attributes_align_forward_reference() {
    let mut b = init("attributes_align_forward_reference");
    let fwd_param = b.alignment_forward_reference();
    let fwd_fn = b.alignment_forward_reference();
    let ty = b.fn_type(Type::VOID, &[Type::PTR], TypeFunctionKind::Normal);
    let f = add_fn(&mut b, ty, "fwd_align");
    let mut fn_attr_list = [b.attr(Attribute::Alignstack(fwd_fn))];
    let mut param_attr_list = [b.attr(Attribute::Align(fwd_param))];
    let fn_attr_set = b.attrs(&mut fn_attr_list);
    let param_attr_set = b.attrs(&mut param_attr_list);
    let attributes = b.fn_attrs(&[fn_attr_set, Attributes::NONE, param_attr_set]);
    f.set_attributes(attributes, &mut b);
    b.resolve_alignment_forward_reference(fwd_param, Alignment::from_byte_units(32));
    b.resolve_alignment_forward_reference(fwd_fn, Alignment::from_byte_units(8));
    check("attributes_align_forward_reference", b);
}

#[test]
fn attributes_call_conv() {
    let mut b = init("attributes_call_conv");
    let void_fn = void_fn(&mut b);
    let ccs = [
        CallConv::CCC,
        CallConv::FASTCC,
        CallConv::COLDCC,
        CallConv::GHCCC,
        CallConv::ANYREGCC,
        CallConv::PRESERVE_MOSTCC,
        CallConv::PRESERVE_ALLCC,
        CallConv::SWIFTCC,
        CallConv::CXX_FAST_TLSCC,
        CallConv::TAILCC,
        CallConv::CFGUARD_CHECKCC,
        CallConv::SWIFTTAILCC,
        CallConv::PRESERVE_NONECC,
        CallConv::X86_STDCALLCC,
        CallConv::X86_FASTCALLCC,
        CallConv::ARM_APCSCC,
        CallConv::ARM_AAPCSCC,
        CallConv::ARM_AAPCS_VFPCC,
        CallConv::MSP430_INTRCC,
        CallConv::X86_THISCALLCC,
        CallConv::PTX_KERNEL,
        CallConv::PTX_DEVICE,
        CallConv::SPIR_FUNC,
        CallConv::SPIR_KERNEL,
        CallConv::INTEL_OCL_BICC,
        CallConv::X86_64_SYSVCC,
        CallConv::WIN64CC,
        CallConv::X86_VECTORCALLCC,
        CallConv::HHVMCC,
        CallConv::HHVM_CCC,
        CallConv::AVR_INTRCC,
        CallConv::AVR_SIGNALCC,
        CallConv::AMDGPU_VS,
        CallConv::AMDGPU_GS,
        CallConv::AMDGPU_PS,
        CallConv::AMDGPU_CS,
        CallConv::AMDGPU_KERNEL,
        CallConv::X86_REGCALLCC,
        CallConv::AMDGPU_HS,
        CallConv::AMDGPU_LS,
        CallConv::AMDGPU_ES,
        CallConv::AARCH64_VECTOR_PCS,
        CallConv::AARCH64_SVE_VECTOR_PCS,
        CallConv::AMDGPU_GFX,
        CallConv::AARCH64_SME_PRESERVEMOST_FROM_X0,
        CallConv::AARCH64_SME_PRESERVEMOST_FROM_X2,
        CallConv::M68K_RTDCC,
    ];
    for cc in ccs {
        let name = b.strtab_string_fmt(format_args!("cc_{}", cc.name().unwrap()));
        let f = b.add_function(void_fn, name, AddrSpace::DEFAULT);
        f.set_call_conv(cc, &mut b);
    }
    // `x86_intrcc` needs a byval first parameter.
    let ty = b.fn_type(Type::VOID, &[Type::PTR], TypeFunctionKind::Normal);
    let intr = add_fn(&mut b, ty, "cc_x86_intrcc");
    intr.set_call_conv(CallConv::X86_INTRCC, &mut b);
    let mut intr_attrs = [b.attr(Attribute::Byval(Type::I64))];
    let intr_attrs = b.attrs(&mut intr_attrs);
    let attributes = b.fn_attrs(&[Attributes::NONE, Attributes::NONE, intr_attrs]);
    intr.set_attributes(attributes, &mut b);
    // A calling convention with no name is printed as `cc <n>`.
    let numbered = add_fn(&mut b, void_fn, "cc_numbered");
    numbered.set_call_conv(CallConv(1000), &mut b);
    check("attributes_call_conv", b);
}

#[test]
fn attributes_call_conv_not_in_llvm22() {
    let mut b = init("attributes_call_conv_not_in_llvm22");
    let void_fn = void_fn(&mut b);
    for (name, cc) in [
        ("cc_webkit_jscc", CallConv::WEBKIT_JSCC),
        ("cc_avr_builtincc", CallConv::AVR_BUILTINCC),
        ("cc_msp430_builtincc", CallConv::MSP430_BUILTINCC),
        ("cc_m68k_intrcc", CallConv::M68K_INTRCC),
        ("cc_riscv_vectorcallcc", CallConv::RISCV_VECTORCALLCC),
    ] {
        let f = add_fn(&mut b, void_fn, name);
        f.set_call_conv(cc, &mut b);
    }
    check("attributes_call_conv_not_in_llvm22", b);
}

// constants.zig

/// A `comptime_float` literal.
fn cf(text: &str) -> ComptimeFloat {
    ComptimeFloat::parse(text).unwrap()
}

#[test]
fn constants_bfloat() {
    let mut b = init("constants_bfloat");
    let c = b.bfloat_const(1.5);
    global(&mut b, "bf_one_and_half", c);
    for (name, bits) in [
        ("bf_neg_zero", 0x8000_0000_u32),
        ("bf_inf", 0x7f80_0000),
        ("bf_nan", 0x7fc0_0000),
        ("bf_denorm", 0x0001_0000),
    ] {
        let c = b.bfloat_const(f32::from_bits(bits));
        global(&mut b, name, c);
    }
    let c = b.fp_const_f128(Type::BFLOAT, cf("-2.0"));
    global(&mut b, "fp_bfloat", c);
    let c = b.nan_const(Type::BFLOAT);
    global(&mut b, "nan_bfloat", c);
    let ty = b.fn_type(Type::VOID, &[Type::PTR], TypeFunctionKind::Normal);
    let f = add_fn(&mut b, ty, "store_bfloat");
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let val = wip.builder.bfloat_value(2.0);
    let ptr = wip.arg(0);
    wip.store(MemoryAccessKind::Normal, val, ptr, Alignment::DEFAULT);
    wip.ret_void();
    wip.finish();
    wip.deinit();
    check("constants_bfloat", b);
}

#[test]
fn constants_fp_generic() {
    let mut b = init("constants_fp_generic");
    for (name, ty, value) in [
        ("fp_half", Type::HALF, "2.5"),
        ("fp_float", Type::FLOAT, "0.25"),
        ("fp_double", Type::DOUBLE, "3.0e-5"),
        ("fp_fp128", Type::FP128, "1.0e100"),
        ("fp_x86_fp80", Type::X86_FP80, "-7.0"),
        ("fp_ppc_fp128", Type::PPC_FP128, "0.5"),
    ] {
        let c = b.fp_const_f128(ty, cf(value));
        global(&mut b, name, c);
    }
    for (name, ty) in [
        ("nan_half", Type::HALF),
        ("nan_float", Type::FLOAT),
        ("nan_double", Type::DOUBLE),
        ("nan_fp128", Type::FP128),
        ("nan_x86_fp80", Type::X86_FP80),
        ("nan_ppc_fp128", Type::PPC_FP128),
    ] {
        let c = b.nan_const(ty);
        global(&mut b, name, c);
    }
    check("constants_fp_generic", b);
}

#[test]
fn constants_aggregate() {
    let mut b = init("constants_aggregate");
    let normal = TypeStructureKind::Normal;
    let s_ty = b.struct_type(normal, &[Type::I8, Type::I32, Type::DOUBLE]);
    let vals = [
        b.int_const(Type::I8, 1),
        b.int_const(Type::I32, 2),
        b.double_const(3.0),
    ];
    let c = b.struct_const(s_ty, &vals);
    global(&mut b, "a_struct", c);
    let p_ty = b.struct_type(TypeStructureKind::Packed, &[Type::I8, Type::I32]);
    let vals = [b.int_const(Type::I8, 4), b.int_const(Type::I32, 5)];
    let c = b.struct_const(p_ty, &vals);
    global(&mut b, "a_packed", c);
    let name = b.string(b"Pair");
    let named = b.opaque_type(name);
    let body = b.struct_type(normal, &[Type::I16, Type::I16]);
    b.named_type_set_body(named, body);
    let vals = [b.int_const(Type::I16, 6), b.int_const(Type::I16, 7)];
    let c = b.struct_const(named, &vals);
    global(&mut b, "a_named", c);
    let vals = [
        b.int_const(Type::I8, 0),
        b.int_const(Type::I32, 0),
        b.double_const(0.0),
    ];
    let c = b.struct_const(s_ty, &vals);
    global(&mut b, "a_struct_zeros", c);
    let a_ty = b.array_type(3, Type::I32);
    for (name, values) in [("an_array", [10, 20, 30]), ("an_array_same", [9, 9, 9])] {
        let vals = values.map(|value| b.int_const(Type::I32, value));
        let c = b.array_const(a_ty, &vals);
        global(&mut b, name, c);
    }
    let ty = b.array_type(2, s_ty);
    let vals = [b.zero_init_const(s_ty), b.undef_const(s_ty)];
    let c = b.array_const(ty, &vals);
    global(&mut b, "a_nested_array", c);
    let str = b.string(b"hello, world\n");
    let c = b.string_const(str);
    global(&mut b, "a_string", c);
    let str = b.string_null(c"with nul");
    let c = b.string_const(str);
    global(&mut b, "a_string_nul", c);
    let str = b.string(b"quote\" back\\ tab\t high\xff");
    let c = b.string_const(str);
    global(&mut b, "a_string_escapes", c);
    let str = b.string(b"\x00\x00\x00");
    let c = b.string_const(str);
    global(&mut b, "a_string_zeros", c);
    let v_ty = b.vector_type(TypeVectorKind::Normal, 4, Type::I32);
    for (name, values) in [("a_vector", [1, 2, 3, 4]), ("a_vector_same", [8, 8, 8, 8])] {
        let vals = values.map(|value| b.int_const(Type::I32, value));
        let c = b.vector_const(v_ty, &vals);
        global(&mut b, name, c);
    }
    let ty = b.vector_type(TypeVectorKind::Normal, 8, Type::FLOAT);
    let one = b.float_const(1.0);
    let c = b.splat_const(ty, one);
    global(&mut b, "a_splat", c);
    let ty = b.vector_type(TypeVectorKind::Normal, 2, Type::I1);
    let c = b.splat_const(ty, Constant::TRUE);
    global(&mut b, "a_splat_i1", c);
    let ty = b.vector_type(TypeVectorKind::Normal, 2, Type::DOUBLE);
    let vals = [b.double_const(0.5), b.double_const(-0.5)];
    let c = b.vector_const(ty, &vals);
    global(&mut b, "a_float_vector", c);
    check("constants_aggregate", b);
}

#[test]
fn constants_function_refs() {
    let mut b = init("constants_function_refs");
    let ty = void_fn(&mut b);
    let f = add_fn(&mut b, ty, "with_blocks");
    let mut wip = wip_init(&mut b, f);
    let entry = wip.block(0, b"entry");
    let target = wip.block(1, b"target");
    wip.cursor = at(entry);
    wip.br(target);
    wip.cursor = at(target);
    wip.ret_void();
    wip.finish();
    wip.deinit();

    let ty = void_fn(&mut b);
    let decl = add_fn(&mut b, ty, "external_fn");
    let c = b.block_addr_const(f, WipFunctionBlockIndex(1));
    global(&mut b, "block_addr", c);
    let c = b.dso_local_equivalent_const(decl);
    global(&mut b, "dso_equiv", c);
    let c = b.no_cfi_const(decl);
    global(&mut b, "no_cfi_ref", c);
    check("constants_function_refs", b);
}

#[test]
fn constants_cast() {
    let mut b = init("constants_cast");
    let target = add_var(&mut b, "target", Type::I64);
    set_int_init(&mut b, target, Type::I64, 0);
    let target_ptr = target.to_const(&b);
    let ptr_as1 = b.ptr_type(AddrSpace(1));

    let c = b.cast_const(ConstantTag::Ptrtoint, target_ptr, Type::I64);
    global(&mut b, "c_ptrtoint", c);
    let ptrtoint = b.cast_const(ConstantTag::Ptrtoint, target_ptr, Type::I64);
    let c = b.cast_const(ConstantTag::Trunc, ptrtoint, Type::I32);
    global(&mut b, "c_trunc_ptrtoint", c);
    let int = b.int_const(Type::I64, 0x1000);
    let c = b.cast_const(ConstantTag::Inttoptr, int, Type::PTR);
    global(&mut b, "c_inttoptr", c);
    let c = b.cast_const(ConstantTag::Addrspacecast, target_ptr, ptr_as1);
    global(&mut b, "c_addrspacecast", c);
    let v2i32 = b.vector_type(TypeVectorKind::Normal, 2, Type::I32);
    let vals = [b.int_const(Type::I32, 1), b.int_const(Type::I32, 2)];
    let vector = b.vector_const(v2i32, &vals);
    let c = b.cast_const(ConstantTag::Bitcast, vector, Type::I64);
    global(&mut b, "c_bitcast", c);
    let c = b.conv_const(target_ptr, Type::I64);
    global(&mut b, "conv_ptrtoint", c);
    let int = b.int_const(Type::I64, 0x2000);
    let c = b.conv_const(int, Type::PTR);
    global(&mut b, "conv_inttoptr", c);
    let ptrtoint = b.cast_const(ConstantTag::Ptrtoint, target_ptr, Type::I64);
    let c = b.conv_const(ptrtoint, Type::I16);
    global(&mut b, "conv_trunc", c);
    let c = b.conv_const(target_ptr, ptr_as1);
    global(&mut b, "conv_addrspacecast", c);
    let five = b.int_const(Type::I32, 5);
    let c = b.conv_const(five, Type::I32);
    global(&mut b, "conv_same", c);
    check("constants_cast", b);
}

#[test]
fn constants_gep() {
    let mut b = init("constants_gep");
    let a4i64 = b.array_type(4, Type::I64);
    let s_ty = b.struct_type(TypeStructureKind::Normal, &[Type::I32, a4i64]);
    let base = add_var(&mut b, "base", s_ty);
    let zero = b.zero_init_const(s_ty);
    base.set_initializer(zero, &mut b);
    let base_ptr = base.to_const(&b);
    let normal = ConstantGetElementPtrKind::Normal;
    let inbounds = ConstantGetElementPtrKind::Inbounds;
    let indices = [b.int_const(Type::I64, 4)];
    let c = b.gep_const(normal, Type::I8, base_ptr, None, &indices);
    global(&mut b, "g_plain", c);
    let indices = [
        b.int_const(Type::I64, 0),
        b.int_const(Type::I32, 1),
        b.int_const(Type::I64, 2),
    ];
    let c = b.gep_const(inbounds, s_ty, base_ptr, None, &indices);
    global(&mut b, "g_inbounds", c);
    let indices = [b.int_const(Type::I64, -1)];
    let c = b.gep_const(normal, Type::I32, base_ptr, None, &indices);
    global(&mut b, "g_negative", c);
    let indices = [b.int_const(Type::I64, 0), b.int_const(Type::I32, 1)];
    let inrange = ConstantGetElementPtrInRange { start: 0, end: 32 };
    let c = b.gep_const(inbounds, s_ty, base_ptr, Some(inrange), &indices);
    global(&mut b, "g_inrange", c);
    let c = b.gep_const(normal, Type::I8, base_ptr, None, &[]);
    global(&mut b, "g_no_indices", c);
    check("constants_gep", b);
}

#[test]
fn constants_gep_inrange() {
    let mut b = init("constants_gep_inrange");
    let slots_ty = b.array_type(4, Type::PTR);
    let vt_ty = b.struct_type(TypeStructureKind::Normal, &[slots_ty, slots_ty]);
    let vt = add_var(&mut b, "vtable", vt_ty);
    let zero = b.zero_init_const(vt_ty);
    vt.set_initializer(zero, &mut b);
    vt.set_mutability(Mutability::Constant, &mut b);
    let vt_ptr = vt.to_const(&b);
    let indices = [
        b.int_const(Type::I64, 0),
        b.int_const(Type::I32, 1),
        b.int_const(Type::I64, 2),
    ];
    let inrange = ConstantGetElementPtrInRange {
        start: -16,
        end: 16,
    };
    let c = b.gep_const(
        ConstantGetElementPtrKind::Inbounds,
        vt_ty,
        vt_ptr,
        Some(inrange),
        &indices,
    );
    global(&mut b, "vtable_slot", c);
    let indices = [b.int_const(Type::I64, 8)];
    let inrange = ConstantGetElementPtrInRange { start: 0, end: 8 };
    let c = b.gep_const(
        ConstantGetElementPtrKind::Normal,
        Type::I8,
        vt_ptr,
        Some(inrange),
        &indices,
    );
    global(&mut b, "plain_inrange", c);
    let name = s(&mut b, "narrow");
    let narrow = b.add_variable(name, slots_ty, AddrSpace(270));
    let zero = b.zero_init_const(slots_ty);
    narrow.set_initializer(zero, &mut b);
    let narrow_ptr = narrow.to_const(&b);
    let indices = [b.int_const(Type::I32, 1)];
    let inrange = ConstantGetElementPtrInRange { start: -4, end: 4 };
    let c = b.gep_const(
        ConstantGetElementPtrKind::Inbounds,
        Type::I32,
        narrow_ptr,
        Some(inrange),
        &indices,
    );
    global(&mut b, "narrow_inrange", c);
    check("constants_gep_inrange", b);
}

/// `@name = global i8 0`, as a constant.
fn new_zero_i8(b: &mut Builder, name: &str) -> Constant {
    let x = add_var(b, name, Type::I8);
    set_int_init(b, x, Type::I8, 0);
    x.to_const(b)
}

#[test]
fn constants_binary() {
    let mut b = init("constants_binary");
    let x = new_zero_i8(&mut b, "x");
    let y = new_zero_i8(&mut b, "y");
    let px = b.cast_const(ConstantTag::Ptrtoint, x, Type::I64);
    let py = b.cast_const(ConstantTag::Ptrtoint, y, Type::I64);
    let c = b.bin_const(ConstantTag::Add, px, py);
    global(&mut b, "b_add", c);
    let c = b.bin_const(ConstantTag::Sub, px, py);
    global(&mut b, "b_sub", c);
    let minus_one = b.int_const(Type::I64, -1);
    let c = b.bin_const(ConstantTag::Xor, px, minus_one);
    global(&mut b, "b_xor", c);
    check("constants_binary", b);
}

#[test]
fn constants_binary_flags() {
    let mut b = init("constants_binary_flags");
    let x = new_zero_i8(&mut b, "x");
    let px = b.cast_const(ConstantTag::Ptrtoint, x, Type::I64);
    for (name, tag, rhs) in [
        ("b_add_nsw", ConstantTag::AddNsw, 1),
        ("b_add_nuw", ConstantTag::AddNuw, 2),
        ("b_sub_nsw", ConstantTag::SubNsw, 3),
        ("b_sub_nuw", ConstantTag::SubNuw, 4),
    ] {
        let rhs = b.int_const(Type::I64, rhs);
        let c = b.bin_const(tag, px, rhs);
        global(&mut b, name, c);
    }
    check("constants_binary_flags", b);
}

#[test]
fn constants_binary_shl() {
    let mut b = init("constants_binary_shl");
    let x = new_zero_i8(&mut b, "x");
    let px = b.cast_const(ConstantTag::Ptrtoint, x, Type::I64);
    let ty = b.fn_type(Type::I64, &[], TypeFunctionKind::Normal);
    let f = add_fn(&mut b, ty, "b_shl");
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let three = wip.builder.int_value(Type::I64, 3);
    let shifted = wip.bin(
        FunctionInstructionTag::Shl,
        px.to_value(),
        three,
        b"shifted",
    );
    wip.ret(shifted);
    wip.finish();
    wip.deinit();
    check("constants_binary_shl", b);
}

fn asm_info(
    sideeffect: bool,
    alignstack: bool,
    inteldialect: bool,
    unwind: bool,
) -> ConstantAssemblyInfo {
    ConstantAssemblyInfo {
        sideeffect,
        alignstack,
        inteldialect,
        unwind,
    }
}

#[test]
fn constants_asm() {
    let mut b = init("constants_asm");
    let asm_ty = void_fn(&mut b);
    let f = add_fn(&mut b, asm_ty, "asm_calls");
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    let nop = wip.builder.string(b"nop");
    let no_constraints = wip.builder.string(b"");
    let (t, f) = (true, false);
    let infos = [
        asm_info(f, f, f, f),
        asm_info(t, f, f, f),
        asm_info(f, t, f, f),
        asm_info(t, t, f, f),
        asm_info(f, f, t, f),
        asm_info(t, f, t, f),
        asm_info(f, t, t, f),
        asm_info(t, t, t, f),
        asm_info(f, f, f, t),
        asm_info(t, f, f, t),
        asm_info(f, t, f, t),
        asm_info(t, t, f, t),
        asm_info(f, f, t, t),
        asm_info(t, f, t, t),
        asm_info(f, t, t, t),
        asm_info(t, t, t, t),
    ];
    for info in infos {
        wip.call_asm(
            FunctionAttributes::NONE,
            asm_ty,
            info,
            nop,
            no_constraints,
            &[],
            b"",
        );
    }
    let asm_with_operands_ty =
        wip.builder
            .fn_type(Type::I32, &[Type::I32, Type::I32], TypeFunctionKind::Normal);
    let assembly = wip
        .builder
        .string(b"lea ($1,$2), $0\n\t# \"quoted\" \\ text");
    let constraints = wip.builder.string(b"=r,r,r,~{dirflag},~{fpsr},~{flags}");
    let args = [
        wip.builder.int_value(Type::I32, 1),
        wip.builder.int_value(Type::I32, 2),
    ];
    wip.call_asm(
        FunctionAttributes::NONE,
        asm_with_operands_ty,
        asm_info(f, f, f, f),
        assembly,
        constraints,
        &args,
        b"sum",
    );
    let pause = wip.builder.string(b"pause");
    let direct = wip
        .builder
        .asm_value(asm_ty, asm_info(t, f, f, f), pause, no_constraints);
    wip.call(
        FunctionInstructionCallKind::Normal,
        CallConv::CCC,
        FunctionAttributes::NONE,
        asm_ty,
        direct,
        &[],
        b"",
    );
    let mfence = wip.builder.string(b"mfence");
    let direct_const = wip
        .builder
        .asm_const(asm_ty, asm_info(t, f, f, f), mfence, no_constraints);
    wip.call(
        FunctionInstructionCallKind::Normal,
        CallConv::CCC,
        FunctionAttributes::NONE,
        asm_ty,
        direct_const.to_value(),
        &[],
        b"",
    );
    wip.ret_void();
    wip.finish();
    wip.deinit();
    check("constants_asm", b);
}

#[test]
fn constants_values() {
    let mut b = init("constants_values");
    let ty = b.fn_type(Type::VOID, &[Type::PTR], TypeFunctionKind::Normal);
    let f = add_fn(&mut b, ty, "stores");
    let ty = void_fn(&mut b);
    let decl = add_fn(&mut b, ty, "decl");
    let mut wip = wip_init(&mut b, f);
    let entry = wip.block(0, b"entry");
    let next = wip.block(1, b"next");
    wip.cursor = at(entry);
    let p = wip.arg(0);
    let big = BigInt::from(i128::MIN);
    let store = |wip: &mut WipFunction<'_>, val: Value| {
        wip.store(MemoryAccessKind::Normal, val, p, Alignment::DEFAULT);
    };
    let v = wip.builder.int_value(Type::I32, 7);
    store(&mut wip, v);
    let v = wip.builder.big_int_value(Type::I128, &big);
    store(&mut wip, v);
    let v = wip.builder.fp_value_f128(Type::DOUBLE, cf("2.5"));
    store(&mut wip, v);
    let v = wip.builder.nan_value(Type::FLOAT);
    store(&mut wip, v);
    let v = wip.builder.half_value(0x3555);
    store(&mut wip, v);
    let v = wip.builder.float_value(0.75);
    store(&mut wip, v);
    let v = wip.builder.double_value(-0.125);
    store(&mut wip, v);
    let v = wip
        .builder
        .fp128_value(0x4000_0000_0000_0000_0000_0000_0000_0000);
    store(&mut wip, v);
    let v = wip.builder.x86_fp80_value(0x4000_8000_0000_0000_0000);
    store(&mut wip, v);
    let v = wip.builder.ppc_fp128_value([2.0, 0.0]);
    store(&mut wip, v);
    let v = wip.builder.null_value(Type::PTR);
    store(&mut wip, v);
    let s_ty = wip
        .builder
        .struct_type(TypeStructureKind::Normal, &[Type::I8, Type::I8]);
    let vals = [
        wip.builder.int_const(Type::I8, 1),
        wip.builder.int_const(Type::I8, 2),
    ];
    let v = wip.builder.struct_value(s_ty, &vals);
    store(&mut wip, v);
    let a_ty = wip.builder.array_type(2, Type::I8);
    let vals = [
        wip.builder.int_const(Type::I8, 3),
        wip.builder.int_const(Type::I8, 4),
    ];
    let v = wip.builder.array_value(a_ty, &vals);
    store(&mut wip, v);
    let abc = wip.builder.string(b"abc");
    let v = wip.builder.string_value(abc);
    store(&mut wip, v);
    let v_ty = wip
        .builder
        .vector_type(TypeVectorKind::Normal, 2, Type::I16);
    let vals = [
        wip.builder.int_const(Type::I16, 5),
        wip.builder.int_const(Type::I16, 6),
    ];
    let v = wip.builder.vector_value(v_ty, &vals);
    store(&mut wip, v);
    let seven = wip.builder.int_const(Type::I16, 7);
    let v = wip.builder.splat_value(v_ty, seven);
    store(&mut wip, v);
    let v = wip.builder.zero_init_value(s_ty);
    store(&mut wip, v);
    let v = wip.builder.undef_value(Type::I64);
    store(&mut wip, v);
    let v = wip.builder.poison_value(Type::I64);
    store(&mut wip, v);
    let v = wip.builder.block_addr_value(f, WipFunctionBlockIndex(1));
    store(&mut wip, v);
    let v = wip.builder.dso_local_equivalent_value(decl);
    store(&mut wip, v);
    let v = wip.builder.no_cfi_value(decl);
    store(&mut wip, v);
    let int = wip.builder.int_const(Type::I64, 0x40);
    let v = wip.builder.conv_value(int, Type::PTR);
    store(&mut wip, v);
    let decl_const = decl.to_const(wip.builder);
    let v = wip
        .builder
        .cast_value(ConstantTag::Ptrtoint, decl_const, Type::I64);
    store(&mut wip, v);
    let indices = [wip.builder.int_const(Type::I64, 1)];
    let v = wip.builder.gep_value(
        ConstantGetElementPtrKind::Inbounds,
        Type::I8,
        decl_const,
        None,
        &indices,
    );
    store(&mut wip, v);
    let ptrtoint = wip
        .builder
        .cast_const(ConstantTag::Ptrtoint, decl_const, Type::I64);
    let eight = wip.builder.int_const(Type::I64, 8);
    let v = wip.builder.bin_value(ConstantTag::Add, ptrtoint, eight);
    store(&mut wip, v);
    wip.br(next);
    wip.cursor = at(next);
    wip.ret_void();
    wip.finish();
    wip.deinit();
    check("constants_values", b);
}

// debug.zig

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

/// `b.debugFile(try b.metadataString(filename), try b.metadataString(directory))`.
fn debug_file(b: &mut Builder, filename: &str, directory: Option<&str>) -> Metadata {
    let filename = ms(b, filename);
    let directory = directory.map(|directory| ms(b, directory));
    b.debug_file(Some(filename), directory)
}

/// `b.debugCompileUnit(file, try b.metadataString(producer), enums, globals, .{ .optimized })`.
fn compile_unit(
    b: &mut Builder,
    file: Metadata,
    producer: &str,
    enums: Option<Metadata>,
    globals: Option<Metadata>,
    optimized: bool,
) -> Metadata {
    let producer = ms(b, producer);
    b.debug_compile_unit(
        Some(file),
        Some(producer),
        enums,
        globals,
        MetadataCompileUnitOptions { optimized },
    )
}

/// `try b.addNamedMetadata(try b.string("llvm.dbg.cu"), &.{cus})`.
fn add_dbg_cu(b: &mut Builder, cus: &[Metadata]) {
    let name = b.string(b"llvm.dbg.cu");
    b.add_named_metadata(name, cus);
}

/// The common preamble: a file, a non-optimized `gleam` compile unit,
/// `llvm.dbg.cu` and the module flags.
fn debug_preamble(b: &mut Builder, filename: &str) -> (Metadata, Metadata) {
    let file = debug_file(b, filename, Some("/src"));
    let cu = compile_unit(b, file, "gleam", None, None, false);
    add_dbg_cu(b, &[cu]);
    add_debug_module_flags(b);
    (file, cu)
}

fn sp_options(
    di_flags: MetadataDIFlags,
    sp_flags: MetadataSubprogramDISPFlags,
) -> MetadataSubprogramOptions {
    MetadataSubprogramOptions { di_flags, sp_flags }
}

fn definition() -> MetadataSubprogramDISPFlags {
    MetadataSubprogramDISPFlags {
        definition: true,
        ..MetadataSubprogramDISPFlags::default()
    }
}

fn loc(line: u32, column: u32, scope: Metadata, inlined_at: MetadataOptional) -> DebugLocation {
    DebugLocation::Location(DebugLocationLocation {
        line,
        column,
        scope: scope.to_optional(),
        inlined_at,
    })
}

#[test]
fn debug_compile_unit() {
    let mut b = init("debug_compile_unit");
    let file = debug_file(&mut b, "main.gleam", Some("/src/project"));
    let other_file = debug_file(&mut b, "other.gleam", Some("."));
    let cu = compile_unit(&mut b, file, "gleam 1.13.0", None, None, false);
    let cu_opt = compile_unit(
        &mut b,
        other_file,
        "gleam 1.13.0 (optimized)",
        None,
        None,
        true,
    );
    add_dbg_cu(&mut b, &[cu, cu_opt]);
    add_debug_module_flags(&mut b);
    check("debug_compile_unit", b);
}

#[test]
fn debug_subprogram() {
    let mut b = init("debug_subprogram");
    let file = debug_file(&mut b, "sub.gleam", Some("/src"));
    let cu = compile_unit(&mut b, file, "gleam", None, None, true);
    add_dbg_cu(&mut b, &[cu]);
    add_debug_module_flags(&mut b);
    let int_name = ms(&mut b, "Int");
    let int_ty = b.debug_signed_type(Some(int_name), 64);
    let types = b.metadata_tuple(&[int_ty, int_ty]);
    let fn_ty = b.debug_subroutine_type(Some(types));

    let ty = b.fn_type(Type::I64, &[Type::I64], TypeFunctionKind::Normal);
    let f = add_fn(&mut b, ty, "outer");
    let name = ms(&mut b, "outer");
    let linkage_name = ms(&mut b, "module$outer");
    let sp = b.debug_subprogram(
        Some(file),
        Some(name),
        Some(linkage_name),
        10,
        11,
        Some(fn_ty),
        sp_options(
            MetadataDIFlags {
                prototyped: true,
                visibility: MetadataDIFlagsVisibility::Public,
                ..MetadataDIFlags::default()
            },
            MetadataSubprogramDISPFlags {
                definition: true,
                optimized: true,
                ..MetadataSubprogramDISPFlags::default()
            },
        ),
        Some(cu),
    );
    f.set_subprogram(sp, &mut b);
    let name = ms(&mut b, "inlined");
    let inlined = b.debug_subprogram(
        Some(file),
        Some(name),
        None,
        30,
        30,
        Some(fn_ty),
        sp_options(
            MetadataDIFlags {
                artificial: true,
                no_return: true,
                ..MetadataDIFlags::default()
            },
            MetadataSubprogramDISPFlags {
                definition: true,
                local_to_unit: true,
                ..MetadataSubprogramDISPFlags::default()
            },
        ),
        Some(cu),
    );
    let call_site = b.debug_location(13, 5, sp, None);

    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    wip.debug_location = loc(11, 1, sp, MetadataOptional::NONE);
    let arg = wip.arg(0);
    let one = wip.builder.int_value(Type::I64, 1);
    let a = wip.bin(FunctionInstructionTag::Add, arg, one, b"a");
    let a2 = wip.bin(FunctionInstructionTag::Add, a, a, b"a2");
    wip.debug_location = loc(12, 7, sp, MetadataOptional::NONE);
    let c = wip.bin(FunctionInstructionTag::Mul, a2, a2, b"c");
    wip.debug_location = loc(31, 2, inlined, call_site.to_optional());
    let d = wip.bin(FunctionInstructionTag::Sub, c, a, b"d");
    wip.debug_location = DebugLocation::NoLocation;
    let e = wip.bin(FunctionInstructionTag::Xor, d, a, b"e");
    wip.debug_location = loc(14, 0, sp, MetadataOptional::NONE);
    wip.ret(e);
    wip.finish();
    wip.deinit();

    // A declaration-only subprogram with the remaining flags.
    let name = ms(&mut b, "declared");
    let _decl_sp = b.debug_subprogram(
        Some(file),
        Some(name),
        None,
        50,
        0,
        Some(fn_ty),
        sp_options(
            MetadataDIFlags {
                visibility: MetadataDIFlagsVisibility::Protected,
                fwd_decl: true,
                explicit: true,
                virtual_: true,
                object_pointer: true,
                l_value_reference: true,
                inheritance: MetadataDIFlagsInheritance::MultipleInheritance,
                introduced_virtual: true,
                all_calls_described: true,
                ..MetadataDIFlags::default()
            },
            MetadataSubprogramDISPFlags {
                virtuality: MetadataSubprogramDISPFlagsVirtuality::PureVirtual,
                pure: true,
                elemental: true,
                recursive: true,
                deleted: true,
                obj_c_direct: true,
                ..MetadataSubprogramDISPFlags::default()
            },
        ),
        None,
    );
    let ty = void_fn(&mut b);
    let g = add_fn(&mut b, ty, "has_decl_sp");
    let name = ms(&mut b, "has_decl_sp");
    let types = b.metadata_tuple(&[]);
    let g_ty = b.debug_subroutine_type(Some(types));
    let g_sp = b.debug_subprogram(
        Some(file),
        Some(name),
        None,
        60,
        60,
        Some(g_ty),
        sp_options(
            MetadataDIFlags {
                visibility: MetadataDIFlagsVisibility::Private,
                static_member: true,
                ..MetadataDIFlags::default()
            },
            MetadataSubprogramDISPFlags {
                definition: true,
                main_subprogram: true,
                virtuality: MetadataSubprogramDISPFlagsVirtuality::Virtual,
                ..MetadataSubprogramDISPFlags::default()
            },
        ),
        Some(cu),
    );
    g.set_subprogram(g_sp, &mut b);
    let mut wip_g = wip_init(&mut b, g);
    wip_g.cursor = at(wip_g.block(0, b"entry"));
    wip_g.debug_location = loc(61, 1, g_sp, MetadataOptional::NONE);
    wip_g.ret_void();
    wip_g.finish();
    wip_g.deinit();
    check("debug_subprogram", b);
}

#[test]
fn debug_types() {
    let mut b = init("debug_types");
    let (file, cu) = debug_preamble(&mut b, "types.gleam");

    let name = ms(&mut b, "Bool");
    let bool_ty = b.debug_bool_type(Some(name), 8);
    let name = ms(&mut b, "u8");
    let u8_ty = b.debug_unsigned_type(Some(name), 8);
    let name = ms(&mut b, "i32");
    let i32_ty = b.debug_signed_type(Some(name), 32);
    let name = ms(&mut b, "Float");
    let f64_ty = b.debug_float_type(Some(name), 64);
    let anon_int = b.debug_signed_type(None, 16);

    let ptr_ty = b.debug_pointer_type(None, None, None, 0, Some(u8_ty), 64, 64, 0);
    let name = ms(&mut b, "Byte");
    let typedef_ty = b.debug_typedef_type(Some(name), None, Some(cu), 0, Some(u8_ty), 0, 0, 0);

    let member = |b: &mut Builder, name: &str, ty: Metadata, size: u64, offset: u64| {
        let name = ms(b, name);
        b.debug_member_type(Some(name), None, None, 0, Some(ty), size, size, offset)
    };
    let name = ms(&mut b, "Point");
    let fields = [
        member(&mut b, "x", f64_ty, 64, 0),
        member(&mut b, "y", f64_ty, 64, 64),
    ];
    let fields = b.metadata_tuple(&fields);
    let point = b.debug_struct_type(Some(name), None, Some(cu), 0, None, 128, 64, Some(fields));
    let name = ms(&mut b, "Either");
    let fields = [
        member(&mut b, "int", i32_ty, 32, 0),
        member(&mut b, "float", f64_ty, 64, 0),
    ];
    let fields = b.metadata_tuple(&fields);
    let either = b.debug_union_type(Some(name), None, Some(cu), 0, None, 64, 64, Some(fields));
    let enumerator = |b: &mut Builder, name: &str, unsigned: bool, bits: u32, value: BigInt| {
        let name = ms(b, name);
        b.debug_enumerator(Some(name), unsigned, bits, &value)
    };
    let red = enumerator(&mut b, "Red", true, 8, 0.into());
    let blue = enumerator(&mut b, "Blue", true, 8, 255.into());
    let negative = enumerator(&mut b, "Negative", false, 8, (-1).into());
    let huge = enumerator(&mut b, "Huge", true, 128, (1u128 << 100).into());
    let name = ms(&mut b, "Color");
    let fields = b.metadata_tuple(&[red, blue, negative]);
    let color = b.debug_enumeration_type(
        Some(name),
        None,
        Some(cu),
        0,
        Some(u8_ty),
        8,
        8,
        Some(fields),
    );
    let name = ms(&mut b, "Wide");
    let fields = b.metadata_tuple(&[huge]);
    let wide_enum =
        b.debug_enumeration_type(Some(name), None, Some(cu), 0, None, 128, 128, Some(fields));
    let subrange = |b: &mut Builder, lower: i64, count: i64| {
        let lower = b.int_const(Type::I64, lower);
        let lower = b.metadata_constant(lower);
        let count = b.int_const(Type::I64, count);
        let count = b.metadata_constant(count);
        b.debug_subrange(Some(lower), Some(count))
    };
    let subranges = [subrange(&mut b, 0, 3), subrange(&mut b, 1, 4)];
    let subranges = b.metadata_tuple(&subranges);
    let array = b.debug_array_type(
        None,
        None,
        None,
        0,
        Some(i32_ty),
        32 * 12,
        32,
        Some(subranges),
    );
    let open = b.debug_subrange(None, None);
    let subranges = b.metadata_tuple(&[open]);
    let open_array = b.debug_array_type(None, None, None, 0, Some(u8_ty), 0, 8, Some(subranges));

    let types = b.metadata_tuple(&[
        bool_ty, i32_ty, f64_ty, anon_int, ptr_ty, typedef_ty, point, either, color, wide_enum,
        array, open_array,
    ]);
    let fn_ty = b.debug_subroutine_type(Some(types));
    let ty = void_fn(&mut b);
    let f = add_fn(&mut b, ty, "uses_types");
    let name = ms(&mut b, "uses_types");
    let sp = b.debug_subprogram(
        Some(file),
        Some(name),
        None,
        20,
        20,
        Some(fn_ty),
        sp_options(MetadataDIFlags::default(), definition()),
        Some(cu),
    );
    f.set_subprogram(sp, &mut b);
    define_ret_void(&mut b, f);
    check("debug_types", b);
}

#[test]
fn debug_forward_reference() {
    let mut b = init("debug_forward_reference");
    let file = debug_file(&mut b, "fwd.gleam", Some("/src"));
    let enums_fwd = b.debug_forward_reference();
    let globals_fwd = b.debug_forward_reference();
    let cu = compile_unit(
        &mut b,
        file,
        "gleam",
        Some(enums_fwd),
        Some(globals_fwd),
        false,
    );
    add_dbg_cu(&mut b, &[cu]);
    add_debug_module_flags(&mut b);

    let node_fwd = b.debug_forward_reference();
    let name = ms(&mut b, "Int");
    let int_ty = b.debug_signed_type(Some(name), 64);
    let node_ptr = b.debug_pointer_type(None, None, None, 0, Some(node_fwd), 64, 64, 0);
    let name = ms(&mut b, "Node");
    let value_name = ms(&mut b, "value");
    let value = b.debug_member_type(
        Some(value_name),
        None,
        Some(node_fwd),
        0,
        Some(int_ty),
        64,
        64,
        0,
    );
    let next_name = ms(&mut b, "next");
    let next = b.debug_member_type(
        Some(next_name),
        None,
        Some(node_fwd),
        0,
        Some(node_ptr),
        64,
        64,
        64,
    );
    let fields = b.metadata_tuple(&[value, next]);
    let node = b.debug_struct_type(Some(name), None, Some(cu), 0, None, 128, 64, Some(fields));
    b.resolve_debug_forward_reference(node_fwd, node);

    let name = ms(&mut b, "Kind");
    let one_name = ms(&mut b, "One");
    let one = b.debug_enumerator(Some(one_name), false, 64, &BigInt::from(1));
    let fields = b.metadata_tuple(&[one]);
    let kind = b.debug_enumeration_type(
        Some(name),
        None,
        Some(cu),
        0,
        Some(int_ty),
        64,
        64,
        Some(fields),
    );
    let enums = b.metadata_tuple(&[kind]);
    b.resolve_debug_forward_reference(enums_fwd, enums);

    let head = add_var(&mut b, "head", Type::PTR);
    let null = b.null_const(Type::PTR);
    head.set_initializer(null, &mut b);
    let name = ms(&mut b, "head");
    let var = b.debug_global_var(
        Some(name),
        None,
        Some(file),
        Some(cu),
        7,
        Some(node_ptr),
        head,
        MetadataGlobalVarOptions { local: false },
    );
    let expression = b.debug_expression(&[]);
    let head_expr = b.debug_global_var_expression(Some(var), Some(expression));
    head.set_global_variable_expression(head_expr, &mut b);
    assert!(
        head.get_global_variable_expression(&mut b)
            .unwrap()
            .is_some()
    );
    let globals = b.metadata_tuple(&[head_expr]);
    b.resolve_debug_forward_reference(globals_fwd, globals);
    check("debug_forward_reference", b);
}

#[test]
fn debug_global_vars() {
    let mut b = init("debug_global_vars");
    let file = debug_file(&mut b, "globals.gleam", Some("/src"));
    let name = ms(&mut b, "Int");
    let int_ty = b.debug_signed_type(Some(name), 64);

    let counter = add_var(&mut b, "counter", Type::I64);
    set_int_init(&mut b, counter, Type::I64, 0);
    let hidden = add_var(&mut b, "hidden", Type::I64);
    set_int_init(&mut b, hidden, Type::I64, 1);
    global_of(&b, hidden).set_linkage(Linkage::Internal, &mut b);

    let name = ms(&mut b, "counter");
    let linkage_name = ms(&mut b, "module$counter");
    let var = b.debug_global_var(
        Some(name),
        Some(linkage_name),
        Some(file),
        None,
        3,
        Some(int_ty),
        counter,
        MetadataGlobalVarOptions { local: false },
    );
    let expression = b.debug_expression(&[]);
    let counter_expr = b.debug_global_var_expression(Some(var), Some(expression));
    let name = ms(&mut b, "hidden");
    let var = b.debug_global_var(
        Some(name),
        None,
        Some(file),
        None,
        4,
        Some(int_ty),
        hidden,
        MetadataGlobalVarOptions { local: true },
    );
    // DW_OP_plus_uconst 8
    let expression = b.debug_expression(&[0x23, 8]);
    let hidden_expr = b.debug_global_var_expression(Some(var), Some(expression));
    counter.set_global_variable_expression(counter_expr, &mut b);
    hidden.set_global_variable_expression(hidden_expr, &mut b);
    let producer = ms(&mut b, "gleam");
    let globals = b.metadata_tuple(&[counter_expr, hidden_expr]);
    let cu = b.debug_compile_unit(
        Some(file),
        Some(producer),
        None,
        Some(globals),
        MetadataCompileUnitOptions { optimized: false },
    );
    add_dbg_cu(&mut b, &[cu]);
    add_debug_module_flags(&mut b);
    check("debug_global_vars", b);
}

#[test]
fn debug_metadata_values() {
    let mut b = init("debug_metadata_values");
    let g = add_var(&mut b, "a_global", Type::I32);
    set_int_init(&mut b, g, Type::I32, 0);
    let formatted = b.metadata_string_fmt(format_args!("fmt_{}_{}", "string", 7));
    let name = s(&mut b, "a_global");
    let from_strtab = b.metadata_string_from_strtab_string(name);
    b.metadata_string_bytes.extend_from_slice(b"trailing");
    let trailing = b.trailing_metadata_string();
    let escaped = b.metadata_string(b"quote\" backslash\\ newline\n byte\x01");
    let tuple = b.metadata_tuple_optionals(&[
        formatted.to_metadata().to_optional(),
        from_strtab.to_metadata().to_optional(),
        trailing.to_metadata().to_optional(),
        escaped.to_metadata().to_optional(),
    ]);
    // Each `metadataConstant` right after its constant, as in Zig.
    let mut elements = Vec::new();
    let c = b.int_const(Type::I1, 1);
    elements.push(b.metadata_constant(c));
    let c = b.int_const(Type::I128, -5);
    elements.push(b.metadata_constant(c));
    let c = b.double_const(1.5);
    elements.push(b.metadata_constant(c));
    let c = b.float_const(-0.0);
    elements.push(b.metadata_constant(c));
    let c = g.to_const(&b);
    elements.push(b.metadata_constant(c));
    let c = b.null_const(Type::PTR);
    elements.push(b.metadata_constant(c));
    let c = b.undef_const(Type::I8);
    elements.push(b.metadata_constant(c));
    let c = b.poison_const(Type::I16);
    elements.push(b.metadata_constant(c));
    let ty = b.array_type(2, Type::I8);
    let c = b.zero_init_const(ty);
    elements.push(b.metadata_constant(c));
    let constants = b.metadata_tuple(&elements);
    let nested = b.metadata_tuple(&[tuple, constants, Metadata::EMPTY_TUPLE]);
    let name = b.string(b"values");
    b.add_named_metadata(name, &[tuple, constants, nested]);
    check("debug_metadata_values", b);
}

#[test]
fn debug_strip() {
    let mut b = init_with(b"debug_strip", TRIPLE, DATA_LAYOUT, true);
    let ty = b.fn_type(Type::I32, &[Type::I32], TypeFunctionKind::Normal);
    let f = add_fn(&mut b, ty, "stripped");
    let mut wip = WipFunction::init(
        &mut b,
        WipFunctionInitOptions {
            function: f,
            strip: true,
        },
    );
    wip.cursor = at(wip.block(0, b"entry"));
    let arg = wip.arg(0);
    let one = wip.builder.int_value(Type::I32, 1);
    let r = wip.bin(FunctionInstructionTag::Add, arg, one, b"r");
    wip.ret(r);
    wip.finish();
    wip.deinit();
    check("debug_strip", b);
}

#[test]
fn debug_file_no_directory() {
    let mut b = init("debug_file_no_directory");
    let file = debug_file(&mut b, "lonely.gleam", None);
    let cu = compile_unit(&mut b, file, "gleam", None, None, false);
    add_dbg_cu(&mut b, &[cu]);
    add_debug_module_flags(&mut b);
    check("debug_file_no_directory", b);
}

#[test]
fn debug_subroutine_type_null() {
    let mut b = init("debug_subroutine_type_null");
    let (file, cu) = debug_preamble(&mut b, "sub.gleam");
    let ty = void_fn(&mut b);
    let f = add_fn(&mut b, ty, "untyped");
    let name = ms(&mut b, "untyped");
    let fn_ty = b.debug_subroutine_type(None);
    let sp = b.debug_subprogram(
        Some(file),
        Some(name),
        None,
        1,
        1,
        Some(fn_ty),
        sp_options(MetadataDIFlags::default(), definition()),
        Some(cu),
    );
    f.set_subprogram(sp, &mut b);
    define_ret_void(&mut b, f);
    check("debug_subroutine_type_null", b);
}

#[test]
fn debug_types_file_line() {
    let mut b = init("debug_types_file_line");
    let (file, cu) = debug_preamble(&mut b, "types.gleam");
    let name = ms(&mut b, "Float");
    let f64_ty = b.debug_float_type(Some(name), 64);
    let name = ms(&mut b, "Point");
    let x = ms(&mut b, "x");
    let x = b.debug_member_type(Some(x), Some(file), None, 6, Some(f64_ty), 64, 64, 0);
    let y = ms(&mut b, "y");
    let y = b.debug_member_type(Some(y), Some(file), None, 7, Some(f64_ty), 64, 64, 64);
    let fields = b.metadata_tuple(&[x, y]);
    let point = b.debug_struct_type(
        Some(name),
        Some(file),
        Some(cu),
        5,
        None,
        128,
        64,
        Some(fields),
    );
    let name = ms(&mut b, "Coord");
    let alias = b.debug_typedef_type(Some(name), Some(file), Some(cu), 9, Some(point), 0, 0, 0);
    let lower = b.int_const(Type::I64, 0);
    let lower = b.metadata_constant(lower);
    let count = b.int_const(Type::I64, 4);
    let count = b.metadata_constant(count);
    let subrange = b.debug_subrange(Some(lower), Some(count));
    let subranges = b.metadata_tuple(&[subrange]);
    let vector = b.debug_vector_type(None, None, None, 0, Some(f64_ty), 256, 256, Some(subranges));
    let types = b.metadata_tuple(&[alias, vector]);
    let fn_ty = b.debug_subroutine_type(Some(types));
    let ty = void_fn(&mut b);
    let f = add_fn(&mut b, ty, "uses_types");
    let name = ms(&mut b, "uses_types");
    let sp = b.debug_subprogram(
        Some(file),
        Some(name),
        None,
        20,
        20,
        Some(fn_ty),
        sp_options(MetadataDIFlags::default(), definition()),
        Some(cu),
    );
    f.set_subprogram(sp, &mut b);
    define_ret_void(&mut b, f);
    check("debug_types_file_line", b);
}

#[test]
fn debug_lexical_block() {
    let mut b = init("debug_lexical_block");
    let (file, cu) = debug_preamble(&mut b, "block.gleam");
    let types = b.metadata_tuple(&[]);
    let fn_ty = b.debug_subroutine_type(Some(types));
    let ty = b.fn_type(Type::I32, &[Type::I32], TypeFunctionKind::Normal);
    let f = add_fn(&mut b, ty, "scoped");
    let name = ms(&mut b, "scoped");
    let sp = b.debug_subprogram(
        Some(file),
        Some(name),
        None,
        1,
        1,
        Some(fn_ty),
        sp_options(MetadataDIFlags::default(), definition()),
        Some(cu),
    );
    f.set_subprogram(sp, &mut b);
    let block = b.debug_lexical_block(Some(sp), Some(file), 2, 3);
    let inner = b.debug_lexical_block(Some(block), Some(file), 3, 5);
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    wip.debug_location = loc(2, 4, block, MetadataOptional::NONE);
    let arg = wip.arg(0);
    let a = wip.bin(FunctionInstructionTag::Add, arg, arg, b"a");
    wip.debug_location = loc(3, 6, inner, MetadataOptional::NONE);
    wip.ret(a);
    wip.finish();
    wip.deinit();
    check("debug_lexical_block", b);
}

#[test]
fn debug_lexical_block_same_position() {
    let mut b = init("debug_lexical_block_same_position");
    let (file, cu) = debug_preamble(&mut b, "blocks.gleam");
    let types = b.metadata_tuple(&[]);
    let fn_ty = b.debug_subroutine_type(Some(types));
    let ty = b.fn_type(Type::I32, &[Type::I32], TypeFunctionKind::Normal);
    let f = add_fn(&mut b, ty, "two_blocks");
    let name = ms(&mut b, "two_blocks");
    let sp = b.debug_subprogram(
        Some(file),
        Some(name),
        None,
        1,
        1,
        Some(fn_ty),
        sp_options(MetadataDIFlags::default(), definition()),
        Some(cu),
    );
    f.set_subprogram(sp, &mut b);
    let first = b.debug_lexical_block(Some(sp), Some(file), 2, 3);
    let second = b.debug_lexical_block(Some(sp), Some(file), 2, 3);
    assert_ne!(first, second);
    let mut wip = wip_init(&mut b, f);
    wip.cursor = at(wip.block(0, b"entry"));
    wip.debug_location = loc(2, 4, first, MetadataOptional::NONE);
    let arg = wip.arg(0);
    let a = wip.bin(FunctionInstructionTag::Add, arg, arg, b"a");
    wip.debug_location = loc(2, 4, second, MetadataOptional::NONE);
    let c = wip.bin(FunctionInstructionTag::Mul, a, a, b"c");
    wip.ret(c);
    wip.finish();
    wip.deinit();
    check("debug_lexical_block_same_position", b);
}

#[test]
fn debug_required_fields_none() {
    let mut b = init("debug_required_fields_none");
    let (file, cu) = debug_preamble(&mut b, "required.gleam");
    let nameless_file = b.debug_file(None, None);
    let void_ptr = b.debug_pointer_type(None, None, None, 0, None, 64, 64, 0);
    let name = ms(&mut b, "Int");
    let int_ty = b.debug_signed_type(Some(name), 32);
    let name = ms(&mut b, "Kind");
    let enumerator = b.debug_enumerator(None, false, 32, &BigInt::from(1));
    let fields = b.metadata_tuple(&[enumerator]);
    let kind = b.debug_enumeration_type(
        Some(name),
        Some(nameless_file),
        Some(cu),
        3,
        Some(int_ty),
        32,
        32,
        Some(fields),
    );
    let types = b.metadata_tuple(&[void_ptr, kind]);
    let fn_ty = b.debug_subroutine_type(Some(types));
    let ty = void_fn(&mut b);
    let f = add_fn(&mut b, ty, "uses_nulls");
    let name = ms(&mut b, "uses_nulls");
    let sp = b.debug_subprogram(
        Some(file),
        Some(name),
        None,
        1,
        1,
        Some(fn_ty),
        sp_options(MetadataDIFlags::default(), definition()),
        Some(cu),
    );
    f.set_subprogram(sp, &mut b);
    define_ret_void(&mut b, f);
    check("debug_required_fields_none", b);
}
