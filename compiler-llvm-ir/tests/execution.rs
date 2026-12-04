//! Execution tests: programs built with `Builder`, compiled by
//! `compile::driver` and run, checking what they print.
//!
//! Every program runs three ways:
//!
//! - native, from bitcode, clang `-O0`;
//! - native, from textual IR, clang `-O2`;
//! - on Linux x86_64 hosts, cross-compiled for `aarch64-unknown-linux-gnu`
//!   by `llc` (`-O2`), linked by a cross C compiler and run under
//!   `qemu-aarch64`.
//!
//! Inputs come from volatile loads of globals so that `-O2` cannot fold the
//! operations away. Expected output is computed in Rust.
//!
//! Tools, found on `PATH` (a missing one skips the test, or fails it with
//! `GLEAM_LLVM_IR_REQUIRE_TOOLS=1`):
//!
//! - native: `clang` (LLVM 22)
//! - aarch64: `llc` (LLVM 22), `qemu-aarch64` (or `qemu-aarch64-static`), and a
//!   cross C compiler to link: `$GLEAM_LLVM_IR_AARCH64_CC`, or
//!   `aarch64-linux-gnu-gcc` / `aarch64-unknown-linux-gnu-gcc`. qemu gets
//!   `-L $GLEAM_LLVM_IR_AARCH64_SYSROOT`, or `-L /usr/aarch64-linux-gnu` when
//!   that exists (Debian/Ubuntu `libc6-dev-arm64-cross`), for the dynamic
//!   loader and libc.
#![cfg(not(target_family = "wasm"))]

mod common;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::string::String;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::*;
use gleam_llvm_ir::builder::*;
use gleam_llvm_ir::compile::driver::{
    Driver, DriverError, DriverOptions, Input, OutputKind, ToolKind, find_on_path,
};
use gleam_llvm_ir::compile::{OptLevel, RelocModel};

// Building blocks

/// Declares an external function; `vararg` makes it `(params, ...)`.
fn declare(b: &mut Builder, name: &str, ret: Type, params: &[Type], vararg: bool) -> FunctionIndex {
    let kind = if vararg {
        TypeFunctionKind::Vararg
    } else {
        TypeFunctionKind::Normal
    };
    let ty = b.fn_type(ret, params, kind);
    let name = b.strtab_string(name.as_bytes());
    b.add_function(ty, name, AddrSpace::DEFAULT)
}

/// Defines an internal function with `ret (params)`; its body is built with
/// [`body`].
fn internal(b: &mut Builder, name: &str, ret: Type, params: &[Type]) -> FunctionIndex {
    let f = function(b, name, ret, params);
    f.set_linkage(Linkage::Internal, b);
    f
}

/// A mutable internal global initialised to `init`; returns its address.
fn global(b: &mut Builder, name: &str, init: Constant) -> Value {
    let ty = init.type_of(b);
    let name = b.strtab_string(name.as_bytes());
    let v = b.add_variable(name, ty, AddrSpace::DEFAULT);
    v.set_initializer(init, b);
    v.ptr_const(b).global.set_linkage(Linkage::Internal, b);
    v.to_value(b)
}

fn align(bytes: u64) -> Alignment {
    Alignment::from_byte_units(bytes)
}

/// `load volatile` of a global input, so `-O2` cannot constant-fold it.
fn input(wip: &mut WipFunction<'_>, ty: Type, ptr: Value, bytes: u64) -> Value {
    wip.load(MemoryAccessKind::Volatile, ty, ptr, align(bytes), b"")
}

fn calls(wip: &mut WipFunction<'_>, f: FunctionIndex, args: &[Value]) -> Value {
    let ty = f.type_of(wip.builder);
    let callee = f.to_value(wip.builder);
    call(wip, ty, callee, args)
}

static STRINGS: AtomicUsize = AtomicUsize::new(0);

/// `printf(format, args...)` with a fresh private format string.
fn printf(wip: &mut WipFunction<'_>, printf: FunctionIndex, format: &str, args: &[Value]) {
    let name = format!("fmt.{}", STRINGS.fetch_add(1, Ordering::Relaxed));
    let format = c_string(wip.builder, &name, format);
    let mut all = vec![format];
    all.extend_from_slice(args);
    calls(wip, printf, &all);
}

fn i32v(wip: &mut WipFunction<'_>, value: i64) -> Value {
    wip.builder.int_value(Type::I32, value)
}

fn i64v(wip: &mut WipFunction<'_>, value: i64) -> Value {
    wip.builder.int_value(Type::I64, value)
}

fn sext(wip: &mut WipFunction<'_>, value: Value, ty: Type) -> Value {
    wip.cast(FunctionInstructionTag::Sext, value, ty, b"")
}

fn zext(wip: &mut WipFunction<'_>, value: Value, ty: Type) -> Value {
    wip.cast(FunctionInstructionTag::Zext, value, ty, b"")
}

