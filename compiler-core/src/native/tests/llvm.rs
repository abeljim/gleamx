//! Tests of `native::llvm` and the C runtime: hand-written NIR modules (with
//! `Dup`/`Drop` placed by hand, as `rc` would) are compiled to bitcode,
//! linked by clang with the runtime and `llvm_ffi.c`, and run with
//! `GLEAM_RT_CHECK_LEAKS=1`, at `-O0` and `-O2`.
//!
//! When clang 22 is not on `PATH` the tests print `skipped:` and pass, unless
//! `GLEAM_NATIVE_REQUIRE_TOOLS=1`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use ecow::EcoString;
use gleam_llvm_ir::compile::driver::{Tool, ToolKind, find_on_path};

use crate::native::llvm;
use crate::native::nir::{
    Constant, ConstantValue, Expr, External, Function, JoinId, Linkage, Module, ObjectLayout,
    PanicKind, PrimOp, Repr, Stmt, SwitchOn, Var, VarInfo,
};
use crate::native::runtime;

const I: Repr = Repr::Immediate;
const B: Repr = Repr::Boxed;
const A: Repr = Repr::Any;

const MAX_INT: i64 = (1 << 62) - 1;
const MIN_INT: i64 = -(1 << 62);

const FFI_C: &str = include_str!("llvm_ffi.c");
const RUNTIME_STRESS_C: &str = include_str!("runtime_stress.c");

// --- Building NIR --------------------------------------------------------

enum Op {
    Let(Var, Expr),
    Dup(Var),
    Drop(Var),
}

/// Builds a function: `let_`, `dup` and `drop` append to the current
/// sequence of statements; `end` closes it with a final statement.
/// `begin` starts a nested sequence (a branch or a join point body).
struct F {
    symbol: EcoString,
    linkage: Linkage,
    params: Vec<Var>,
    vars: Vec<VarInfo>,
    line: u32,
    sequences: Vec<Vec<Op>>,
}

impl F {
    fn new(symbol: &str) -> F {
        F {
            symbol: symbol.into(),
            linkage: Linkage::Public,
            params: Vec::new(),
            vars: Vec::new(),
            line: 1,
            sequences: vec![Vec::new()],
        }
    }

    fn private(mut self) -> F {
        self.linkage = Linkage::Private;
        self
    }

    fn line(mut self, line: u32) -> F {
        self.line = line;
        self
    }

    fn var(&mut self, repr: Repr) -> Var {
        self.vars.push(VarInfo::new(None, repr));
        Var(self.vars.len() as u32 - 1)
    }

    fn param(&mut self, repr: Repr) -> Var {
        let var = self.var(repr);
        self.params.push(var);
        var
    }

    fn ops(&mut self) -> &mut Vec<Op> {
        self.sequences.last_mut().expect("a sequence")
    }

    fn let_(&mut self, repr: Repr, expr: Expr) -> Var {
        let var = self.var(repr);
        self.bind(var, expr);
        var
    }

    fn bind(&mut self, var: Var, expr: Expr) {
        self.ops().push(Op::Let(var, expr));
    }

    fn dup(&mut self, var: Var) {
        self.ops().push(Op::Dup(var));
    }

    fn drop(&mut self, var: Var) {
        self.ops().push(Op::Drop(var));
    }

    fn begin(&mut self) {
        self.sequences.push(Vec::new());
    }

    fn end(&mut self, last: Stmt) -> Stmt {
        let ops = self.sequences.pop().expect("a sequence");
        ops.into_iter().rev().fold(last, |body, op| {
            let body = Box::new(body);
            match op {
                Op::Let(var, expr) => Stmt::Let { var, expr, body },
                Op::Dup(var) => Stmt::Dup { var, body },
                Op::Drop(var) => Stmt::Drop { var, body },
            }
        })
    }

    fn finish(mut self, last: Stmt) -> Function {
        let body = self.end(last);
        assert!(self.sequences.is_empty(), "unclosed sequence");
        Function {
            symbol: self.symbol,
            linkage: self.linkage,
            params: self.params,
            vars: self.vars,
            body,
            line: self.line,
            borrowed: vec![],
            borrowed_return: None,
            lent: vec![],
        }
    }

    // Shorthands.

    fn int(&mut self, n: i64) -> Var {
        self.let_(I, Expr::Int(n))
    }

    fn string(&mut self, text: &str) -> Var {
        self.let_(B, Expr::String(text.into()))
    }

    /// A static `FLOAT` object.
    fn float(&mut self, x: f64) -> Var {
        self.let_(B, Expr::Float(x))
    }

    /// An unboxed `Float`.
    fn unboxed_float(&mut self, x: f64) -> Var {
        self.let_(Repr::Float, Expr::Float(x))
    }

    fn nil(&mut self) -> Var {
        self.let_(I, Expr::Nullary { tag: 0 })
    }

    fn prim(&mut self, repr: Repr, op: PrimOp, args: &[Var]) -> Var {
        self.let_(
            repr,
            Expr::Prim {
                op,
                args: args.to_vec(),
            },
        )
    }

    fn external(&mut self, repr: Repr, symbol: &str, args: &[Var]) -> Var {
        self.let_(
            repr,
            Expr::CallExternal {
                symbol: symbol.into(),
                args: args.to_vec(),
            },
        )
    }

    fn call(&mut self, repr: Repr, symbol: &str, args: &[Var]) -> Var {
        self.let_(
            repr,
            Expr::Call {
                symbol: symbol.into(),
                args: args.to_vec(),
            },
        )
    }

    fn construct(&mut self, repr: Repr, tag: u32, fields: &[Var]) -> Var {
        self.let_(
            repr,
            Expr::Construct {
                tag,
                fields: fields.to_vec(),
                raw: 0,
            },
        )
    }

    fn field(&mut self, repr: Repr, object: Var, index: u32, count: u32) -> Var {
        self.let_(
            repr,
            Expr::Field {
                object,
                index,
                layout: ObjectLayout::fields(count),
            },
        )
    }

    fn print_int(&mut self, var: Var) {
        let _ = self.external(I, "test_print_int", &[var]);
    }

    /// Prints a `Float`, boxing it first if it is unboxed.
    fn print_float(&mut self, var: Var) {
        if self.vars[var.0 as usize].repr == Repr::Float {
            let boxed = self.prim(B, PrimOp::FloatBox, &[var]);
            let _ = self.external(I, "test_print_float", &[boxed]);
            self.drop(boxed);
        } else {
            let _ = self.external(I, "test_print_float", &[var]);
        }
    }

    fn print_string(&mut self, var: Var) {
        let _ = self.external(I, "test_print_string", &[var]);
    }

    fn print_bool(&mut self, var: Var) {
        let _ = self.external(I, "test_print_bool", &[var]);
    }

    /// Prints the result of an Int primitive.
    fn print_prim_int(&mut self, op: PrimOp, args: &[Var]) {
        let result = self.prim(A, op, args);
        self.print_int(result);
        self.drop(result);
    }

    /// Prints the result of a primitive returning a Bool.
    fn print_prim_bool(&mut self, op: PrimOp, args: &[Var]) {
        let result = self.prim(I, op, args);
        self.print_bool(result);
    }

    /// `return Nil`
    fn return_nil(&mut self) -> Stmt {
        let nil = self.nil();
        Stmt::Return(nil)
    }
}

