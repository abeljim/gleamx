//! Modules and tool helpers shared by the compile step tests.
//!
//! Tests that need an external tool call [`tool`] (or check [`skip`]
//! themselves): when the tool is missing they print `skipped: <reason>` and
//! return, unless `GLEAM_LLVM_IR_REQUIRE_TOOLS=1`, which turns the skip into a
//! failure.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;

use gleam_llvm_ir::builder::{
    AddrSpace, Builder, CallConv, FunctionAttributes, FunctionIndex, FunctionInstructionCallKind,
    Linkage, Mutability, Options, Producer, SemanticVersion, String as IrString, Target, Type,
    TypeFunctionKind, UnnamedAddr, Value, WipFunction, WipFunctionCursor, WipFunctionInitOptions,
};
use gleam_llvm_ir::compile::driver::find_on_path;

/// The text the hello program prints with `puts`.
pub const HELLO: &str = "hello from gleam-llvm-ir";
/// The hello program's exit code.
pub const HELLO_EXIT: i32 = 42;

const PRODUCER: Producer<'static> = Producer {
    name: b"gleam-llvm-ir-compile-test",
    version: SemanticVersion {
        major: 1,
        minor: 0,
        patch: 0,
    },
};

/// Whether missing tools fail the tests instead of skipping them.
pub fn tools_required() -> bool {
    std::env::var("GLEAM_LLVM_IR_REQUIRE_TOOLS").is_ok_and(|value| value == "1")
}

/// Reports a test that cannot run: prints `skipped: <reason>`, or panics when
/// `GLEAM_LLVM_IR_REQUIRE_TOOLS=1`.
pub fn skip(reason: &str) {
    if tools_required() {
        panic!("GLEAM_LLVM_IR_REQUIRE_TOOLS=1 but {reason}");
    }
    eprintln!("skipped: {reason}");
}

/// The first of `names` found on `PATH`, or `None` after [`skip`].
pub fn tool(names: &[&str]) -> Option<PathBuf> {
    let found = names.iter().find_map(|name| find_on_path(name));
    if found.is_none() {
        skip(&format!("{} not found on PATH", names.join(" / ")));
    }
    found
}

/// A builder whose module has no target triple or data layout, so every tool
/// compiles it for its own default (host) target.
pub fn host_builder(name: &str) -> Builder {
    let target = Target::x86_64_linux_gnu();
    let mut b = Builder::init(Options {
        name: name.as_bytes(),
        ..Options::new(&target)
    });
    b.target_triple = IrString::NONE;
    b.data_layout.string_repr = IrString::NONE;
    b
}

/// The bitcode of `b`.
pub fn bitcode(b: &mut Builder) -> Vec<u8> {
    gleam_llvm_ir::compile::bitcode_bytes(&b.to_bitcode(PRODUCER))
}

/// The textual IR of `b`.
pub fn text(b: &mut Builder) -> String {
    let mut text = String::new();
    b.print(&mut text).unwrap();
    text
}

pub fn function(b: &mut Builder, name: &str, ret: Type, params: &[Type]) -> FunctionIndex {
    let ty = b.fn_type(ret, params, TypeFunctionKind::Normal);
    let name = b.strtab_string(name.as_bytes());
    b.add_function(ty, name, AddrSpace::DEFAULT)
}

/// Starts the body of `f` at a fresh `entry` block.
pub fn body<'b>(b: &'b mut Builder, f: FunctionIndex) -> WipFunction<'b> {
    let mut wip = WipFunction::init(
        b,
        WipFunctionInitOptions {
            function: f,
            strip: true,
        },
    );
    let entry = wip.block(0, b"entry");
    wip.cursor = WipFunctionCursor {
        block: entry,
        instruction: 0,
    };
    wip
}

pub fn finish(mut wip: WipFunction<'_>) {
    wip.finish();
    wip.deinit();
}

pub fn call(wip: &mut WipFunction<'_>, ty: Type, callee: Value, args: &[Value]) -> Value {
    wip.call(
        FunctionInstructionCallKind::Normal,
        CallConv::DEFAULT,
        FunctionAttributes::NONE,
        ty,
        callee,
        args,
        b"",
    )
}

/// A private constant nul-terminated string.
pub fn c_string(b: &mut Builder, name: &str, text: &str) -> Value {
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    let string = b.string(&bytes);
    let init = b.string_const(string);
    let ty = init.type_of(b);
    let name = b.strtab_string(name.as_bytes());
    let v = b.add_variable(name, ty, AddrSpace::DEFAULT);
    v.set_initializer(init, b);
    v.set_mutability(Mutability::Constant, b);
    let global = v.ptr_const(b).global;
    global.set_linkage(Linkage::Private, b);
    global.set_unnamed_addr(UnnamedAddr::UnnamedAddr, b);
    v.to_value(b)
}

/// `main` prints [`HELLO`] through a declared `puts` and returns
/// [`HELLO_EXIT`].
pub fn hello(b: &mut Builder) {
    let message = c_string(b, "message", HELLO);
    let puts = function(b, "puts", Type::I32, &[Type::PTR]);
    let main = function(b, "main", Type::I32, &[]);
    let puts_ty = puts.type_of(b);
    let puts_value = puts.to_value(b);
    let mut wip = body(b, main);
    call(&mut wip, puts_ty, puts_value, &[message]);
    let exit = wip.builder.int_value(Type::I32, HELLO_EXIT as i64);
    wip.ret(exit);
    finish(wip);
}