/// `b` plus a declared `printf` and a `main` whose body `build` emits;
/// `main` then returns 0.
fn program_from(
    mut b: Builder,
    build: impl FnOnce(&mut WipFunction<'_>, FunctionIndex),
) -> Builder {
    let printf_fn = declare(&mut b, "printf", Type::I32, &[Type::PTR], true);
    let main = function(&mut b, "main", Type::I32, &[]);
    let mut wip = body(&mut b, main);
    build(&mut wip, printf_fn);
    let zero = i32v(&mut wip, 0);
    wip.ret(zero);
    finish(wip);
    b
}

// Running

/// Arguments every link needs: libm (`frem` becomes `fmod`) and pthreads.
fn link_args() -> Vec<OsString> {
    vec!["-lm".into(), "-pthread".into()]
}

/// A driver, or `None` after [`skip`] when the tool is unusable.
fn usable(options: DriverOptions) -> Option<Driver> {
    let tool = options.tool;
    match Driver::new(options) {
        Ok(driver) => Some(driver),
        Err(
            error @ (DriverError::NotFound { .. }
            | DriverError::TooOld { .. }
            | DriverError::UnknownVersion { .. }),
        ) => {
            skip(&format!("no usable {tool}: {error}"));
            None
        }
        Err(error) => panic!("{error}"),
    }
}

/// The aarch64 cross toolchain: a C compiler that links and qemu to run.
struct Cross {
    cc: PathBuf,
    qemu: PathBuf,
    sysroot: Option<PathBuf>,
}

/// The aarch64 toolchain on a Linux x86_64 host, `None` on other hosts
/// (silently) or after [`skip`] when a tool is missing.
fn aarch64_cross() -> Option<Cross> {
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return None;
    }
    let cc = match std::env::var_os("GLEAM_LLVM_IR_AARCH64_CC") {
        Some(cc) => Some(PathBuf::from(cc)),
        None => ["aarch64-linux-gnu-gcc", "aarch64-unknown-linux-gnu-gcc"]
            .iter()
            .find_map(|name| find_on_path(name)),
    };
    let Some(cc) = cc else {
        skip("no aarch64 cross C compiler (GLEAM_LLVM_IR_AARCH64_CC, aarch64-linux-gnu-gcc)");
        return None;
    };
    let qemu = tool(&["qemu-aarch64", "qemu-aarch64-static"])?;
    let sysroot = std::env::var_os("GLEAM_LLVM_IR_AARCH64_SYSROOT")
        .map(PathBuf::from)
        .or_else(|| {
            let debian = Path::new("/usr/aarch64-linux-gnu");
            debian.is_dir().then(|| debian.to_path_buf())
        });
    Some(Cross { cc, qemu, sysroot })
}

/// Runs `command`, returning its exit code and stdout.
fn output(mut command: Command) -> (i32, String) {
    let output = command
        .output()
        .unwrap_or_else(|error| panic!("could not run {command:?}: {error}"));
    assert!(
        output.stderr.is_empty() || output.status.success(),
        "{command:?} failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    (
        output.status.code().expect("killed by a signal"),
        String::from_utf8_lossy(&output.stdout).into_owned(),
    )
}

/// Compiles and runs `b` natively at `-O0` (bitcode) and `-O2` (text), and
/// for aarch64 under qemu, checking that each prints `expected` and exits 0.
fn check(name: &str, mut b: Builder, expected: &str) {
    if !host_runs_executables() {
        return;
    }
    let bitcode = bitcode(&mut b);
    let text = text(&mut b);
    let dir = TestDir::new(&format!("exec-{name}"));

    for (opt_level, input, label) in [
        (OptLevel::O0, Input::Bitcode(&bitcode), "O0-bc"),
        (OptLevel::O2, Input::Ir(&text), "O2-ll"),
    ] {
        let Some(driver) = usable(DriverOptions {
            opt_level,
            link_args: link_args(),
            ..DriverOptions::default()
        }) else {
            return;
        };
        let exe = dir.path(&format!("{name}-{label}"));
        driver
            .compile(input, OutputKind::Executable, &exe)
            .unwrap_or_else(|error| panic!("{name} ({label}): {error}\n{text}"));
        let (code, stdout) = run(&exe);
        assert_eq!(code, 0, "{name} ({label}) exit code");
        pretty_assertions::assert_eq!(stdout, expected, "{name} ({label})");
    }

    let Some(cross) = aarch64_cross() else { return };
    let Some(driver) = usable(DriverOptions {
        tool: ToolKind::Llc,
        triple: Some("aarch64-unknown-linux-gnu".into()),
        opt_level: OptLevel::O2,
        reloc_model: RelocModel::Pic,
        linker: Some(cross.cc.clone()),
        link_args: link_args(),
        ..DriverOptions::default()
    }) else {
        return;
    };
    let exe = dir.path(&format!("{name}-aarch64"));
    driver
        .compile(Input::Bitcode(&bitcode), OutputKind::Executable, &exe)
        .unwrap_or_else(|error| panic!("{name} (aarch64): {error}"));
    assert_eq!(elf_machine(&std::fs::read(&exe).unwrap()), Some(EM_AARCH64));
    let mut command = Command::new(&cross.qemu);
    if let Some(sysroot) = &cross.sysroot {
        command.arg("-L").arg(sysroot);
    }
    command.arg(&exe);
    let (code, stdout) = output(command);
    assert_eq!(code, 0, "{name} (aarch64) exit code");
    pretty_assertions::assert_eq!(stdout, expected, "{name} (aarch64)");
}