fn jump(id: u32, args: &[Var]) -> Stmt {
    Stmt::Jump {
        id: JoinId(id),
        args: args.to_vec(),
    }
}

fn module(name: &str, functions: Vec<Function>) -> Module {
    Module {
        name: name.into(),
        functions,
        constants: Vec::new(),
        externals: Vec::new(),
        custom_types: Vec::new(),
    }
}

fn constant(symbol: &str, value: ConstantValue) -> Constant {
    Constant {
        symbol: symbol.into(),
        linkage: Linkage::Public,
        value,
    }
}

// --- Compiling and running -----------------------------------------------

fn tools_required() -> bool {
    std::env::var("GLEAM_NATIVE_REQUIRE_TOOLS").is_ok_and(|value| value == "1")
}

fn skip(reason: &str) {
    if tools_required() {
        panic!("GLEAM_NATIVE_REQUIRE_TOOLS=1 but {reason}");
    }
    eprintln!("skipped: {reason}");
}

/// clang 22 or newer, or `None` after [`skip`].
pub(super) fn clang() -> Option<PathBuf> {
    static CLANG: OnceLock<Result<PathBuf, String>> = OnceLock::new();
    let found = CLANG.get_or_init(|| match Tool::find(ToolKind::Clang) {
        Ok(tool) => Ok(tool.path().to_path_buf()),
        Err(error) => Err(error.to_string()),
    });
    match found {
        Ok(path) => Some(path.clone()),
        Err(error) => {
            skip(&format!("no clang 22: {error}"));
            None
        }
    }
}

/// LLVM's `opt`, to verify modules, if it is on `PATH`.
fn opt() -> Option<PathBuf> {
    find_on_path("opt-22").or_else(|| find_on_path("opt"))
}

/// A fresh directory, removed when dropped.
pub(super) struct TestDir(PathBuf);