/// The hello program as a module.
pub fn hello_module() -> Builder {
    let mut b = host_builder("hello.gleam");
    hello(&mut b);
    b
}

/// `main` returns `answer()`, which is only declared.
pub fn main_calling_answer() -> Builder {
    let mut b = host_builder("main.gleam");
    let answer = function(&mut b, "answer", Type::I32, &[]);
    let main = function(&mut b, "main", Type::I32, &[]);
    let answer_ty = answer.type_of(&b);
    let answer_value = answer.to_value(&b);
    let mut wip = body(&mut b, main);
    let result = call(&mut wip, answer_ty, answer_value, &[]);
    wip.ret(result);
    finish(wip);
    b
}

/// Defines `answer`, returning `value`.
pub fn answer_module(value: i64) -> Builder {
    let mut b = host_builder("answer.gleam");
    let answer = function(&mut b, "answer", Type::I32, &[]);
    let mut wip = body(&mut b, answer);
    let result = wip.builder.int_value(Type::I32, value);
    wip.ret(result);
    finish(wip);
    b
}

/// `main` returns `dce_used()` (7); `dce_unused_function` and
/// `dce_unused_global` are definitions nothing refers to.
pub fn dce_module() -> Builder {
    let mut b = host_builder("dce.gleam");
    let used = function(&mut b, "dce_used", Type::I32, &[]);
    let mut wip = body(&mut b, used);
    let seven = wip.builder.int_value(Type::I32, 7);
    wip.ret(seven);
    finish(wip);

    let unused = function(&mut b, "dce_unused_function", Type::I32, &[]);
    let mut wip = body(&mut b, unused);
    let eight = wip.builder.int_value(Type::I32, 8);
    wip.ret(eight);
    finish(wip);

    let name = b.strtab_string(b"dce_unused_global");
    let v = b.add_variable(name, Type::I32, AddrSpace::DEFAULT);
    let nine = b.int_const(Type::I32, 9);
    v.set_initializer(nine, &mut b);

    let main = function(&mut b, "main", Type::I32, &[]);
    let used_ty = used.type_of(&b);
    let used_value = used.to_value(&b);
    let mut wip = body(&mut b, main);
    let result = call(&mut wip, used_ty, used_value, &[]);
    wip.ret(result);
    finish(wip);
    b
}

/// Valid bitcode that LLVM's verifier rejects: a function declaration with
/// internal linkage ("Global is external, but doesn't have external or weak
/// linkage!").
pub fn invalid_module() -> Builder {
    let mut b = host_builder("invalid.gleam");
    let f = function(&mut b, "nowhere", Type::VOID, &[]);
    f.set_linkage(Linkage::Internal, &mut b);
    hello(&mut b);
    b
}

/// Runs `program`, returning its exit code and stdout.
pub fn run(program: &Path) -> (i32, String) {
    let output = Command::new(program)
        .output()
        .unwrap_or_else(|error| panic!("could not run {}: {error}", program.display()));
    (
        output.status.code().expect("killed by a signal"),
        String::from_utf8_lossy(&output.stdout).into_owned(),
    )
}

/// A fresh directory for one test's files, removed when dropped.
pub struct TestDir(pub PathBuf);

impl TestDir {
    pub fn new(test: &str) -> TestDir {
        let dir =
            std::env::temp_dir().join(format!("gleam-llvm-ir-test-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        TestDir(dir)
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `e_machine` of an ELF object, or `None` for other formats.
pub fn elf_machine(object: &[u8]) -> Option<u16> {
    if object.len() < 20 || &object[..4] != b"\x7fELF" {
        return None;
    }
    let bytes = [object[18], object[19]];
    Some(if object[5] == 2 {
        u16::from_be_bytes(bytes)
    } else {
        u16::from_le_bytes(bytes)
    })
}

/// ELF `e_machine` values the tests check.
pub const EM_X86_64: u16 = 62;
pub const EM_AARCH64: u16 = 183;
pub const EM_RISCV: u16 = 243;

/// Whether `haystack` contains `needle` (symbol names in an object).
pub fn contains(haystack: &[u8], needle: &str) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle.as_bytes())
}

/// What `llvm-objdump <flag>` prints for `object`, or `None` after
/// [`skip`] when llvm-objdump is missing.
pub fn objdump(object: &Path, flag: &str) -> Option<String> {
    let objdump = tool(&["llvm-objdump", "llvm-objdump-22"])?;
    let output = Command::new(objdump)
        .arg(flag)
        .arg(object)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "llvm-objdump {flag} {} failed:\n{}",
        object.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// What `file` says about `path`, or `None` after [`skip`] when `file` is
/// missing.
pub fn file_type(path: &Path) -> Option<String> {
    let file = tool(&["file"])?;
    let output = Command::new(file).arg("-b").arg(path).output().unwrap();
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Whether the host is the platform the execution tests build for: Linux or
/// macOS, where `cc`/`clang` produce runnable executables.
pub fn host_runs_executables() -> bool {
    cfg!(any(target_os = "linux", target_os = "macos"))
}