// Programs

#[test]
fn integer_arithmetic() {
    let (a, c) = (-7i32, 3i32);
    let mut b = host_builder("integer_arithmetic.gleam");
    let ga = {
        let init = b.int_const(Type::I32, a);
        global(&mut b, "a", init)
    };
    let gc = {
        let init = b.int_const(Type::I32, c);
        global(&mut b, "c", init)
    };
    let g127 = {
        let init = b.int_const(Type::I8, 127);
        global(&mut b, "i8_max", init)
    };
    let gbig = {
        let init = b.int_const(Type::I64, 1i64 << 32);
        global(&mut b, "two_pow_32", init)
    };
    let printf_fn = declare(&mut b, "printf", Type::I32, &[Type::PTR], true);
    let main = function(&mut b, "main", Type::I32, &[]);
    let mut wip = body(&mut b, main);
    let x = input(&mut wip, Type::I32, ga, 4);
    let y = input(&mut wip, Type::I32, gc, 4);
    use FunctionInstructionTag as T;
    let ops = [
        ("add", T::Add),
        ("sub", T::Sub),
        ("mul", T::Mul),
        ("sdiv", T::Sdiv),
        ("srem", T::Srem),
        ("udiv", T::Udiv),
        ("urem", T::Urem),
        ("shl", T::Shl),
        ("lshr", T::Lshr),
        ("ashr", T::Ashr),
        ("and", T::And),
        ("or", T::Or),
        ("xor", T::Xor),
    ];
    for (name, tag) in ops {
        let r = wip.bin(tag, x, y, name.as_bytes());
        printf(&mut wip, printf_fn, &format!("{name} %d\n"), &[r]);
    }
    for (name, cond) in [
        ("slt", IntegerCondition::Slt),
        ("ult", IntegerCondition::Ult),
        ("sge", IntegerCondition::Sge),
        ("ne", IntegerCondition::Ne),
    ] {
        let r = wip.icmp(cond, x, y, b"");
        let r = zext(&mut wip, r, Type::I32);
        printf(&mut wip, printf_fn, &format!("{name} %d\n"), &[r]);
    }
    let lt = wip.icmp(IntegerCondition::Slt, x, y, b"");
    let min = wip.select(FastMathKind::Normal, lt, x, y, b"min");
    printf(&mut wip, printf_fn, "min %d\n", &[min]);
    // Wrapping: i8 127 + 1, i64 2^32 * 2^32, and a negation.
    let byte = input(&mut wip, Type::I8, g127, 1);
    let one = wip.builder.int_value(Type::I8, 1);
    let wrapped = wip.bin(T::Add, byte, one, b"wrapped");
    let wrapped = sext(&mut wip, wrapped, Type::I32);
    printf(&mut wip, printf_fn, "i8 wrap %d\n", &[wrapped]);
    let big = input(&mut wip, Type::I64, gbig, 8);
    let square = wip.bin(T::Mul, big, big, b"square");
    printf(&mut wip, printf_fn, "i64 wrap %lld\n", &[square]);
    let neg = wip.neg(x, b"neg");
    printf(&mut wip, printf_fn, "neg %d\n", &[neg]);
    let not = wip.not(x, b"not");
    printf(&mut wip, printf_fn, "not %d\n", &[not]);
    let trunc = wip.cast(T::Trunc, big, Type::I32, b"");
    let wide = sext(&mut wip, x, Type::I64);
    printf(&mut wip, printf_fn, "trunc %d sext %lld\n", &[trunc, wide]);
    let zero = i32v(&mut wip, 0);
    wip.ret(zero);
    finish(wip);

    let (ua, uc) = (a as u32, c as u32);
    let expected = [
        format!("add {}\n", a.wrapping_add(c)),
        format!("sub {}\n", a.wrapping_sub(c)),
        format!("mul {}\n", a.wrapping_mul(c)),
        format!("sdiv {}\n", a / c),
        format!("srem {}\n", a % c),
        format!("udiv {}\n", (ua / uc) as i32),
        format!("urem {}\n", (ua % uc) as i32),
        format!("shl {}\n", a << c),
        format!("lshr {}\n", (ua >> uc) as i32),
        format!("ashr {}\n", a >> c),
        format!("and {}\n", a & c),
        format!("or {}\n", a | c),
        format!("xor {}\n", a ^ c),
        format!("slt {}\n", (a < c) as i32),
        format!("ult {}\n", (ua < uc) as i32),
        format!("sge {}\n", (a >= c) as i32),
        format!("ne {}\n", (a != c) as i32),
        format!("min {}\n", a.min(c)),
        format!("i8 wrap {}\n", 127i8.wrapping_add(1)),
        format!("i64 wrap {}\n", (1i64 << 32).wrapping_mul(1i64 << 32)),
        format!("neg {}\n", -a),
        format!("not {}\n", !a),
        format!("trunc {} sext {}\n", (1i64 << 32) as i32, a as i64),
    ]
    .concat();
    check("integer_arithmetic", b, &expected);
}

