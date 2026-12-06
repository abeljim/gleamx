//! Debug info end to end: the objects of a program built like the execution
//! tests (`-O0`, with debug info and `-g`) must have valid DWARF
//! (`llvm-dwarfdump --verify`) describing its functions, parameters and
//! locals, and gdb, when it is installed, must stop at a Gleam line and show
//! the Gleam call stack and variables. (Linked executables are not verified:
//! GNU ld garbles `.debug_str_offsets` even for some C-only programs.)
//!
//! `llvm-dwarfdump` is looked for next to clang, then on `PATH` (also as
//! `llvm-dwarfdump-22`); without it, or without clang, the test prints
//! `skipped:`, or fails when `GLEAM_NATIVE_REQUIRE_TOOLS=1`. gdb is optional.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::exec::{
    ENTRY_MODULE, EXEC_FFI_C, EXEC_IO_GLEAM, TestDir, clang, compile, tools_required,
};
use crate::native::{llvm, runtime};

/// Line numbers below refer to this source.
const SOURCE: &str = "\
import exec_io

fn add(a: Int, b: Int) -> Int {
  let sum = a + b
  sum
}

pub fn main() {
  let total = add(20, 22)
  exec_io.println(exec_io.int(total))
}
";
const SUM_LINE: u32 = 4;
const CALL_LINE: u32 = 9;

#[test]
fn debug_info() {
    let Some(clang) = clang() else { return };
    let Some(dwarfdump) = dwarfdump(clang) else {
        assert!(
            !tools_required(),
            "GLEAM_NATIVE_REQUIRE_TOOLS=1 but there is no llvm-dwarfdump"
        );
        eprintln!("skipped: no llvm-dwarfdump");
        return;
    };
    let dir = TestDir::new("debug_info");
    let (objects, exe) = build(&dir, clang);

    let mut info = String::new();
    for object in &objects {
        let verify = run(&dwarfdump, &["--verify".as_ref(), object.as_os_str()]);
        assert!(
            verify.contains("No errors."),
            "{}:\n{verify}",
            object.display()
        );
        info.push_str(&run(
            &dwarfdump,
            &["--debug-info".as_ref(), object.as_os_str()],
        ));
    }
    for name in [
        "\"main.gleam\"",
        "\"gleam\"",
        "\"main.add\"",
        "\"main.main\"",
        "\"a\"",
        "\"b\"",
        "\"sum\"",
        "\"total\"",
        "\"gleam_value\"",
    ] {
        assert!(info.contains(name), "no {name} in the debug info:\n{info}");
    }

    if let Some(gdb) = gdb() {
        let output = run(
            &gdb,
            &[
                "-nx".as_ref(),
                "-batch".as_ref(),
                "-ex".as_ref(),
                "set debuginfod enabled off".as_ref(),
                "-ex".as_ref(),
                format!("break main.gleam:{SUM_LINE}").as_ref(),
                "-ex".as_ref(),
                "run".as_ref(),
                "-ex".as_ref(),
                "backtrace".as_ref(),
                exe.as_os_str(),
            ],
        );
        // `add` runs as its borrow worker, named after `add`. Ints are
        // fixnums: 20 is 41 and 22 is 45.
        for expected in [
            format!("main.add (a=41, b=45) at main.gleam:{SUM_LINE}"),
            format!("main.main () at main.gleam:{CALL_LINE}"),
        ] {
            assert!(output.contains(&expected), "no {expected:?} in:\n{output}");
        }
    } else {
        eprintln!("skipped: no gdb");
    }
}

/// Compiles [`SOURCE`] at `-O0` with debug info, the source written next
/// to the executable: the objects of the Gleam modules, and the executable.
fn build(dir: &TestDir, clang: &Path) -> (Vec<PathBuf>, PathBuf) {
    let modules = compile(&[
        ("exec_io".into(), EXEC_IO_GLEAM.to_string()),
        (ENTRY_MODULE.into(), SOURCE.to_string()),
    ]);
    let _ = dir.write("main.gleam", SOURCE);
    let _ = dir.write("exec_io.gleam", EXEC_IO_GLEAM);
    let mut objects = vec![];
    for module in &modules {
        let source = llvm::SourceFile {
            path: format!("{}.gleam", module.name),
            directory: dir.0.to_string_lossy().into_owned(),
        };
        let file = crate::native::bitcode_file_name(&module.name);
        let bitcode = dir.write(&file, llvm::module(module, Some(&source)));
        let object = bitcode.with_extension("o");
        clang_ok(
            Command::new(clang)
                .arg("-c")
                .arg(&bitcode)
                .arg("-o")
                .arg(&object),
        );
        objects.push(object);
    }
    let mut inputs = objects.clone();
    let main = crate::native::function_symbol(ENTRY_MODULE, "main");
    inputs.push(dir.write("entry.bc", llvm::entry(&main, &[])));
    let _ = dir.write("gleam_rt.h", runtime::GLEAM_RT_H);
    inputs.push(dir.write("gleam_rt.c", runtime::GLEAM_RT_C));
    inputs.push(dir.write("exec_ffi.c", EXEC_FFI_C));
    let exe = dir.0.join("program");
    clang_ok(
        Command::new(clang)
            .args(&inputs)
            .arg("-lm")
            .arg("-pthread")
            .arg("-o")
            .arg(&exe),
    );
    (objects, exe)
}

/// Runs clang at `-O0` with `-g` and the arguments of `command`, which must
/// succeed and keep the debug info (clang drops invalid debug info with a
/// warning).
fn clang_ok(command: &mut Command) {
    let output = command
        .args(["-O0", "-g", "-Wno-override-module"])
        .output()
        .expect("run clang");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && !stderr.contains("debug info"),
        "clang failed or dropped the debug info:\n{stderr}"
    );
}

/// `llvm-dwarfdump` from clang's directory, else from `PATH`.
fn dwarfdump(clang: &Path) -> Option<PathBuf> {
    let names = ["llvm-dwarfdump", "llvm-dwarfdump-22"];
    let beside_clang = clang
        .parent()
        .into_iter()
        .flat_map(|dir| names.map(|name| dir.join(name)));
    beside_clang
        .chain(names.map(PathBuf::from))
        .find(|program| runs(program))
}

fn gdb() -> Option<PathBuf> {
    Some(PathBuf::from("gdb")).filter(|program| runs(program))
}

fn runs(program: &Path) -> bool {
    Command::new(program)
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
}

/// The stdout and stderr of `program` with `args`.
fn run(program: &Path, args: &[&std::ffi::OsStr]) -> String {
    let output = Command::new(program)
        .args(args)
        .output()
        .unwrap_or_else(|error| panic!("could not run {}: {error}", program.display()));
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}
