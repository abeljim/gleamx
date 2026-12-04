//! Debug info end to end: a module with a compile unit, a file, subprograms,
//! local variables (`llvm.dbg.declare` on allocas) and line locations is
//! compiled by `compile::driver` (clang `-O0 -g`) and run under gdb and lldb
//! in batch mode, which must stop at a `file:line` breakpoint in the right
//! function and show the right variable values.
//!
//! Tools, found on `PATH` (a missing one skips that part, or fails it with
//! `GLEAM_LLVM_IR_REQUIRE_TOOLS=1`): `clang` (LLVM 22), and `gdb` (Linux
//! only) and `lldb` (or `lldb-22`; `$GLEAM_LLVM_IR_LLDB` overrides).
#![cfg(not(target_family = "wasm"))]

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::string::String;

use common::*;
use gleam_llvm_ir::builder::String as IrString;
use gleam_llvm_ir::builder::*;
use gleam_llvm_ir::compile::OptLevel;
use gleam_llvm_ir::compile::driver::{Driver, DriverError, DriverOptions, Input, OutputKind};

/// The source file the debug info describes, written next to the program so
/// debuggers can show it. Line numbers below refer to it.
const SOURCE_NAME: &str = "debug_info.gleam";
const SOURCE: &str = "\
// Written by compiler-llvm-ir/tests/debug_info.rs.
fn compute(n: Int) -> Int {
  let doubled = n * 2
  let total = doubled + 1
  total
}

pub fn main() {
  compute(20)
}
";
const COMPUTE_LINE: u32 = 2;
const DOUBLED_LINE: u32 = 3;
const TOTAL_LINE: u32 = 4;
const RESULT_LINE: u32 = 5;
const MAIN_LINE: u32 = 8;
const CALL_LINE: u32 = 9;

/// The argument `main` passes; `compute` returns `2 * ARGUMENT + 1`, which
/// `main` returns as the exit code.
const ARGUMENT: i64 = 20;

/// Like `host_builder`, but keeping debug info (`strip = false`).
fn debug_builder(name: &str) -> Builder {
    let target = Target::x86_64_linux_gnu();
    let mut b = Builder::init(Options {
        name: name.as_bytes(),
        strip: false,
        ..Options::new(&target)
    });
    b.target_triple = IrString::NONE;
    b.data_layout.string_repr = IrString::NONE;
    b
}

fn ms(b: &mut Builder, text: &str) -> MetadataString {
    b.metadata_string(text.as_bytes())
}

/// `!{i32 behavior, !"name", i32 value}` for `llvm.module.flags`.
fn module_flag(b: &mut Builder, behavior: i64, name: &str, value: i64) -> Metadata {
    let behavior = b.int_const(Type::I32, behavior);
    let behavior = b.metadata_constant(behavior);
    let name = ms(b, name).to_metadata();
    let value = b.int_const(Type::I32, value);
    let value = b.metadata_constant(value);
    b.metadata_tuple(&[behavior, name, value])
}

fn subprogram(
    b: &mut Builder,
    file: Metadata,
    cu: Metadata,
    name: &str,
    line: u32,
    ty: Metadata,
) -> Metadata {
    let name = ms(b, name);
    b.debug_subprogram(
        Some(file),
        Some(name),
        None,
        line,
        line,
        Some(ty),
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
    )
}

/// A body for `f` that keeps names and debug locations.
fn debug_body(b: &mut Builder, f: FunctionIndex) -> WipFunction<'_> {
    let mut wip = WipFunction::init(
        b,
        WipFunctionInitOptions {
            function: f,
            strip: false,
        },
    );
    let entry = wip.block(0, b"entry");
    wip.cursor = WipFunctionCursor {
        block: entry,
        instruction: 0,
    };
    wip
}

fn location(scope: Metadata, line: u32, column: u32) -> DebugLocation {
    DebugLocation::Location(DebugLocationLocation {
        line,
        column,
        scope: scope.to_optional(),
        inlined_at: MetadataOptional::NONE,
    })
}

/// `llvm.dbg.declare(ptr slot, variable, !DIExpression())`.
fn declare(wip: &mut WipFunction<'_>, slot: Value, variable: Metadata) {
    let slot = wip.debug_value(slot).to_value();
    let expression = wip.builder.debug_expression(&[]).to_value();
    wip.call_intrinsic(
        FastMathKind::Normal,
        FunctionAttributes::NONE,
        Intrinsic::DbgDeclare,
        &[],
        &[slot, variable.to_value(), expression],
        b"",
    );
}

/// A stack slot for an `i64`.
fn slot(wip: &mut WipFunction<'_>, name: &str) -> Value {
    wip.alloca(
        FunctionInstructionAllocaKind::Normal,
        Type::I64,
        Value::NONE,
        Alignment::from_byte_units(8),
        AddrSpace::DEFAULT,
        name.as_bytes(),
    )
}