#[test]
fn float_arithmetic() {
    let (x, y, f) = (2.5f64, -0.75f64, 0.1f64);
    let mut b = host_builder("float_arithmetic.gleam");
    let gx = {
        let init = b.double_const(x);
        global(&mut b, "x", init)
    };
    let gy = {
        let init = b.double_const(y);
        global(&mut b, "y", init)
    };
    let gf = {
        let init = b.double_const(f);
        global(&mut b, "tenth", init)
    };
    let gi = {
        let init = b.int_const(Type::I32, -7);
        global(&mut b, "minus_seven", init)
    };
    let program = program_from(b, |wip, printf_fn| {
        use FunctionInstructionTag as T;
        let vx = input(wip, Type::DOUBLE, gx, 8);
        let vy = input(wip, Type::DOUBLE, gy, 8);
        for (name, tag) in [
            ("fadd", T::Fadd),
            ("fsub", T::Fsub),
            ("fmul", T::Fmul),
            ("fdiv", T::Fdiv),
            ("frem", T::Frem),
        ] {
            let r = wip.bin(tag, vx, vy, name.as_bytes());
            printf(wip, printf_fn, &format!("{name} %.6f\n"), &[r]);
        }
        let r = wip.bin(T::FmulFast, vx, vx, b"fast");
        printf(wip, printf_fn, "fmul fast %.6f\n", &[r]);
        let neg = wip.un(T::Fneg, vy, b"fneg");
        printf(wip, printf_fn, "fneg %.6f\n", &[neg]);
        for (name, cond) in [
            ("olt", FloatCondition::Olt),
            ("ogt", FloatCondition::Ogt),
            ("oeq", FloatCondition::Oeq),
            ("une", FloatCondition::Une),
        ] {
            let r = wip.fcmp(FastMathKind::Normal, cond, vx, vy, b"");
            let r = zext(wip, r, Type::I32);
            printf(wip, printf_fn, &format!("{name} %d\n"), &[r]);
        }
        let q = wip.bin(T::Fdiv, vx, vy, b"");
        let truncated = wip.cast(T::Fptosi, q, Type::I32, b"");
        let unsigned = wip.cast(T::Fptoui, vx, Type::I32, b"");
        printf(
            wip,
            printf_fn,
            "fptosi %d fptoui %u\n",
            &[truncated, unsigned],
        );
        let vi = input(wip, Type::I32, gi, 4);
        let signed = wip.cast(T::Sitofp, vi, Type::DOUBLE, b"");
        let unsigned = wip.cast(T::Uitofp, vi, Type::DOUBLE, b"");
        printf(
            wip,
            printf_fn,
            "sitofp %.1f uitofp %.1f\n",
            &[signed, unsigned],
        );
        // A float round trip loses precision; varargs promote to double.
        let vf = input(wip, Type::DOUBLE, gf, 8);
        let narrow = wip.cast(T::Fptrunc, vf, Type::FLOAT, b"narrow");
        let sum = wip.bin(T::Fadd, narrow, narrow, b"");
        let wide = wip.cast(T::Fpext, sum, Type::DOUBLE, b"wide");
        printf(wip, printf_fn, "fptrunc+fpext %.12f\n", &[wide]);
    });
    let narrow = f as f32;
    let expected = [
        format!("fadd {:.6}\n", x + y),
        format!("fsub {:.6}\n", x - y),
        format!("fmul {:.6}\n", x * y),
        format!("fdiv {:.6}\n", x / y),
        format!("frem {:.6}\n", x % y),
        format!("fmul fast {:.6}\n", x * x),
        format!("fneg {:.6}\n", -y),
        format!("olt {}\n", (x < y) as i32),
        format!("ogt {}\n", (x > y) as i32),
        format!("oeq {}\n", (x == y) as i32),
        format!("une {}\n", (x != y) as i32),
        format!("fptosi {} fptoui {}\n", (x / y) as i32, x as u32),
        format!("sitofp {:.1} uitofp {:.1}\n", -7.0, (-7i32 as u32) as f64),
        format!("fptrunc+fpext {:.12}\n", (narrow + narrow) as f64),
    ]
    .concat();
    check("float_arithmetic", program, &expected);
}