impl TestDir {
    pub(super) fn new(name: &str) -> TestDir {
        let dir =
            std::env::temp_dir().join(format!("gleam-native-llvm-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create test directory");
        TestDir(dir)
    }

    pub(super) fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    pub(super) fn write(&self, name: &str, contents: impl AsRef<[u8]>) -> PathBuf {
        let path = self.path(name);
        std::fs::write(&path, contents).expect("write test file");
        path
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Debug)]
pub(super) struct Run {
    pub(super) status: i32,
    pub(super) stdout: String,
    pub(super) stderr: String,
}

pub(super) fn command_output(command: &mut Command) -> std::process::Output {
    command
        .output()
        .unwrap_or_else(|error| panic!("could not run {command:?}: {error}"))
}

pub(super) fn verify(bitcode: &Path) {
    let Some(opt) = opt() else { return };
    let output = command_output(
        Command::new(opt)
            .arg("-passes=verify")
            .arg("-disable-output")
            .arg(bitcode),
    );
    assert!(
        output.status.success(),
        "{} does not verify:\n{}",
        bitcode.display(),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Compiles `modules` with an entry calling `<main module>.main`, links them
/// with the runtime and the test externals at `-O0` and `-O2`, and runs them
/// with leak checking. `None` if clang is missing.
pub(super) fn run(name: &str, modules: &[Module]) -> Option<Vec<Run>> {
    run_with_tests(name, modules, &[])
}

/// [`run`], with an entry module listing `tests` in `gleam_rt_tests`.
fn run_with_tests(
    name: &str,
    modules: &[Module],
    tests: &[(EcoString, EcoString, crate::native::nir::Symbol)],
) -> Option<Vec<Run>> {
    let clang = clang()?;
    let dir = TestDir::new(name);
    let mut inputs = Vec::new();
    for (index, module) in modules.iter().enumerate() {
        let path = dir.write(&format!("module{index}.bc"), llvm::module(module, None));
        verify(&path);
        inputs.push(path);
    }
    let main = format!("{}.main", modules.first().expect("a module").name);
    let entry = dir.write("entry.bc", llvm::entry(&main.into(), tests));
    verify(&entry);
    inputs.push(entry);
    let _ = dir.write("gleam_rt.h", runtime::GLEAM_RT_H);
    inputs.push(dir.write("gleam_rt.c", runtime::GLEAM_RT_C));
    inputs.push(dir.write("ffi.c", FFI_C));

    let mut runs = Vec::new();
    for opt_level in ["-O0", "-O2"] {
        let exe = dir.path(&format!("program{opt_level}"));
        let output = command_output(
            Command::new(&clang)
                .arg(opt_level)
                .arg("-w")
                .args(&inputs)
                .arg("-lm")
                .arg("-pthread")
                .arg("-o")
                .arg(&exe),
        );
        assert!(
            output.status.success(),
            "clang {opt_level} failed:\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let output = command_output(Command::new(&exe).env("GLEAM_RT_CHECK_LEAKS", "1"));
        runs.push(Run {
            status: output.status.code().expect("killed by a signal"),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }
    Some(runs)
}

/// Runs the program and checks it exits with 0, prints `stdout` and leaks
/// nothing.
fn check(name: &str, modules: &[Module], stdout: &str) {
    let Some(runs) = run(name, modules) else {
        return;
    };
    for (run, opt_level) in runs.iter().zip(["-O0", "-O2"]) {
        assert_eq!(
            (run.status, run.stdout.as_str()),
            (0, stdout),
            "{name} at {opt_level}, stderr:\n{}",
            run.stderr
        );
    }
}

/// Runs a program that panics and checks the exit status, stdout and that
/// stderr contains each of `stderr`.
fn check_failure(name: &str, modules: &[Module], status: i32, stdout: &str, stderr: &[&str]) {
    let Some(runs) = run(name, modules) else {
        return;
    };
    for (run, opt_level) in runs.iter().zip(["-O0", "-O2"]) {
        assert_eq!(
            (run.status, run.stdout.as_str()),
            (status, stdout),
            "{name} at {opt_level}, stderr:\n{}",
            run.stderr
        );
        for line in stderr {
            assert!(
                run.stderr.contains(line),
                "{name} at {opt_level}: stderr does not contain {line:?}:\n{}",
                run.stderr
            );
        }
    }
}

// --- Tests without tools -------------------------------------------------

#[test]
fn bitcode_has_magic() {
    let mut f = F::new("magic.main");
    let last = f.return_nil();
    let bitcode = llvm::module(&module("magic", vec![f.finish(last)]), None);
    assert!(bitcode.starts_with(b"BC\xC0\xDE"));
    assert!(llvm::entry(&"magic.main".into(), &[]).starts_with(b"BC\xC0\xDE"));
}

#[test]
#[should_panic(expected = "can only refer to constants of its own module")]
fn external_constant_ref_in_constant_is_rejected() {
    let mut m = module("bad", vec![]);
    m.constants.push(constant(
        "bad.x",
        ConstantValue::ConstantRef("other.y".into()),
    ));
    let _ = llvm::module(&m, None);
}

// --- Runtime -------------------------------------------------------------

#[test]
fn runtime_compiles_without_warnings() {
    let Some(clang) = clang() else { return };
    let dir = TestDir::new("runtime-warnings");
    let _ = dir.write("gleam_rt.h", runtime::GLEAM_RT_H);
    let c = dir.write("gleam_rt.c", runtime::GLEAM_RT_C);
    let ffi = dir.write("ffi.c", FFI_C);
    let stress = dir.write("runtime_stress.c", RUNTIME_STRESS_C);
    // The runtime also has a mode allocating every object with malloc.
    for (source, define) in [
        (&c, None),
        (&c, Some("-DGLEAM_RT_SYSTEM_MALLOC")),
        (&ffi, None),
        (&stress, None),
    ] {
        let output = command_output(
            Command::new(&clang)
                .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-pedantic", "-c"])
                .args(define)
                .arg("-I")
                .arg(dir.path(""))
                .arg(source)
                .arg("-o")
                .arg(dir.path("out.o")),
        );
        assert!(
            output.status.success(),
            "{} {define:?} has warnings:\n{}",
            source.display(),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

/// `runtime_stress.c` exercises the allocator with objects of every kind
/// and size, checking that live objects never change and nothing leaks, and
/// copies them between heaps, with
/// the runtime's own allocator and with malloc (which also checks the size
/// each object's header implies), and with weak hashes (dict collision
/// nodes). To run it under AddressSanitizer, see its header comment.
#[test]
fn runtime_allocator_stress() {
    let Some(clang) = clang() else { return };
    let dir = TestDir::new("runtime-stress");
    let _ = dir.write("gleam_rt.h", runtime::GLEAM_RT_H);
    // The stress test includes it.
    let _ = dir.write("gleam_rt.c", runtime::GLEAM_RT_C);
    let stress = dir.write("runtime_stress.c", RUNTIME_STRESS_C);
    for defines in [
        &[][..],
        &["-DGLEAM_RT_SYSTEM_MALLOC"],
        &["-DGLEAM_RT_WEAK_HASH=0x3FF"],
    ] {
        let exe = dir.path("stress");
        let output = command_output(
            Command::new(&clang)
                .args(["-O2", "-w"])
                .args(defines)
                .arg("-I")
                .arg(dir.path(""))
                .arg(&stress)
                .arg("-lm")
                .arg("-pthread")
                .arg("-o")
                .arg(&exe),
        );
        assert!(
            output.status.success(),
            "clang {defines:?} failed:\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let output = command_output(
            Command::new(&exe)
                .arg("20000")
                .env("GLEAM_RT_CHECK_LEAKS", "1"),
        );
        assert!(
            output.status.success() && output.stdout == b"ok\n",
            "stress test {defines:?} failed ({}):\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

// --- Programs ------------------------------------------------------------

#[test]
fn int_arithmetic_and_control_flow() {
    let mut f = F::new("arith.main");
    let a = f.int(7);
    let b = f.int(-2);
    for op in [
        PrimOp::IntAdd,
        PrimOp::IntSub,
        PrimOp::IntMul,
        PrimOp::IntDiv,
        PrimOp::IntRem,
    ] {
        f.print_prim_int(op, &[a, b]);
    }
    let minus_seven = f.int(-7);
    let two = f.int(2);
    let zero = f.int(0);
    f.print_prim_int(PrimOp::IntDiv, &[minus_seven, two]);
    f.print_prim_int(PrimOp::IntRem, &[minus_seven, two]);
    f.print_prim_int(PrimOp::IntDiv, &[a, zero]);
    f.print_prim_int(PrimOp::IntRem, &[a, zero]);
    f.print_prim_int(PrimOp::IntNegate, &[a]);
    let max = f.int(MAX_INT);
    let min = f.int(MIN_INT);
    let one = f.int(1);
    let minus_one = f.int(-1);
    f.print_int(max);
    f.print_int(min);
    let below_max = f.prim(I, PrimOp::IntSub, &[max, one]);
    f.print_prim_int(PrimOp::IntAdd, &[below_max, one]);
    f.print_prim_int(PrimOp::IntMul, &[min, one]);
    f.print_prim_int(PrimOp::IntDiv, &[min, one]);
    f.print_prim_int(PrimOp::IntRem, &[min, minus_one]);
    f.print_prim_bool(PrimOp::IntLt, &[a, b]);
    f.print_prim_bool(PrimOp::IntLtEq, &[a, a]);
    f.print_prim_bool(PrimOp::IntGt, &[a, b]);
    f.print_prim_bool(PrimOp::IntGtEq, &[b, a]);
    f.print_prim_bool(PrimOp::EqImmediate, &[a, a]);
    f.print_prim_bool(PrimOp::EqImmediate, &[a, b]);
    let true_ = f.prim(I, PrimOp::IntLt, &[b, a]);
    f.print_prim_bool(PrimOp::BoolNot, &[true_]);
    let less = f.prim(I, PrimOp::IntLt, &[a, b]);

    // join j0(r1) { print r1; join j1(r2) { print r2; return Nil } in
    //   switch int b { -2 -> jump j1(-200), _ -> jump j1(0) } }
    // in if less { jump j0(1) } else { switch int a { 1 -> .., 7 -> .., _ -> .. } }
    let r1 = f.var(I);
    f.begin();
    f.print_int(r1);
    let r2 = f.var(I);
    f.begin();
    f.print_int(r2);
    let j1_body = f.return_nil();
    let j1_body = f.end(j1_body);
    let mut cases = Vec::new();
    for (key, value) in [(-2, -200), (5, 500)] {
        f.begin();
        let v = f.int(value);
        cases.push((key, f.end(jump(1, &[v]))));
    }
    f.begin();
    let v = f.int(0);
    let default = f.end(jump(1, &[v]));
    let j0_body = f.end(Stmt::Join {
        id: JoinId(1),
        params: vec![r2],
        body: Box::new(j1_body),
        rest: Box::new(Stmt::Switch {
            value: b,
            on: SwitchOn::Int,
            cases,
            default: Box::new(default),
        }),
    });
    f.begin();
    let v = f.int(1);
    let then = f.end(jump(0, &[v]));
    let mut cases = Vec::new();
    for (key, value) in [(1, 100), (7, 700)] {
        f.begin();
        let v = f.int(value);
        cases.push((key, f.end(jump(0, &[v]))));
    }
    f.begin();
    let v = f.int(0);
    let default = f.end(jump(0, &[v]));
    let main = f.finish(Stmt::Join {
        id: JoinId(0),
        params: vec![r1],
        body: Box::new(j0_body),
        rest: Box::new(Stmt::If {
            condition: less,
            then: Box::new(then),
            otherwise: Box::new(Stmt::Switch {
                value: a,
                on: SwitchOn::Int,
                cases,
                default: Box::new(default),
            }),
        }),
    });

    check(
        "arith",
        &[module("arith", vec![main])],
        "5\n9\n-14\n-3\n1\n-3\n-1\n0\n0\n-7\n\
         4611686018427387903\n-4611686018427387904\n4611686018427387903\n\
         -4611686018427387904\n-4611686018427387904\n0\n\
         False\nTrue\nTrue\nFalse\nTrue\nFalse\nFalse\n\
         700\n-200\n",
    );
}

/// A program whose `main` computes `op(a, b)` and prints it.
fn int_op_program(name: &str, op: PrimOp, a: i64, b: i64) -> Module {
    let mut f = F::new(&format!("{name}.main")).line(42);
    let a = f.int(a);
    let b = f.int(b);
    let args: &[Var] = if op.arity() == 1 { &[a] } else { &[a, b] };
    f.print_prim_int(op, args);
    let last = f.return_nil();
    module(name, vec![f.finish(last)])
}

#[test]
fn int_overflow_promotes_to_bigints() {
    for (name, op, a, b, expected) in [
        (
            "promote_add",
            PrimOp::IntAdd,
            MAX_INT,
            1,
            "4611686018427387904",
        ),
        (
            "promote_sub",
            PrimOp::IntSub,
            MIN_INT,
            1,
            "-4611686018427387905",
        ),
        (
            "promote_mul",
            PrimOp::IntMul,
            1 << 61,
            2,
            "4611686018427387904",
        ),
        (
            "promote_mul_big",
            PrimOp::IntMul,
            MAX_INT,
            MIN_INT,
            "-21267647932558653961849226946058125312",
        ),
        (
            "promote_negate",
            PrimOp::IntNegate,
            MIN_INT,
            0,
            "4611686018427387904",
        ),
        (
            "promote_div",
            PrimOp::IntDiv,
            MIN_INT,
            -1,
            "4611686018427387904",
        ),
    ] {
        check(
            name,
            &[int_op_program(name, op, a, b)],
            &format!("{expected}\n"),
        );
    }
}

/// `print(op(a, b))` for every operation on `Int` literals (fixnums or
/// `BIGINT`s), the results checked against `num-bigint`.
#[test]
fn bigint_operations() {
    use crate::native::interp::int_op;
    use num_bigint::BigInt;
    let values: Vec<BigInt> = [
        "0",
        "1",
        "-1",
        "7",
        "-7",
        "4611686018427387903",
        "-4611686018427387904",
        "4611686018427387904",
        "-4611686018427387905",
        "9223372036854775807",
        "-9223372036854775808",
        "18446744073709551615",
        "18446744073709551616",
        "-18446744073709551616",
        "340282366920938463463374607431768211455",
        "-340282366920938463463374607431768211457",
        "1606938044258990275541962092341162602522202993782792835301376",
        "-6277101735386680763835789423207666416102355444464034512895",
        // Pairs whose division takes the rare "add back" step of Knuth's
        // algorithm D.
        "1067993517960455041197510853084776057298213710310633044592113332749887437377491829316507242856448",
        "6277101735386680763835789423207666416093132072427179737089",
        "12554203470773361527331296479494394368722889537422591262721",
        "6277101735386680763665648239747197184370668140748150407166",
        "115792089237316195426709535876381248235187879377323625410023026067738690846718",
        "3138550867693340382088035895064302439792088397984756137983",
    ]
    .iter()
    .map(|text| text.parse().expect("an Int"))
    .collect();
    let mut f = F::new("bigint_ops.main");
    let mut expected = String::new();
    let vars: Vec<Var> = values
        .iter()
        .map(|value| match crate::native::nir::fixnum_value(value) {
            Some(n) => f.int(n),
            None => f.let_(A, Expr::BigInt(value.clone())),
        })
        .collect();
    let ops = [
        PrimOp::IntAdd,
        PrimOp::IntSub,
        PrimOp::IntMul,
        PrimOp::IntDiv,
        PrimOp::IntRem,
    ];
    let comparisons = [
        (PrimOp::IntLt, "<"),
        (PrimOp::IntLtEq, "<="),
        (PrimOp::IntGt, ">"),
        (PrimOp::IntGtEq, ">="),
        (PrimOp::IntEq, "=="),
    ];
    for (a, x) in vars.iter().zip(&values) {
        f.print_prim_int(PrimOp::IntNegate, &[*a]);
        expected.push_str(&format!(
            "{}\n",
            int_op(PrimOp::IntNegate, x.clone(), x.clone())
        ));
        for (b, y) in vars.iter().zip(&values) {
            for op in ops {
                f.print_prim_int(op, &[*a, *b]);
                expected.push_str(&format!("{}\n", int_op(op, x.clone(), y.clone())));
            }
            for (op, symbol) in comparisons {
                f.print_prim_bool(op, &[*a, *b]);
                let result = match symbol {
                    "<" => x < y,
                    "<=" => x <= y,
                    ">" => x > y,
                    ">=" => x >= y,
                    _ => x == y,
                };
                expected.push_str(if result { "True\n" } else { "False\n" });
            }
        }
    }
    let last = f.return_nil();
    check(
        "bigint_ops",
        &[module("bigint_ops", vec![f.finish(last)])],
        &expected,
    );
}

/// Big `Int` constants are static objects, equal to computed ones.
#[test]
fn bigint_constants_and_equality() {
    let big: num_bigint::BigInt = "-36893488147419103232".parse().expect("an Int");
    let mut lib = module("bigint_consts", vec![]);
    lib.constants = vec![
        constant("bigint_consts.big", ConstantValue::BigInt(big.clone())),
        constant(
            "bigint_consts.pair",
            ConstantValue::Object {
                tag: 0,
                fields: vec![ConstantValue::BigInt(big.clone()), ConstantValue::Int(1)],
                raw: 0,
            },
        ),
    ];
    let mut f = F::new("bigint_consts.main");
    let constant_big = f.let_(A, Expr::Constant("bigint_consts.big".into()));
    f.print_int(constant_big);
    // -2^65 computed: (-2^62) * 8
    let min = f.int(MIN_INT);
    let eight = f.int(8);
    let computed = f.prim(A, PrimOp::IntMul, &[min, eight]);
    f.print_prim_bool(PrimOp::IntEq, &[constant_big, computed]);
    f.print_prim_bool(PrimOp::Eq, &[constant_big, computed]);
    let one = f.int(1);
    f.dup(computed);
    let pair = f.construct(B, 0, &[computed, one]);
    let constant_pair = f.let_(B, Expr::Constant("bigint_consts.pair".into()));
    f.print_prim_bool(PrimOp::Eq, &[pair, constant_pair]);
    let literal = f.let_(A, Expr::BigInt(big + 1));
    f.print_prim_bool(PrimOp::IntEq, &[literal, computed]);
    f.print_prim_bool(PrimOp::IntLt, &[computed, literal]);
    f.drop(pair);
    f.drop(computed);
    let last = f.return_nil();
    lib.functions.push(f.finish(last));
    check(
        "bigint_consts",
        &[lib],
        "-36893488147419103232\nTrue\nTrue\nTrue\nFalse\nTrue\n",
    );
}

/// The `gleam_rt.h` helpers for Ints, from C (`test_int_helpers` in
/// `llvm_ffi.c` prints its checks).
#[test]
fn int_ffi_helpers() {
    let mut f = F::new("int_ffi.main");
    let big = f.let_(
        A,
        Expr::BigInt("-123456789012345678901234567890".parse().expect("an Int")),
    );
    let result = f.external(A, "test_int_helpers", &[big]);
    f.print_int(result);
    f.drop(result);
    let last = f.return_nil();
    check(
        "int_ffi",
        &[module("int_ffi", vec![f.finish(last)])],
        "9223372036854775807 fits 1\n\
         -9223372036854775808 fits 1\n\
         4611686018427387903 fixnum 1\n\
         4611686018427387904 fixnum 0\n\
         -123456789012345678901234567890 fits 0 low 4362896299872285998\n\
         from_string 1 1 1\n\
         -123456789012345678901234567889\n",
    );
}

#[test]
fn floats() {
    let mut f = F::new("floats.main");
    let x = f.unboxed_float(1.5);
    let y = f.unboxed_float(0.25);
    let zero = f.unboxed_float(0.0);
    let ops = [
        (PrimOp::FloatAdd, x, y),
        (PrimOp::FloatSub, x, y),
        (PrimOp::FloatMul, x, y),
        (PrimOp::FloatDiv, x, y),
        (PrimOp::FloatDiv, x, zero),
        (PrimOp::FloatNegate, x, x),
    ];
    for (op, a, b) in ops {
        let args: &[Var] = if op.arity() == 1 { &[a] } else { &[a, b] };
        let result = f.prim(Repr::Float, op, args);
        f.print_float(result);
    }
    // A float computed from a computed float.
    let sum = f.prim(Repr::Float, PrimOp::FloatAdd, &[x, x]);
    let product = f.prim(Repr::Float, PrimOp::FloatMul, &[sum, sum]);
    f.print_float(product);
    for op in [
        PrimOp::FloatLt,
        PrimOp::FloatLtEq,
        PrimOp::FloatGt,
        PrimOp::FloatGtEq,
        PrimOp::EqFloat,
    ] {
        f.print_prim_bool(op, &[x, y]);
    }
    let same = f.unboxed_float(9.0);
    f.print_prim_bool(PrimOp::EqFloat, &[product, same]);
    f.print_prim_bool(PrimOp::FloatLtEq, &[product, same]);
    let from_c = f.external(B, "test_float_from_c", &[]);
    f.print_float(from_c);
    // Unboxing reads the double; boxing allocates.
    let unboxed = f.prim(Repr::Float, PrimOp::FloatUnbox, &[from_c]);
    f.drop(from_c);
    let doubled = f.prim(Repr::Float, PrimOp::FloatAdd, &[unboxed, unboxed]);
    f.print_float(doubled);
    // A static literal is not counted: dropping it does nothing.
    let literal = f.float(2.5);
    f.drop(literal);
    let last = f.return_nil();
    check(
        "floats",
        &[module("floats", vec![f.finish(last)])],
        "1.75\n1.25\n0.375\n6\n0\n-1.5\n9\n\
         False\nFalse\nTrue\nTrue\nFalse\nTrue\nTrue\n0.5\n1\n",
    );
}

#[test]
fn strings() {
    let mut f = F::new("strings.main");
    let a = f.string("hello, ");
    let b = f.string("world");
    let c = f.prim(B, PrimOp::StringConcat, &[a, b]);
    f.print_string(c);
    let d = f.string("hello, world");
    f.print_prim_bool(PrimOp::EqString, &[c, d]);
    f.print_prim_bool(PrimOp::Eq, &[c, d]);
    f.print_prim_bool(PrimOp::EqString, &[a, b]);
    // The same literal twice is one static object.
    let a2 = f.string("hello, ");
    f.print_prim_bool(PrimOp::EqImmediate, &[a, a2]);
    let from_c = f.external(B, "test_string_from_c", &[]);
    let g = f.prim(B, PrimOp::StringConcat, &[c, from_c]);
    f.print_string(g);
    let empty = f.string("");
    let h = f.prim(B, PrimOp::StringConcat, &[empty, empty]);
    f.print_prim_bool(PrimOp::EqString, &[h, empty]);
    f.print_prim_bool(PrimOp::EqString, &[h, a]);
    let unicode = f.string("héllo 🌟 \"quoted\"\n\\");
    f.print_string(unicode);
    for var in [a, b, c, d, a2, from_c, g, empty, h, unicode] {
        f.drop(var);
    }
    let last = f.return_nil();
    check(
        "strings",
        &[module("strings", vec![f.finish(last)])],
        "hello, world\nTrue\nTrue\nFalse\nTrue\nhello, worldfrom C\nTrue\nFalse\n\
         héllo 🌟 \"quoted\"\n\\\n",
    );
}

/// `describe(shape)`: a custom type with constructors `Circle(Float)` (0),
/// `Square(Int)` (1) and `Empty` (2), so its values are `Any`.
fn describe() -> Function {
    let mut f = F::new("data.describe").private();
    let shape = f.param(A);
    // Circle: print the radius, return 1.
    f.begin();
    let radius = f.field(B, shape, 0, 1);
    f.print_float(radius);
    f.drop(shape);
    let one = f.int(1);
    let circle = f.end(Stmt::Return(one));
    // Square: return the side.
    f.begin();
    let side = f.field(I, shape, 0, 1);
    f.drop(shape);
    let square = f.end(Stmt::Return(side));
    // Empty
    f.begin();
    f.drop(shape);
    let three = f.int(3);
    let empty = f.end(Stmt::Return(three));
    f.begin();
    let default = f.end(Stmt::Panic {
        kind: PanicKind::Panic,
        message: None,
        function: "describe".into(),
        line: 1,
    });
    f.finish(Stmt::Switch {
        value: shape,
        on: SwitchOn::Tag,
        cases: vec![(0, circle), (1, square), (2, empty)],
        default: Box::new(default),
    })
}

/// `color_code(color)`: `Red` (0), `Green` (1), `Blue` (2), `Immediate`.
fn color_code() -> Function {
    let mut f = F::new("data.color_code").private();
    let color = f.param(I);
    let cases = (0..3)
        .map(|tag| {
            f.begin();
            let code = f.int(10 + tag);
            (tag, f.end(Stmt::Return(code)))
        })
        .collect();
    f.begin();
    let code = f.int(-1);
    let default = f.end(Stmt::Return(code));
    f.finish(Stmt::Switch {
        value: color,
        on: SwitchOn::Tag,
        cases,
        default: Box::new(default),
    })
}

/// `size(x)`: `Pair(Int, Int)` (0) or `Triple(Int, Int, Int)` (1), `Boxed`;
/// returns the last field.
fn last_field() -> Function {
    let mut f = F::new("data.last_field").private();
    let x = f.param(B);
    f.begin();
    let second = f.field(I, x, 1, 2);
    f.drop(x);
    let pair = f.end(Stmt::Return(second));
    f.begin();
    let third = f.field(I, x, 2, 3);
    f.drop(x);
    let triple = f.end(Stmt::Return(third));
    f.begin();
    f.drop(x);
    let zero = f.int(0);
    let default = f.end(Stmt::Return(zero));
    f.finish(Stmt::Switch {
        value: x,
        on: SwitchOn::Tag,
        cases: vec![(0, pair), (1, triple)],
        default: Box::new(default),
    })
}

/// Builds `[#(1, "a" <> suffix, 1.5), #(2, "b" <> suffix, 2.5)]`.
fn build_list(f: &mut F, suffix: &str) -> Var {
    let nil = f.nil();
    let mut list = nil;
    for (n, text, x) in [(2, "b", 2.5), (1, "a", 1.5)] {
        let n = f.int(n);
        let text = f.string(text);
        let suffix = f.string(suffix);
        let s = f.prim(B, PrimOp::StringConcat, &[text, suffix]);
        f.drop(text);
        f.drop(suffix);
        let x = f.float(x);
        let tuple = f.construct(B, 0, &[n, s, x]);
        list = f.construct(A, 1, &[tuple, list]);
    }
    list
}

#[test]
fn custom_types_and_equality() {
    let mut f = F::new("data.main");
    // Switch on Any.
    let radius = f.float(2.5);
    let circle = f.construct(A, 0, &[radius]);
    let r = f.call(I, "data.describe", &[circle]);
    f.print_int(r);
    let nine = f.int(9);
    let square = f.construct(A, 1, &[nine]);
    let r = f.call(I, "data.describe", &[square]);
    f.print_int(r);
    let empty = f.let_(A, Expr::Nullary { tag: 2 });
    let r = f.call(I, "data.describe", &[empty]);
    f.print_int(r);
    // Switch on Immediate.
    let green = f.let_(I, Expr::Nullary { tag: 1 });
    let r = f.call(I, "data.color_code", &[green]);
    f.print_int(r);
    // Switch on Boxed.
    let (one, two, three) = (f.int(1), f.int(2), f.int(3));
    let triple = f.construct(B, 1, &[one, two, three]);
    let r = f.call(I, "data.last_field", &[triple]);
    f.print_int(r);
    let pair = f.construct(B, 0, &[one, two]);
    let r = f.call(I, "data.last_field", &[pair]);
    f.print_int(r);

    // Structural equality of nested values built separately.
    let list1 = build_list(&mut f, "!");
    let list2 = build_list(&mut f, "!");
    let list3 = build_list(&mut f, "?");
    f.print_prim_bool(PrimOp::Eq, &[list1, list2]);
    f.print_prim_bool(PrimOp::Eq, &[list1, list3]);
    let nil = f.nil();
    f.print_prim_bool(PrimOp::Eq, &[list1, nil]);
    f.print_prim_bool(PrimOp::Eq, &[nil, nil]);
    // Floats compare exactly, like Erlang's `=:=`: 0.0 != -0.0.
    let zero = f.float(0.0);
    let unboxed_zero = f.unboxed_float(0.0);
    let negated = f.prim(Repr::Float, PrimOp::FloatNegate, &[unboxed_zero]);
    let minus_zero = f.prim(B, PrimOp::FloatBox, &[negated]);
    f.print_prim_bool(PrimOp::Eq, &[zero, minus_zero]);
    f.drop(minus_zero);

    // Sharing: take the head of list1 (borrowed, so dup it), drop the list,
    // and the head stays alive.
    let head = f.field(B, list1, 0, 2);
    f.dup(head);
    f.dup(list2);
    f.drop(list2);
    f.drop(list2);
    f.drop(list1);
    let text = f.field(B, head, 1, 3);
    f.print_string(text);
    let tag = f.external(I, "test_tag", &[list3]);
    f.print_int(tag);
    let tail = f.field(A, list3, 1, 2);
    f.dup(tail);
    f.drop(list3);
    let tail_tail = f.field(A, tail, 1, 2);
    let tag = f.external(I, "test_tag", &[tail_tail]);
    f.print_int(tag);
    f.drop(tail);
    f.drop(head);

    // Externals building values with the C helpers.
    let s = f.string("x");
    let pair = f.external(B, "test_make_pair", &[s, nine]);
    let first = f.field(B, pair, 0, 2);
    f.print_string(first);
    f.drop(pair);
    let ok = f.external(B, "test_ok", &[s]);
    let error = f.external(B, "test_error_times_ten", &[nine]);
    let ok_tag = f.external(I, "test_tag", &[ok]);
    f.print_int(ok_tag);
    let error_tag = f.external(I, "test_tag", &[error]);
    f.print_int(error_tag);
    let error_value = f.field(I, error, 0, 1);
    f.print_int(error_value);
    f.drop(ok);
    f.drop(error);
    let hundred = f.int(100);
    let numbers = f.external(A, "test_make_list", &[hundred]);
    let sum = f.external(I, "test_list_sum", &[numbers]);
    f.print_int(sum);
    f.drop(numbers);
    let last = f.return_nil();

    check(
        "data",
        &[module(
            "data",
            vec![f.finish(last), describe(), color_code(), last_field()],
        )],
        "2.5\n1\n9\n3\n11\n3\n2\nTrue\nFalse\nFalse\nTrue\nFalse\n\
         a!\n1\n0\nx\n0\n1\n90\n5050\n",
    );
}

#[test]
fn closures() {
    // fn add$1(closure, x) { x + closure.0 }
    let mut add = F::new("closures.add$1").private();
    let closure = add.param(B);
    let x = add.param(I);
    let n = add.let_(
        I,
        Expr::Field {
            object: closure,
            index: 0,
            layout: ObjectLayout::Closure(1),
        },
    );
    add.drop(closure);
    let sum = add.prim(I, PrimOp::IntAdd, &[x, n]);
    let add = add.finish(Stmt::Return(sum));

    // fn wrap$1(closure, s) { closure.0 <> s <> closure.1 }
    let mut wrap = F::new("closures.wrap$1").private();
    let closure = wrap.param(B);
    let s = wrap.param(B);
    let layout = ObjectLayout::Closure(2);
    let before = wrap.let_(
        B,
        Expr::Field {
            object: closure,
            index: 0,
            layout,
        },
    );
    let after = wrap.let_(
        B,
        Expr::Field {
            object: closure,
            index: 1,
            layout,
        },
    );
    let left = wrap.prim(B, PrimOp::StringConcat, &[before, s]);
    wrap.drop(s);
    let result = wrap.prim(B, PrimOp::StringConcat, &[left, after]);
    wrap.drop(left);
    wrap.drop(closure);
    let wrap = wrap.finish(Stmt::Return(result));

    // fn apply(f, x) { f(x) }, a tail call of a closure.
    let mut apply = F::new("closures.apply");
    let function = apply.param(B);
    let x = apply.param(A);
    let result = apply.let_(
        A,
        Expr::CallClosure {
            closure: function,
            args: vec![x],
        },
    );
    let apply = apply.finish(Stmt::Return(result));

    // fn inc(x) { x + 1 }
    let mut inc = F::new("closures.inc").private();
    let x = inc.param(I);
    let one = inc.int(1);
    let result = inc.prim(I, PrimOp::IntAdd, &[x, one]);
    let inc = inc.finish(Stmt::Return(result));

    let mut f = F::new("closures.main");
    let ten = f.int(10);
    let adder = f.let_(
        B,
        Expr::MakeClosure {
            code: "closures.add$1".into(),
            captures: vec![ten],
        },
    );
    let five = f.int(5);
    let r = f.call(I, "closures.apply", &[adder, five]);
    f.print_int(r);
    let inc_ref = f.let_(
        B,
        Expr::FunctionRef {
            symbol: "closures.inc".into(),
            arity: 1,
        },
    );
    let forty_one = f.int(41);
    let r = f.call(I, "closures.apply", &[inc_ref, forty_one]);
    f.print_int(r);
    // Static closures are shared.
    let ref1 = f.let_(
        B,
        Expr::FunctionRef {
            symbol: "closures.inc".into(),
            arity: 1,
        },
    );
    let ref2 = f.let_(
        B,
        Expr::FunctionRef {
            symbol: "closures.inc".into(),
            arity: 1,
        },
    );
    f.print_prim_bool(PrimOp::EqImmediate, &[ref1, ref2]);
    f.print_prim_bool(PrimOp::Eq, &[ref1, ref2]);
    f.drop(ref2);
    // A closure called directly, not in tail position.
    let r = f.let_(
        I,
        Expr::CallClosure {
            closure: ref1,
            args: vec![five],
        },
    );
    f.print_int(r);
    // Heap captures, a closure called twice.
    let open = f.string("<");
    let close_left = f.string("/");
    let close_right = f.string(">");
    let close = f.prim(B, PrimOp::StringConcat, &[close_left, close_right]);
    let wrapper = f.let_(
        B,
        Expr::MakeClosure {
            code: "closures.wrap$1".into(),
            captures: vec![open, close],
        },
    );
    f.dup(wrapper);
    let text = f.string("a");
    let r = f.let_(
        B,
        Expr::CallClosure {
            closure: wrapper,
            args: vec![text],
        },
    );
    f.print_string(r);
    f.drop(r);
    let text = f.string("b");
    let r = f.call(B, "closures.apply", &[wrapper, text]);
    f.print_string(r);
    f.drop(r);
    let last = f.return_nil();

    check(
        "closures",
        &[module(
            "closures",
            vec![f.finish(last), add, wrap, apply, inc],
        )],
        "15\n42\nTrue\nTrue\n6\n<a/>\n<b/>\n",
    );
}

#[test]
fn c_calls_closures_and_runs_tests() {
    // fn add(a, b) { a + b }
    let mut add = F::new("from_c.add");
    let a = add.param(A);
    let b = add.param(A);
    let sum = add.prim(A, PrimOp::IntAdd, &[a, b]);
    add.drop(a);
    add.drop(b);
    let add = add.finish(Stmt::Return(sum));

    // fn passes() { print("passes") }, fn fails() { panic as "boom" }
    let mut passes = F::new("from_c.passes");
    let text = passes.string("passes");
    passes.print_string(text);
    let passes = passes.finish(Stmt::Return(text));
    let mut fails = F::new("from_c.fails");
    let message = fails.string("boom");
    let fails = fails.finish(Stmt::Panic {
        kind: PanicKind::Panic,
        message: Some(message),
        function: "fails".into(),
        line: 3,
    });

    // fn main() { test_call2(add, 20, 22) test_run_tests() }
    let mut main = F::new("from_c.main");
    let function = main.let_(
        B,
        Expr::FunctionRef {
            symbol: "from_c.add".into(),
            arity: 2,
        },
    );
    let x = main.int(20);
    let y = main.int(22);
    let _ = main.external(I, "test_call2", &[function, x, y]);
    main.drop(function);
    let _ = main.external(I, "test_run_tests", &[]);
    let last = main.return_nil();
    let main = main.finish(last);

    let tests = [
        ("from_c".into(), "fails".into(), "from_c.fails".into()),
        ("from_c".into(), "passes".into(), "from_c.passes".into()),
    ];
    let Some(runs) = run_with_tests(
        "c_calls_closures",
        &[module("from_c", vec![main, add, passes, fails])],
        &tests,
    ) else {
        return;
    };
    for run in runs {
        assert_eq!(
            (run.status, run.stdout.as_str()),
            (
                0,
                "42\n42\nfrom_c.fails panicked\npasses\nfrom_c.passes returned \"passes\"\n"
            ),
            "stderr:\n{}",
            run.stderr
        );
        assert!(run.stderr.contains("message: boom\n"), "{}", run.stderr);
    }
}

#[test]
fn deep_recursion_and_long_lists() {
    // fn count(n, acc) { if n <= 0 { acc } else { count(n - 1, acc + 1) } }
    let mut count = F::new("loops.count");
    let n = count.param(I);
    let acc = count.param(I);
    let zero = count.int(0);
    let done = count.prim(I, PrimOp::IntLtEq, &[n, zero]);
    count.begin();
    let then = count.end(Stmt::Return(acc));
    count.begin();
    let one = count.int(1);
    let n1 = count.prim(I, PrimOp::IntSub, &[n, one]);
    let acc1 = count.prim(I, PrimOp::IntAdd, &[acc, one]);
    let result = count.call(I, "loops.count", &[n1, acc1]);
    let otherwise = count.end(Stmt::Return(result));
    let count = count.finish(Stmt::If {
        condition: done,
        then: Box::new(then),
        otherwise: Box::new(otherwise),
    });

    // fn build(n) { loop j0(i = n, acc = []) { if i <= 0 { acc } else {
    //   j0(i - 1, [i, ..acc]) } } }
    let mut build = F::new("loops.build");
    let n = build.param(I);
    let i = build.var(I);
    let acc = build.var(A);
    build.begin();
    let zero = build.int(0);
    let done = build.prim(I, PrimOp::IntLtEq, &[i, zero]);
    build.begin();
    let then = build.end(Stmt::Return(acc));
    build.begin();
    let cell = build.construct(A, 1, &[i, acc]);
    let one = build.int(1);
    let i1 = build.prim(I, PrimOp::IntSub, &[i, one]);
    let otherwise = build.end(jump(0, &[i1, cell]));
    let body = build.end(Stmt::If {
        condition: done,
        then: Box::new(then),
        otherwise: Box::new(otherwise),
    });
    build.begin();
    let nil = build.nil();
    let rest = build.end(jump(0, &[n, nil]));
    let build = build.finish(Stmt::Join {
        id: JoinId(0),
        params: vec![i, acc],
        body: Box::new(body),
        rest: Box::new(rest),
    });

    // fn length(list, acc) { case list { [] -> acc, [_, ..tail] ->
    //   length(tail, acc + 1) } }, consuming the list as it goes.
    let mut length = F::new("loops.length");
    let list = length.param(A);
    let acc = length.param(I);
    length.begin();
    length.drop(list);
    let empty = length.end(Stmt::Return(acc));
    length.begin();
    let tail = length.field(A, list, 1, 2);
    length.dup(tail);
    length.drop(list);
    let one = length.int(1);
    let acc1 = length.prim(I, PrimOp::IntAdd, &[acc, one]);
    let result = length.call(I, "loops.length", &[tail, acc1]);
    let cons = length.end(Stmt::Return(result));
    length.begin();
    let default = length.end(Stmt::Panic {
        kind: PanicKind::Panic,
        message: None,
        function: "length".into(),
        line: 1,
    });
    let length = length.finish(Stmt::Switch {
        value: list,
        on: SwitchOn::Tag,
        cases: vec![(0, empty), (1, cons)],
        default: Box::new(default),
    });

    let mut f = F::new("loops.main");
    let ten_million = f.int(10_000_000);
    let zero = f.int(0);
    let r = f.call(I, "loops.count", &[ten_million, zero]);
    f.print_int(r);
    let list = f.call(A, "loops.build", &[ten_million]);
    let len = f.external(I, "test_list_length", &[list]);
    f.print_int(len);
    let sum = f.external(I, "test_list_sum", &[list]);
    f.print_int(sum);
    // Freeing 10 million cells must not overflow the C stack.
    f.drop(list);
    let thousand = f.int(1000);
    let list = f.call(A, "loops.build", &[thousand]);
    f.dup(list);
    let r = f.call(I, "loops.length", &[list, zero]);
    f.print_int(r);
    let r = f.call(I, "loops.length", &[list, zero]);
    f.print_int(r);
    let last = f.return_nil();

    check(
        "loops",
        &[module("loops", vec![f.finish(last), count, build, length])],
        "10000000\n10000000\n50000005000000\n1000\n1000\n",
    );
}

#[test]
fn constants_across_modules() {
    let mut lib = module("consts_lib", vec![]);
    lib.constants = vec![
        constant("consts_lib.answer", ConstantValue::Int(42)),
        constant("consts_lib.greeting", ConstantValue::String("hi".into())),
        constant(
            "consts_lib.point",
            ConstantValue::Object {
                tag: 0,
                fields: vec![
                    ConstantValue::Int(1),
                    ConstantValue::Float(2.5),
                    ConstantValue::String("p".into()),
                    ConstantValue::Nullary { tag: 1 },
                    // [3]
                    ConstantValue::Object {
                        tag: 1,
                        fields: vec![ConstantValue::Int(3), ConstantValue::Nullary { tag: 0 }],
                        raw: 0,
                    },
                    ConstantValue::ConstantRef("consts_lib.greeting".into()),
                ],
                raw: 0,
            },
        ),
        Constant {
            linkage: Linkage::Private,
            ..constant("consts_lib.secret", ConstantValue::Int(7))
        },
        constant(
            "consts_lib.alias",
            ConstantValue::ConstantRef("consts_lib.point".into()),
        ),
        constant(
            "consts_lib.double_ref",
            ConstantValue::FunctionRef {
                symbol: "consts_lib.double".into(),
                arity: 1,
            },
        ),
    ];
    let mut double = F::new("consts_lib.double");
    let x = double.param(I);
    let two = double.int(2);
    let result = double.prim(I, PrimOp::IntMul, &[x, two]);
    let double = double.finish(Stmt::Return(result));
    let mut secret = F::new("consts_lib.get_secret");
    let value = secret.let_(I, Expr::Constant("consts_lib.secret".into()));
    let secret = secret.finish(Stmt::Return(value));
    lib.functions = vec![double, secret];

    let mut main = module("consts", vec![]);
    // Defined after the constant that refers to it.
    main.constants = vec![
        Constant {
            linkage: Linkage::Private,
            ..constant(
                "consts.twice",
                ConstantValue::Object {
                    tag: 0,
                    fields: vec![
                        ConstantValue::ConstantRef("consts.base".into()),
                        ConstantValue::ConstantRef("consts.base".into()),
                    ],
                    raw: 0,
                },
            )
        },
        constant("consts.base", ConstantValue::String("base".into())),
    ];
    let mut f = F::new("consts.main");
    let answer = f.let_(I, Expr::Constant("consts_lib.answer".into()));
    f.print_int(answer);
    let greeting = f.let_(B, Expr::Constant("consts_lib.greeting".into()));
    f.print_string(greeting);
    let point = f.let_(B, Expr::Constant("consts_lib.point".into()));
    let alias = f.let_(B, Expr::Constant("consts_lib.alias".into()));
    f.print_prim_bool(PrimOp::EqImmediate, &[point, alias]);
    let x = f.field(B, point, 1, 6);
    f.print_float(x);
    let p = f.field(B, point, 2, 6);
    f.print_string(p);
    let list = f.field(A, point, 4, 6);
    let three = f.field(I, list, 0, 2);
    f.print_int(three);
    let tag = f.external(I, "test_tag", &[list]);
    f.print_int(tag);
    let nested_greeting = f.field(B, point, 5, 6);
    f.print_prim_bool(PrimOp::EqImmediate, &[nested_greeting, greeting]);
    let double_ref = f.let_(B, Expr::Constant("consts_lib.double_ref".into()));
    let local_ref = f.let_(
        B,
        Expr::FunctionRef {
            symbol: "consts_lib.double".into(),
            arity: 1,
        },
    );
    // Both modules define the linkonce_odr closure: the linker keeps one.
    f.print_prim_bool(PrimOp::EqImmediate, &[double_ref, local_ref]);
    f.drop(local_ref);
    let twenty_one = f.int(21);
    let r = f.let_(
        I,
        Expr::CallClosure {
            closure: double_ref,
            args: vec![twenty_one],
        },
    );
    f.print_int(r);
    let r = f.call(I, "consts_lib.get_secret", &[]);
    f.print_int(r);
    let twice = f.let_(B, Expr::Constant("consts.twice".into()));
    let first = f.field(B, twice, 0, 2);
    let second = f.field(B, twice, 1, 2);
    f.print_prim_bool(PrimOp::EqImmediate, &[first, second]);
    f.print_string(first);
    for var in [greeting, point, alias, twice] {
        f.drop(var);
    }
    let last = f.return_nil();
    main.functions = vec![f.finish(last)];
    main.externals = vec![External {
        symbol: "test_print_int".into(),
        arity: 1,
        file: "./ffi.c".into(),
    }];

    check(
        "constants",
        &[main, lib],
        "42\nhi\nTrue\n2.5\np\n3\n1\nTrue\nTrue\n42\n7\nTrue\nbase\n",
    );
}

fn panic_program(name: &str, kind: PanicKind, message: Option<&str>) -> Module {
    let mut f = F::new(&format!("{name}.main"));
    let before = f.string("before");
    f.print_string(before);
    let message = message.map(|text| f.string(text));
    let main = f.finish(Stmt::Panic {
        kind,
        message,
        function: "main".into(),
        line: 12,
    });
    module(name, vec![main])
}

#[test]
fn panics() {
    for (name, kind, message, stderr) in [
        (
            "panic",
            PanicKind::Panic,
            Some("boom"),
            ["error: panic\n", "message: boom\n"],
        ),
        (
            "todo",
            PanicKind::Todo,
            None,
            [
                "error: todo\n",
                "message: `todo` expression evaluated. This code has not yet been implemented.\n",
            ],
        ),
        (
            "let_assert",
            PanicKind::LetAssert,
            None,
            [
                "error: let assert\n",
                "message: Pattern match failed, no pattern matched the value.\n",
            ],
        ),
        (
            "assert",
            PanicKind::Assert,
            Some("it is false"),
            ["error: assert\n", "message: it is false\n"],
        ),
    ] {
        let module_line = format!("module: {name}\n");
        let mut expected = vec![module_line.as_str(), "function: main\n", "line: 12\n"];
        expected.extend(stderr);
        check_failure(
            name,
            &[panic_program(name, kind, message)],
            1,
            "before\n",
            &expected,
        );
    }
}

#[test]
fn leaks_are_reported() {
    let mut f = F::new("leak.main");
    let one = f.int(1);
    let _leaked = f.construct(B, 0, &[one]);
    let last = f.return_nil();
    check_failure(
        "leak",
        &[module("leak", vec![f.finish(last)])],
        3,
        "",
        &["gleam_rt: 1 objects leaked"],
    );
}

#[test]
fn tail_calls_are_marked() {
    let Some(_) = clang() else { return };
    let Some(llvm_dis) = find_on_path("llvm-dis-22").or_else(|| find_on_path("llvm-dis")) else {
        skip("llvm-dis not found on PATH");
        return;
    };
    let mut f = F::new("tail.loop");
    let x = f.param(I);
    let result = f.call(I, "tail.loop", &[x]);
    let function = f.finish(Stmt::Return(result));
    let dir = TestDir::new("tail");
    let path = dir.write(
        "tail.bc",
        llvm::module(&module("tail", vec![function]), None),
    );
    let output = command_output(Command::new(llvm_dis).arg(&path).arg("-o").arg("-"));
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        text.contains("tail call tailcc i64 @tail.loop(i64 %0)"),
        "no tail call in:\n{text}"
    );
    assert!(text.contains("define tailcc i64 @tail.loop(i64"), "{text}");
    assert!(!text.contains("target triple"), "{text}");
}