fn store(wip: &mut WipFunction<'_>, value: Value, ptr: Value) {
    wip.store(
        MemoryAccessKind::Normal,
        value,
        ptr,
        Alignment::from_byte_units(8),
    );
}

fn load(wip: &mut WipFunction<'_>, ptr: Value, name: &str) -> Value {
    wip.load(
        MemoryAccessKind::Normal,
        Type::I64,
        ptr,
        Alignment::from_byte_units(8),
        name.as_bytes(),
    )
}

/// The program [`SOURCE`] describes, with debug info for `directory`.
fn program(directory: &Path) -> Builder {
    let mut b = debug_builder(SOURCE_NAME);
    let filename = ms(&mut b, SOURCE_NAME);
    let directory = ms(&mut b, directory.to_str().unwrap());
    let file = b.debug_file(Some(filename), Some(directory));
    let producer = ms(&mut b, "compiler-llvm-ir debug_info test");
    let cu = b.debug_compile_unit(
        Some(file),
        Some(producer),
        None,
        None,
        MetadataCompileUnitOptions { optimized: false },
    );
    let dbg_cu = b.string(b"llvm.dbg.cu");
    b.add_named_metadata(dbg_cu, &[cu]);
    let debug_info_version = module_flag(&mut b, 2, "Debug Info Version", 3);
    let dwarf_version = module_flag(&mut b, 7, "Dwarf Version", 4);
    let flags = b.string(b"llvm.module.flags");
    b.add_named_metadata(flags, &[debug_info_version, dwarf_version]);

    let int_name = ms(&mut b, "Int");
    let int = b.debug_signed_type(Some(int_name), 64);
    let compute_types = b.metadata_tuple(&[int, int]);
    let compute_ty = b.debug_subroutine_type(Some(compute_types));
    let main_types = b.metadata_tuple(&[int]);
    let main_ty = b.debug_subroutine_type(Some(main_types));

    // fn compute(n) { let doubled = n * 2; let total = doubled + 1; total }
    let compute = function(&mut b, "compute", Type::I64, &[Type::I64]);
    let compute_sp = subprogram(&mut b, file, cu, "compute", COMPUTE_LINE, compute_ty);
    compute.set_subprogram(compute_sp, &mut b);
    let mut wip = debug_body(&mut b, compute);
    wip.debug_location = location(compute_sp, COMPUTE_LINE, 1);
    let n_slot = slot(&mut wip, "n.addr");
    let doubled_slot = slot(&mut wip, "doubled");
    let total_slot = slot(&mut wip, "total");
    let n = wip.arg(0);
    store(&mut wip, n, n_slot);
    let n_name = ms(wip.builder, "n");
    let n_var = wip.builder.debug_parameter(
        Some(n_name),
        Some(file),
        Some(compute_sp),
        COMPUTE_LINE,
        Some(int),
        1,
    );
    declare(&mut wip, n_slot, n_var);

    wip.debug_location = location(compute_sp, DOUBLED_LINE, 3);
    let n = load(&mut wip, n_slot, "n");
    let two = wip.builder.int_value(Type::I64, 2);
    let doubled = wip.bin(FunctionInstructionTag::Mul, n, two, b"mul");
    store(&mut wip, doubled, doubled_slot);
    let doubled_name = ms(wip.builder, "doubled");
    let doubled_var = wip.builder.debug_local_var(
        Some(doubled_name),
        Some(file),
        Some(compute_sp),
        DOUBLED_LINE,
        Some(int),
    );
    declare(&mut wip, doubled_slot, doubled_var);

    wip.debug_location = location(compute_sp, TOTAL_LINE, 3);
    let doubled = load(&mut wip, doubled_slot, "doubled.value");
    let one = wip.builder.int_value(Type::I64, 1);
    let total = wip.bin(FunctionInstructionTag::Add, doubled, one, b"add");
    store(&mut wip, total, total_slot);
    let total_name = ms(wip.builder, "total");
    let total_var = wip.builder.debug_local_var(
        Some(total_name),
        Some(file),
        Some(compute_sp),
        TOTAL_LINE,
        Some(int),
    );
    declare(&mut wip, total_slot, total_var);

    wip.debug_location = location(compute_sp, RESULT_LINE, 3);
    let total = load(&mut wip, total_slot, "total.value");
    wip.ret(total);
    finish(wip);

    // pub fn main() { compute(20) }, returning the result as the exit code.
    let main = function(&mut b, "main", Type::I32, &[]);
    let main_sp = subprogram(&mut b, file, cu, "main", MAIN_LINE, main_ty);
    main.set_subprogram(main_sp, &mut b);
    let compute_fn_ty = compute.type_of(&b);
    let compute_value = compute.to_value(&b);
    let mut wip = debug_body(&mut b, main);
    wip.debug_location = location(main_sp, CALL_LINE, 3);
    let argument = wip.builder.int_value(Type::I64, ARGUMENT);
    let result = call(&mut wip, compute_fn_ty, compute_value, &[argument]);
    let code = wip.cast(FunctionInstructionTag::Trunc, result, Type::I32, b"code");
    wip.ret(code);
    finish(wip);
    b
}