#[test]
fn aggregates() {
    let mut b = host_builder("aggregates.gleam");
    let pair = b.struct_type(TypeStructureKind::Normal, &[Type::I32, Type::I64]);
    let quad = b.array_type(4, Type::I32);

    // { i32, i64 } make_pair(i32, i64): built with insertvalue.
    let make_pair = internal(&mut b, "make_pair", pair, &[Type::I32, Type::I64]);
    let mut wip = body(&mut b, make_pair);
    let (a, c) = (wip.arg(0), wip.arg(1));
    let value = wip.build_aggregate(pair, &[a, c], b"pair");
    wip.ret(value);
    finish(wip);

    // i64 sum_pair({ i32, i64 }): a struct passed by value.
    let sum_pair = internal(&mut b, "sum_pair", Type::I64, &[pair]);
    let mut wip = body(&mut b, sum_pair);
    let p = wip.arg(0);
    let first = wip.extract_value(p, &[0], b"first");
    let first = sext(&mut wip, first, Type::I64);
    let second = wip.extract_value(p, &[1], b"second");
    let sum = wip.bin(FunctionInstructionTag::Add, first, second, b"sum");
    wip.ret(sum);
    finish(wip);

    // [4 x i32] squares(i32 base): an array returned by value.
    let squares = internal(&mut b, "squares", quad, &[Type::I32]);
    let mut wip = body(&mut b, squares);
    let base = wip.arg(0);
    let mut elems = Vec::new();
    for i in 0..4 {
        let offset = i32v(&mut wip, i);
        let n = wip.bin(FunctionInstructionTag::Add, base, offset, b"");
        elems.push(wip.bin(FunctionInstructionTag::Mul, n, n, b""));
    }
    let array = wip.build_aggregate(quad, &elems, b"squares");
    wip.ret(array);
    finish(wip);

    // A constant struct global, read through a struct GEP.
    let init = {
        let a = b.int_const(Type::I32, 11);
        let c = b.int_const(Type::I64, 1i64 << 40);
        b.struct_const(pair, &[a, c])
    };
    let constant_pair = global(&mut b, "constant_pair", init);
    let g5 = {
        let init = b.int_const(Type::I32, 5);
        global(&mut b, "five", init)
    };

    let program = program_from(b, |wip, printf_fn| {
        let five = input(wip, Type::I32, g5, 4);
        let big = i64v(wip, 1 << 33);
        let p = calls(wip, make_pair, &[five, big]);
        let sum = calls(wip, sum_pair, &[p]);
        printf(wip, printf_fn, "sum_pair %lld\n", &[sum]);

        let array = calls(wip, squares, &[five]);
        let mut total = i32v(wip, 0);
        for i in 0..4 {
            let elem = wip.extract_value(array, &[i], b"");
            total = wip.bin(FunctionInstructionTag::Add, total, elem, b"");
        }
        let last = wip.extract_value(array, &[3], b"");
        printf(wip, printf_fn, "squares %d last %d\n", &[total, last]);

        // In memory: store the array, overwrite element 1 through a GEP, load.
        let slot = wip.alloca(
            FunctionInstructionAllocaKind::Normal,
            quad,
            Value::NONE,
            align(4),
            AddrSpace::DEFAULT,
            b"slot",
        );
        wip.store(MemoryAccessKind::Normal, array, slot, align(4));
        let zero = i64v(wip, 0);
        let one = i64v(wip, 1);
        let elem1 = wip.gep(
            ConstantGetElementPtrKind::Inbounds,
            quad,
            slot,
            &[zero, one],
            b"elem1",
        );
        let hundred = i32v(wip, 100);
        wip.store(MemoryAccessKind::Normal, hundred, elem1, align(4));
        let mut parts = Vec::new();
        for i in 0..4 {
            let index = i64v(wip, i);
            let ptr = wip.gep(
                ConstantGetElementPtrKind::Inbounds,
                Type::I32,
                slot,
                &[index],
                b"",
            );
            parts.push(wip.load(MemoryAccessKind::Normal, Type::I32, ptr, align(4), b""));
        }
        printf(wip, printf_fn, "memory %d %d %d %d\n", &parts);

        // A struct in memory: store whole, update a field, load whole.
        let pslot = wip.alloca(
            FunctionInstructionAllocaKind::Normal,
            pair,
            Value::NONE,
            align(8),
            AddrSpace::DEFAULT,
            b"pslot",
        );
        wip.store(MemoryAccessKind::Normal, p, pslot, align(8));
        let field = wip.gep_struct(pair, pslot, 0, b"field0");
        let seven = i32v(wip, 7);
        wip.store(MemoryAccessKind::Normal, seven, field, align(8));
        let reloaded = wip.load(MemoryAccessKind::Normal, pair, pslot, align(8), b"");
        let sum = calls(wip, sum_pair, &[reloaded]);
        printf(wip, printf_fn, "struct memory %lld\n", &[sum]);

        let field = wip.gep_struct(pair, constant_pair, 1, b"");
        let value = wip.load(MemoryAccessKind::Volatile, Type::I64, field, align(8), b"");
        printf(wip, printf_fn, "global field %lld\n", &[value]);
    });
    let sq: Vec<i32> = (5..9).map(|n| n * n).collect();
    let expected = [
        format!("sum_pair {}\n", 5 + (1i64 << 33)),
        format!("squares {} last {}\n", sq.iter().sum::<i32>(), sq[3]),
        format!("memory {} 100 {} {}\n", sq[0], sq[2], sq[3]),
        format!("struct memory {}\n", 7 + (1i64 << 33)),
        format!("global field {}\n", 1i64 << 40),
    ]
    .concat();
    check("aggregates", program, &expected);
}

#[test]
fn atomics() {
    let mut b = host_builder("atomics.gleam");
    let counter = {
        let init = b.int_const(Type::I32, 10);
        global(&mut b, "counter", init)
    };
    let wide = {
        let init = b.int_const(Type::I64, -3);
        global(&mut b, "wide", init)
    };
    let program = program_from(b, |wip, printf_fn| {
        use AtomicOrdering as O;
        use FunctionInstructionAtomicRmwOperation as Rmw;
        let rmw = |wip: &mut WipFunction<'_>, op: Rmw, ptr: Value, val: Value, bytes: u64| {
            wip.atomicrmw(
                MemoryAccessKind::Normal,
                op,
                ptr,
                val,
                SyncScope::System,
                O::SeqCst,
                align(bytes),
                b"",
            )
        };
        let five = i32v(wip, 5);
        let old = rmw(wip, Rmw::Add, counter, five, 4);
        printf(wip, printf_fn, "add old %d\n", &[old]);
        let hundred = i32v(wip, 100);
        let old = rmw(wip, Rmw::Xchg, counter, hundred, 4);
        printf(wip, printf_fn, "xchg old %d\n", &[old]);
        for (expected, new) in [(100, 7), (100, 8)] {
            let cmp = i32v(wip, expected);
            let new = i32v(wip, new);
            let pair = wip.cmpxchg(
                FunctionInstructionCmpXchgKind::Strong,
                MemoryAccessKind::Normal,
                counter,
                cmp,
                new,
                SyncScope::System,
                O::AcqRel,
                O::Acquire,
                align(4),
                b"",
            );
            let seen = wip.extract_value(pair, &[0], b"");
            let ok = wip.extract_value(pair, &[1], b"");
            let ok = zext(wip, ok, Type::I32);
            printf(wip, printf_fn, "cmpxchg %d %d\n", &[seen, ok]);
        }
        let loaded = wip.load_atomic(
            MemoryAccessKind::Normal,
            Type::I32,
            counter,
            SyncScope::System,
            O::SeqCst,
            align(4),
            b"",
        );
        printf(wip, printf_fn, "load %d\n", &[loaded]);
        let value = i32v(wip, 42);
        wip.store_atomic(
            MemoryAccessKind::Normal,
            value,
            counter,
            SyncScope::System,
            O::Release,
            align(4),
        );
        wip.fence(SyncScope::System, O::SeqCst);
        let loaded = wip.load_atomic(
            MemoryAccessKind::Volatile,
            Type::I32,
            counter,
            SyncScope::System,
            O::Acquire,
            align(4),
            b"",
        );
        printf(wip, printf_fn, "store/load %d\n", &[loaded]);
        let nine = i64v(wip, 9);
        let old_max = rmw(wip, Rmw::Max, wide, nine, 8);
        let one = i64v(wip, 1);
        let old_umin = rmw(wip, Rmw::Umin, wide, one, 8);
        let mask = i64v(wip, 0xff);
        let old_or = rmw(wip, Rmw::Or, wide, mask, 8);
        let now = wip.load_atomic(
            MemoryAccessKind::Normal,
            Type::I64,
            wide,
            SyncScope::Singlethread,
            O::Monotonic,
            align(8),
            b"",
        );
        printf(
            wip,
            printf_fn,
            "i64 %lld %lld %lld %lld\n",
            &[old_max, old_umin, old_or, now],
        );
    });
    let expected = "add old 10\nxchg old 15\ncmpxchg 100 1\ncmpxchg 7 0\nload 7\n\
                    store/load 42\ni64 -3 9 1 255\n";
    check("atomics", program, expected);
}