/// Writes [`SOURCE`] and compiles [`program`] with clang `-O0 -g` into
/// `dir`, returning the executable, or `None` after [`skip`].
fn build(dir: &TestDir) -> Option<PathBuf> {
    if !host_runs_executables() {
        return None;
    }
    let driver = match Driver::new(DriverOptions {
        opt_level: OptLevel::O0,
        // Debug info is already in the module; `-g` makes clang keep it
        // through the link (dsymutil on macOS).
        extra_args: vec!["-g".into()],
        ..DriverOptions::default()
    }) {
        Ok(driver) => driver,
        Err(
            error @ (DriverError::NotFound { .. }
            | DriverError::TooOld { .. }
            | DriverError::UnknownVersion { .. }),
        ) => {
            skip(&format!("no usable clang: {error}"));
            return None;
        }
        Err(error) => panic!("{error}"),
    };
    std::fs::write(dir.path(SOURCE_NAME), SOURCE).unwrap();
    let mut b = program(&dir.0);
    let ir = text(&mut b);
    let bitcode = bitcode(&mut b);
    let exe = dir.path("debug_info");
    driver
        .compile(Input::Bitcode(&bitcode), OutputKind::Executable, &exe)
        .unwrap_or_else(|error| panic!("{error}\n{ir}"));
    assert_eq!(run(&exe), ((2 * ARGUMENT + 1) as i32, String::new()));
    Some(exe)
}

/// Runs a debugger in batch mode and returns its stdout and stderr.
fn debugger(program: &Path, args: &[String], exe: &Path) -> String {
    let output = Command::new(program)
        .args(args)
        .arg(exe)
        .output()
        .unwrap_or_else(|error| panic!("could not run {}: {error}", program.display()));
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn assert_contains(output: &str, needles: &[&str]) {
    for needle in needles {
        assert!(
            output.contains(needle),
            "{needle:?} missing from:\n{output}"
        );
    }
}

#[test]
fn gdb_breakpoint_by_file_and_line() {
    if !cfg!(target_os = "linux") {
        return;
    }
    let dir = TestDir::new("debug-info-gdb");
    let Some(exe) = build(&dir) else { return };
    let Some(gdb) = tool(&["gdb"]) else { return };
    let commands = [
        format!("break {SOURCE_NAME}:{TOTAL_LINE}"),
        "run".into(),
        "print doubled".into(),
        "print n".into(),
        "info line".into(),
        "backtrace".into(),
    ];
    let mut args: Vec<String> = vec!["-batch".into(), "-nx".into()];
    for command in commands {
        args.push("-ex".into());
        args.push(command);
    }
    let output = debugger(&gdb, &args, &exe);
    assert_contains(
        &output,
        &[
            &format!("Breakpoint 1, compute (n={ARGUMENT}) at "),
            &format!("{SOURCE_NAME}:{TOTAL_LINE}\n"),
            // The source line, shown because the file exists.
            "  let total = doubled + 1",
            &format!("$1 = {}", 2 * ARGUMENT),
            &format!("$2 = {ARGUMENT}"),
            &format!("Line {TOTAL_LINE} of \"{SOURCE_NAME}\""),
            "in main () at ",
            &format!("{SOURCE_NAME}:{CALL_LINE}"),
        ],
    );
}

#[test]
fn lldb_breakpoint_by_file_and_line() {
    let dir = TestDir::new("debug-info-lldb");
    let Some(exe) = build(&dir) else { return };
    let lldb = match std::env::var_os("GLEAM_LLVM_IR_LLDB") {
        Some(lldb) => PathBuf::from(lldb),
        None => match tool(&["lldb", "lldb-22"]) {
            Some(lldb) => lldb,
            None => return,
        },
    };
    let commands = [
        format!("breakpoint set --file {SOURCE_NAME} --line {TOTAL_LINE}"),
        "run".into(),
        "frame variable doubled n".into(),
        "thread backtrace".into(),
    ];
    let mut args: Vec<String> = vec!["--batch".into(), "--no-lldbinit".into()];
    for command in commands {
        args.push("-o".into());
        args.push(command);
    }
    let output = debugger(&lldb, &args, &exe);
    assert_contains(
        &output,
        &[
            "Breakpoint 1: where = debug_info`compute",
            "stop reason = breakpoint 1.1",
            &format!("debug_info`compute(n={ARGUMENT}) at {SOURCE_NAME}:{TOTAL_LINE}:3"),
            // lldb names the type after its encoding and size, not `Int`.
            &format!(") doubled = {}", 2 * ARGUMENT),
            &format!(") n = {ARGUMENT}"),
            &format!("debug_info`main at {SOURCE_NAME}:{CALL_LINE}:3"),
        ],
    );
}