#[test]
fn intrinsics() {
    let mut b = host_builder("intrinsics.gleam");
    let source = {
        let text = b.string(b"abcdefghijklmno\0");
        let init = b.string_const(text);
        global(&mut b, "source", init)
    };
    let inputs: Vec<Value> = [
        ("int_max", i32::MAX as i64),
        ("pattern", 0xF0F0),
        ("one", 1),
        ("eight", 8),
        ("bytes", 0x11223344),
        ("minus_five", -5),
        ("big", 65536),
    ]
    .into_iter()
    .map(|(name, value)| {
        let init = b.int_const(Type::I32, value);
        global(&mut b, name, init)
    })
    .collect();
    let program = program_from(b, |wip, printf_fn| {
        let v: Vec<Value> = inputs
            .iter()
            .map(|&ptr| input(wip, Type::I32, ptr, 4))
            .collect();
        let (int_max, pattern, one, eight, bytes, minus_five, big) =
            (v[0], v[1], v[2], v[3], v[4], v[5], v[6]);
        let intrinsic = |wip: &mut WipFunction<'_>, id: Intrinsic, args: &[Value]| {
            wip.call_intrinsic(
                FastMathKind::Normal,
                FunctionAttributes::NONE,
                id,
                &[Type::I32],
                args,
                b"",
            )
        };

        // memcpy the string into a buffer, memset the middle, print it.
        let buf_ty = wip.builder.array_type(16, Type::I8);
        let buf = wip.alloca(
            FunctionInstructionAllocaKind::Normal,
            buf_ty,
            Value::NONE,
            align(1),
            AddrSpace::DEFAULT,
            b"buf",
        );
        let sixteen = i64v(wip, 16);
        wip.call_mem_cpy(
            buf,
            align(1),
            source,
            align(1),
            sixteen,
            MemoryAccessKind::Normal,
            false,
        );
        let four = i64v(wip, 4);
        let middle = wip.gep(
            ConstantGetElementPtrKind::Inbounds,
            Type::I8,
            buf,
            &[four],
            b"",
        );
        let star = wip.builder.int_value(Type::I8, b'*' as i64);
        let six = i64v(wip, 6);
        wip.call_mem_set(middle, align(1), star, six, MemoryAccessKind::Normal, false);
        printf(wip, printf_fn, "mem %s\n", &[buf]);

        for (name, id, lhs, rhs) in [
            ("sadd", Intrinsic::SaddWithOverflow, int_max, one),
            ("sadd", Intrinsic::SaddWithOverflow, eight, minus_five),
            ("umul", Intrinsic::UmulWithOverflow, big, big),
            ("umul", Intrinsic::UmulWithOverflow, big, eight),
        ] {
            let pair = intrinsic(wip, id, &[lhs, rhs]);
            let value = wip.extract_value(pair, &[0], b"");
            let overflow = wip.extract_value(pair, &[1], b"");
            let overflow = zext(wip, overflow, Type::I32);
            printf(
                wip,
                printf_fn,
                &format!("{name} %d %d\n"),
                &[value, overflow],
            );
        }
        let ctpop = intrinsic(wip, Intrinsic::Ctpop, &[pattern]);
        let ctlz = intrinsic(wip, Intrinsic::Ctlz, &[one, Value::FALSE]);
        let cttz = intrinsic(wip, Intrinsic::Cttz, &[eight, Value::FALSE]);
        printf(wip, printf_fn, "bits %d %d %d\n", &[ctpop, ctlz, cttz]);
        let bswap = intrinsic(wip, Intrinsic::Bswap, &[bytes]);
        let abs = intrinsic(wip, Intrinsic::Abs, &[minus_five, Value::FALSE]);
        let smax = intrinsic(wip, Intrinsic::Smax, &[minus_five, one]);
        printf(
            wip,
            printf_fn,
            "bswap %x abs %d smax %d\n",
            &[bswap, abs, smax],
        );
    });
    let expected = [
        "mem abcd******klmno\n".to_owned(),
        format!("sadd {} 1\n", i32::MAX.wrapping_add(1)),
        "sadd 3 0\n".to_owned(),
        "umul 0 1\n".to_owned(),
        format!("umul {} 0\n", 65536 * 8),
        format!(
            "bits {} {} {}\n",
            0xF0F0u32.count_ones(),
            1u32.leading_zeros(),
            8u32.trailing_zeros()
        ),
        format!("bswap {:x} abs 5 smax 1\n", 0x11223344u32.swap_bytes()),
    ]
    .concat();
    check("intrinsics", program, &expected);
}

#[test]
fn varargs_printf() {
    let mut b = host_builder("varargs.gleam");
    let gd = {
        let init = b.double_const(-1.25);
        global(&mut b, "d", init)
    };
    let gf = {
        let init = b.float_const(3.5);
        global(&mut b, "f", init)
    };
    let program = program_from(b, |wip, printf_fn| {
        let word = c_string(wip.builder, "word", "gleam");
        let d = input(wip, Type::DOUBLE, gd, 8);
        let f = input(wip, Type::FLOAT, gf, 4);
        // C's default argument promotion: float is passed as double.
        let f = wip.cast(FunctionInstructionTag::Fpext, f, Type::DOUBLE, b"");
        let c = i32v(wip, b'x' as i64);
        let big = i64v(wip, -9_000_000_000);
        let byte = wip.builder.int_value(Type::I8, -2);
        let byte = sext(wip, byte, Type::I32);
        // More integer and float arguments than either ABI passes in
        // registers, so some go on the stack.
        let mut args = vec![word, d, f, c, big, byte];
        for i in 1..=8 {
            args.push(i32v(wip, i));
        }
        for i in 1..=9 {
            args.push(wip.builder.double_value(i as f64 / 4.0));
        }
        let format = [
            "%s %.2f %.1f %c %lld %d",
            " %d %d %d %d %d %d %d %d",
            " %.2f %.2f %.2f %.2f %.2f %.2f %.2f %.2f %.2f\n",
        ]
        .concat();
        printf(wip, printf_fn, &format, &args);
        // printf's own return value: the number of bytes written.
        let n = {
            let s = c_string(wip.builder, "short", "%d\n");
            let ty = printf_fn.type_of(wip.builder);
            let callee = printf_fn.to_value(wip.builder);
            let seven = i32v(wip, 7);
            call(wip, ty, callee, &[s, seven])
        };
        printf(wip, printf_fn, "returned %d\n", &[n]);
    });
    let quarters: Vec<String> = (1..=9).map(|i| format!("{:.2}", i as f64 / 4.0)).collect();
    let expected = format!(
        "gleam -1.25 3.5 x -9000000000 -2 1 2 3 4 5 6 7 8 {}\n7\nreturned 2\n",
        quarters.join(" ")
    );
    check("varargs_printf", program, &expected);
}

#[test]
fn thread_local_storage() {
    let mut b = host_builder("tls.gleam");
    let tls = {
        let init = b.int_const(Type::I32, 1);
        let name = b.strtab_string(b"tls_counter");
        let v = b.add_variable(name, Type::I32, AddrSpace::DEFAULT);
        v.set_initializer(init, &mut b);
        v.set_thread_local(ThreadLocal::Generaldynamic, &mut b);
        v.ptr_const(&b)
            .global
            .set_linkage(Linkage::Internal, &mut b);
        v.to_value(&b)
    };
    let printf_fn = declare(&mut b, "printf", Type::I32, &[Type::PTR], true);
    let pthread_create = declare(
        &mut b,
        "pthread_create",
        Type::I32,
        &[Type::PTR, Type::PTR, Type::PTR, Type::PTR],
        false,
    );
    let pthread_join = declare(
        &mut b,
        "pthread_join",
        Type::I32,
        &[Type::I64, Type::PTR],
        false,
    );

    /// `llvm.threadlocal.address(@tls_counter)`, as clang emits it.
    fn address(wip: &mut WipFunction<'_>, tls: Value) -> Value {
        wip.call_intrinsic(
            FastMathKind::Normal,
            FunctionAttributes::NONE,
            Intrinsic::ThreadlocalAddress,
            &[Type::PTR],
            &[tls],
            b"",
        )
    }

    // The thread sees its own copy, still at the initial value.
    let worker = internal(&mut b, "worker", Type::PTR, &[Type::PTR]);
    let mut wip = body(&mut b, worker);
    let ptr = address(&mut wip, tls);
    let before = wip.load(MemoryAccessKind::Volatile, Type::I32, ptr, align(4), b"");
    let twenty = i32v(&mut wip, 20);
    wip.store(MemoryAccessKind::Volatile, twenty, ptr, align(4));
    let after = wip.load(MemoryAccessKind::Volatile, Type::I32, ptr, align(4), b"");
    printf(&mut wip, printf_fn, "worker %d -> %d\n", &[before, after]);
    let null = wip.builder.null_value(Type::PTR);
    wip.ret(null);
    finish(wip);

    let main = function(&mut b, "main", Type::I32, &[]);
    let mut wip = body(&mut b, main);
    let ptr = address(&mut wip, tls);
    let ten = i32v(&mut wip, 10);
    wip.store(MemoryAccessKind::Volatile, ten, ptr, align(4));
    let value = wip.load(MemoryAccessKind::Volatile, Type::I32, ptr, align(4), b"");
    printf(&mut wip, printf_fn, "main %d\n", &[value]);
    // pthread_t is an integer (Linux) or a pointer (macOS): 8 bytes either way.
    let thread = wip.alloca(
        FunctionInstructionAllocaKind::Normal,
        Type::I64,
        Value::NONE,
        align(8),
        AddrSpace::DEFAULT,
        b"thread",
    );
    let null = wip.builder.null_value(Type::PTR);
    let worker_ptr = worker.to_value(wip.builder);
    let created = calls(&mut wip, pthread_create, &[thread, null, worker_ptr, null]);
    let handle = wip.load(MemoryAccessKind::Normal, Type::I64, thread, align(8), b"");
    let joined = calls(&mut wip, pthread_join, &[handle, null]);
    let ptr = address(&mut wip, tls);
    let value = wip.load(MemoryAccessKind::Volatile, Type::I32, ptr, align(4), b"");
    printf(
        &mut wip,
        printf_fn,
        "main %d (create %d join %d)\n",
        &[value, created, joined],
    );
    let zero = i32v(&mut wip, 0);
    wip.ret(zero);
    finish(wip);

    let ir = text(&mut b);
    assert!(
        ir.contains("@tls_counter = internal thread_local global i32 1"),
        "{ir}"
    );
    check(
        "thread_local_storage",
        b,
        "main 10\nworker 1 -> 20\nmain 10 (create 0 join 0)\n",
    );
}

#[test]
fn hello_printf() {
    let b = program_from(host_builder("hello_printf.gleam"), |wip, printf_fn| {
        let n = i32v(wip, 42);
        printf(wip, printf_fn, "hello %d\n", &[n]);
    });
    check("hello_printf", b, "hello 42\n");
}
