//! Tests of `echo`, `string.inspect` and string prefix patterns on Gleam
//! programs: the modules are lowered (with reference counting, validated),
//! run in the NIR interpreter (which checks for leaks), and compiled with
//! clang and the runtime and run at `-O0` and `-O2` with leak checking (when
//! clang 22 is on `PATH`, see `llvm.rs`).
//!
//! The expected output of values whose type is known is what the Erlang
//! target prints for the same program (`gleam run --target erlang`).

use super::llvm::{TestDir, clang, command_output, verify};
use crate::analyse::{ModuleAnalyzerConstructor, TargetSupport};
use crate::build::{Origin, Target};
use crate::config::PackageConfig;
use crate::line_numbers::LineNumbers;
use crate::native::interp::{CustomTypes, InterpError, Program, format_float, inspect};
use crate::native::nir::{self, TypeDesc};
use crate::native::validate::{self, Phase};
use crate::native::{ModuleConfig, llvm, module_nir, runtime};
use crate::type_::{PRELUDE_MODULE_NAME, build_prelude};
use crate::uid::UniqueIdGenerator;
use crate::warning::{TypeWarningEmitter, WarningEmitter};
use camino::{Utf8Path, Utf8PathBuf};
use std::collections::{HashMap, HashSet};
use std::process::Command;

const INSPECT_FFI_C: &str = include_str!("inspect_ffi.c");

/// Type checks and lowers `modules` (`(name, source)`, each depending only
/// on the ones before it) of the package `thepackage`, whose sources are at
/// `src/<name>.gleam`.
pub(super) fn compile_modules(modules: &[(&str, &str)]) -> Vec<nir::Module> {
    let ids = UniqueIdGenerator::new();
    let mut interfaces = im::HashMap::new();
    let _ = interfaces.insert(PRELUDE_MODULE_NAME.into(), build_prelude(&ids));
    let config = PackageConfig {
        name: "thepackage".into(),
        ..Default::default()
    };
    let mut lowered = vec![];
    for (name, src) in modules {
        let parsed = crate::parse::parse_module(
            Utf8PathBuf::from("test/path"),
            src,
            &WarningEmitter::null(),
        )
        .expect("syntax error");
        let mut ast = parsed.module;
        ast.name = (*name).into();
        let path = format!("src/{name}.gleam");
        let module = ModuleAnalyzerConstructor::<()> {
            target: Target::Erlang,
            ids: &ids,
            origin: Origin::Src,
            importable_modules: &interfaces,
            warnings: &TypeWarningEmitter::null(),
            direct_dependencies: &HashMap::new(),
            dev_dependencies: &HashSet::new(),
            target_support: TargetSupport::NotEnforced,
            package_config: &config,
        }
        .infer_module(ast, LineNumbers::new(src), path.as_str().into())
        .expect("should type check");
        let _ = interfaces.insert((*name).into(), module.type_info.clone());
        let line_numbers = LineNumbers::new(src);
        let nir = module_nir(&ModuleConfig {
            module: &module,
            line_numbers: &line_numbers,
            path: Utf8Path::new(&path),
            modules: &interfaces,
            root: None,
        })
        .expect("should lower");
        lowered.push(nir);
    }
    lowered
}

/// Runs `<main_module>.main` in the interpreter, with the C externals of
/// `inspect_ffi.c` it can provide, and returns what it wrote to stderr.
pub(super) fn interpret(modules: &[nir::Module], main_module: &str) -> Result<String, InterpError> {
    let mut program = Program::new(modules)?;
    let _ = program.external("inspect_ffi_untyped", |heap, args| {
        let value = *args.first().ok_or("no argument")?;
        let text = inspect(heap, &CustomTypes::new(), value, &TypeDesc::Unknown)
            .map_err(|error| error.to_string())?;
        Ok(heap.string(&text))
    });
    let _ = program.run(&format!("{main_module}.main"), vec![])?;
    Ok(program.stderr().into())
}

/// Compiles the modules, links them with the runtime and `inspect_ffi.c`,
/// runs `<main_module>.main` at `-O0` and `-O2` with leak checking, and
/// checks it exits with 0 and writes `stderr`. Does nothing without clang.
pub(super) fn check_compiled(name: &str, modules: &[nir::Module], main_module: &str, stderr: &str) {
    let Some(clang) = clang() else { return };
    let dir = TestDir::new(name);
    let mut inputs = vec![];
    for (index, module) in modules.iter().enumerate() {
        let path = dir.write(&format!("module{index}.bc"), llvm::module(module, None));
        verify(&path);
        inputs.push(path);
    }
    let main = crate::native::function_symbol(main_module, "main");
    inputs.push(dir.write("entry.bc", llvm::entry(&main, &[])));
    let _ = dir.write("gleam_rt.h", runtime::GLEAM_RT_H);
    inputs.push(dir.write("gleam_rt.c", runtime::GLEAM_RT_C));
    inputs.push(dir.write("inspect_ffi.c", INSPECT_FFI_C));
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
        let actual = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            (output.status.code(), actual.as_ref()),
            (Some(0), stderr),
            "{name} at {opt_level}"
        );
    }
}

/// What `echo` writes for each `(line, message, value)` in `src/<module>.gleam`.
fn echoes(module: &str, echoes: &[(u32, Option<&str>, &str)]) -> String {
    echoes
        .iter()
        .map(|(line, message, value)| {
            let message = message.map(|m| format!(" {m}")).unwrap_or_default();
            format!("\x1b[90msrc/{module}.gleam:{line}\x1b[39m{message}\n{value}\n")
        })
        .collect()
}

const TYPES: &str = r#"pub type Pair(a, b) {
  Pair(first: a, second: b)
}

pub type Opt(a) {
  Some(a)
  None
}
"#;

const PROGRAM: &str = r##"import other/types.{type Opt, None, Pair, Some}

pub type Tree(a) {
  Leaf
  Node(Tree(a), a, Tree(a))
}

pub type Rose(a) {
  Rose(a, List(Rose(a)))
}

type Shape {
  Circle(radius: Float)
  Square(side: Float, label: String)
}

type HTTPError {
  HTTPError
}

pub fn main() {
  echo 1
  echo -42
  echo [1.0, -0.5, 0.1, 1.0e20, 123_456.789, 1.0e-5, 0.001, 1000.0, 1.0e15 +. 0.25]
  echo "tab\t \"quoted\" \\ é \u{7F} \u{85} \u{1} 😀"
  echo #(True, False, Nil)
  echo #()
  echo #(1, #("nested", []))
  echo [1, 2, 3]
  echo [72, 105]
  echo []
  echo [[1], [2, 3]]
  echo ["a", "b"]
  let ok: Result(Int, String) = Ok(1)
  echo ok
  let error: Result(Int, String) = Error("bad")
  echo error
  echo Node(Leaf, 1, Node(Leaf, 2, Leaf))
  echo Rose("root", [Rose("leaf", [])])
  echo [Circle(1.5), Square(2.0, "sq")]
  echo HTTPError
  echo Some(Pair(1, "x"))
  let none: Opt(Int) = None
  echo none
  echo Node(Leaf, Some([Ok(1), Error(Nil)]), Leaf)
  echo fn(a, b) { a + b }
  echo main
  echo 5 as "a message"
  let x = 7 |> echo |> add(1) |> echo as "piped"
  let y = echo x + 1
  y |> echo
  echo classify("abcdef")
  echo classify("abc")
  echo classify("ab")
  echo classify("xyz")
  echo classify("y")
  echo classify("éclair")
  echo classify("other")
  echo pair_prefix(#("key=value", 1))
  echo pair_prefix(#("nokey", 2))
  echo guarded("n:5")
  echo guarded("n:")
  let assert "let " <> rest = "let it be"
  echo rest
  Nil
}

fn add(a: Int, b: Int) -> Int {
  a + b
}

fn classify(s: String) -> String {
  case s {
    "abc" <> rest if rest == "" -> "exactly abc"
    "abc" as prefix <> rest -> prefix <> " then " <> rest
    "ab" -> "ab"
    "x" <> rest | "y" <> rest -> "x or y then " <> rest
    "é" <> rest -> "e acute then " <> rest
    _ -> "other"
  }
}

fn pair_prefix(pair: #(String, Int)) -> String {
  case pair {
    #("key=" <> value, _) -> value
    #(_, n) if n > 1 -> "big"
    _ -> "none"
  }
}

fn guarded(s: String) -> Opt(String) {
  case s {
    "n:" <> number if number != "" -> Some(number)
    _ -> None
  }
}
"##;

/// What the Erlang target's `echo` prints for [`PROGRAM`].
const PROGRAM_ECHOES: &[(u32, Option<&str>, &str)] = &[
    (22, None, "1"),
    (23, None, "-42"),
    (
        24,
        None,
        "[1.0, -0.5, 0.1, 1.0e20, 123456.789, 1.0e-5, 0.001, 1.0e3, 1000000000000000.2]",
    ),
    (
        25,
        None,
        "\"tab\\t \\\"quoted\\\" \\\\ é \\u{007F} \\u{0085} \\u{0001} 😀\"",
    ),
    (26, None, "#(True, False, Nil)"),
    (27, None, "#()"),
    (28, None, "#(1, #(\"nested\", []))"),
    (29, None, "[1, 2, 3]"),
    (30, None, "charlist.from_string(\"Hi\")"),
    (31, None, "[]"),
    (32, None, "[[1], [2, 3]]"),
    (33, None, "[\"a\", \"b\"]"),
    (35, None, "Ok(1)"),
    (37, None, "Error(\"bad\")"),
    (38, None, "Node(Leaf, 1, Node(Leaf, 2, Leaf))"),
    (39, None, "Rose(\"root\", [Rose(\"leaf\", [])])"),
    (40, None, "[Circle(1.5), Square(2.0, \"sq\")]"),
    (41, None, "HTTPError"),
    (42, None, "Some(Pair(1, \"x\"))"),
    (44, None, "None"),
    (45, None, "Node(Leaf, Some([Ok(1), Error(Nil)]), Leaf)"),
    (46, None, "//fn(a, b) { ... }"),
    (47, None, "//fn() { ... }"),
    (48, Some("a message"), "5"),
    (49, None, "7"),
    (49, Some("piped"), "8"),
    (50, None, "9"),
    (51, None, "9"),
    (52, None, "\"abc then def\""),
    (53, None, "\"exactly abc\""),
    (54, None, "\"ab\""),
    (55, None, "\"x or y then yz\""),
    (56, None, "\"x or y then \""),
    (57, None, "\"e acute then clair\""),
    (58, None, "\"other\""),
    (59, None, "\"value\""),
    (60, None, "\"big\""),
    (61, None, "Some(\"5\")"),
    (62, None, "None"),
    (64, None, "\"it be\""),
];

#[test]
fn echo_like_erlang_interpreted() {
    let modules = compile_modules(&[("other/types", TYPES), ("my/mod", PROGRAM)]);
    assert_eq!(
        interpret(&modules, "my/mod"),
        Ok(echoes("my/mod", PROGRAM_ECHOES))
    );
}

#[test]
fn echo_like_erlang_compiled() {
    let modules = compile_modules(&[("other/types", TYPES), ("my/mod", PROGRAM)]);
    check_compiled(
        "echo-like-erlang",
        &modules,
        "my/mod",
        &echoes("my/mod", PROGRAM_ECHOES),
    );
}

const STRING: &str = "pub fn inspect(term: anything) -> String { todo }";

/// Values whose type is not known where they are inspected print from their
/// word alone, unlike on Erlang (see "Type descriptors" in the design
/// document); `string.inspect` knows the type of its argument.
const UNTYPED: &str = r#"import gleam/string
import other/types.{Pair, Some}

@external(native, "./inspect_ffi.c", "inspect_ffi_untyped")
fn untyped(value: a) -> String

fn generic(x: a) -> a {
  echo x
}

pub fn main() {
  let _ = generic(1)
  let _ = generic(True)
  let _ = generic([1, 2])
  let _ = generic(#(1.5, "s", [Nil]))
  let _ = generic(Some(1))
  let _ = generic(Error(1))
  let _ = generic(fn(x: Int) { x })
  echo untyped(Pair([72, 105], -3))
  echo string.inspect(Some([Some(1)]))
  echo string.inspect(fn() { 1 })
}
"#;

const UNTYPED_ECHOES: &[(u32, Option<&str>, &str)] = &[
    (8, None, "1"),
    // `True` is the immediate 1.
    (8, None, "1"),
    (8, None, "[1, 2]"),
    // `Nil` is the immediate 0.
    (8, None, "#(1.5, \"s\", [0])"),
    // Some(1): a record of tag 0 is shown as a tuple.
    (8, None, "#(1)"),
    (8, None, "//native(#1(1))"),
    // A closure does not record its arity.
    (8, None, "//fn(...) { ... }"),
    (19, None, "\"#(charlist.from_string(\\\"Hi\\\"), -3)\""),
    (20, None, "\"Some([Some(1)])\""),
    (21, None, "\"//fn() { ... }\""),
];

#[test]
fn untyped_inspection_interpreted() {
    let modules = compile_modules(&[
        ("gleam/string", STRING),
        ("other/types", TYPES),
        ("my/mod", UNTYPED),
    ]);
    assert_eq!(
        interpret(&modules, "my/mod"),
        Ok(echoes("my/mod", UNTYPED_ECHOES))
    );
}

#[test]
fn untyped_inspection_compiled() {
    let modules = compile_modules(&[
        ("gleam/string", STRING),
        ("other/types", TYPES),
        ("my/mod", UNTYPED),
    ]);
    check_compiled(
        "untyped-inspection",
        &modules,
        "my/mod",
        &echoes("my/mod", UNTYPED_ECHOES),
    );
}

/// Dicts made with the runtime's dicts (`gleam_rt_dict_insert`), like the
/// standard library's `gleam/dict`.
const DICT: &str = r#"pub type Dict(k, v)

@external(native, "./inspect_ffi.c", "inspect_ffi_dict")
pub fn from_list(entries: List(#(k, v))) -> Dict(k, v)
"#;

const DICTS: &str = r#"import gleam/dict

pub type Holder {
  Holder(dict.Dict(Bool, List(Int)))
}

fn generic(x: a) -> a {
  echo x
}

pub fn main() {
  echo dict.from_list([#("b", 2), #("a", 1)])
  echo dict.from_list([#(True, [1]), #(False, [])])
  echo Holder(dict.from_list([#(False, [2, 3])]))
  echo dict.from_list([#(3, dict.from_list([#(1.5, Nil)])), #(-10, dict.from_list([]))])
  echo dict.from_list([#(#(1, "b"), 0), #(#(1, "a"), 0), #(#(0, "z"), 0)])
  let _ = generic(dict.from_list([#(True, "x")]))
  echo dict.from_list([#(1, 1), #(2, 2)]) == dict.from_list([#(2, 2), #(1, 1), #(2, 2)])
  echo dict.from_list([#(1, 1)]) == dict.from_list([#(1, 2)])
  echo dict.from_list([#(dict.from_list([#(1, 1)]), 1)])
    == dict.from_list([#(dict.from_list([#(1, 1)]), 1)])
}
"#;

/// Entries sorted by key, like Erlang prints small maps.
const DICT_ECHOES: &[(u32, Option<&str>, &str)] = &[
    (12, None, "dict.from_list([#(\"a\", 1), #(\"b\", 2)])"),
    (13, None, "dict.from_list([#(False, []), #(True, [1])])"),
    (14, None, "Holder(dict.from_list([#(False, [2, 3])]))"),
    (
        15,
        None,
        "dict.from_list([#(-10, dict.from_list([])), #(3, dict.from_list([#(1.5, Nil)]))])",
    ),
    (
        16,
        None,
        "dict.from_list([#(#(0, \"z\"), 0), #(#(1, \"a\"), 0), #(#(1, \"b\"), 0)])",
    ),
    // Untyped, `True` is the immediate 1 (Erlang prints `True`).
    (8, None, "dict.from_list([#(1, \"x\")])"),
    (18, None, "True"),
    (19, None, "False"),
    (20, None, "True"),
];

#[test]
fn dicts_compiled() {
    let modules = compile_modules(&[("gleam/dict", DICT), ("my/dicts", DICTS)]);
    check_compiled(
        "inspect-dicts",
        &modules,
        "my/dicts",
        &echoes("my/dicts", DICT_ECHOES),
    );
}

/// Records with fields declared `Float`, which hold the doubles themselves
/// (`RAW_FIELDS` objects): printed in declared field order whether the type
/// is known or not, and generic fields instantiated at `Float` (boxed).
const RAW_FIELDS: &str = r#"import gleam/string

pub type Particle {
  Particle(x: Float, name: String, mass: Float)
}

pub type Box(a) {
  Box(value: a)
}

pub type Shape {
  Circle(r: Float)
  Ring(r: Float, inner: Float, label: String)
}

@external(native, "./inspect_ffi.c", "inspect_ffi_untyped")
fn untyped(value: a) -> String

fn generic(x: a) -> a {
  echo x
}

pub fn main() {
  let p = Particle(1.5, "p", 3.0)
  echo p
  echo [Circle(1.0), Ring(2.5, 1.0e20, "r")]
  echo Box(2.5)
  echo Box(p)
  echo #(p, 0.5)
  echo string.inspect(Particle(..p, x: 0.1))
  echo untyped(p)
  let _ = generic(p)
  let _ = generic(Ring(0.1, 0.2, "x"))
}
"#;

const RAW_FIELDS_ECHOES: &[(u32, Option<&str>, &str)] = &[
    (25, None, "Particle(1.5, \"p\", 3.0)"),
    (26, None, "[Circle(1.0), Ring(2.5, 1.0e20, \"r\")]"),
    (27, None, "Box(2.5)"),
    (28, None, "Box(Particle(1.5, \"p\", 3.0))"),
    (29, None, "#(Particle(1.5, \"p\", 3.0), 0.5)"),
    (30, None, "\"Particle(0.1, \\\"p\\\", 3.0)\""),
    // Untyped, a record of tag 0 is shown as a tuple.
    (31, None, "\"#(1.5, \\\"p\\\", 3.0)\""),
    (20, None, "#(1.5, \"p\", 3.0)"),
    (20, None, "//native(#1(0.1, 0.2, \"x\"))"),
];

#[test]
fn raw_float_fields_interpreted() {
    let modules = compile_modules(&[("gleam/string", STRING), ("my/raw", RAW_FIELDS)]);
    assert_eq!(
        interpret(&modules, "my/raw"),
        Ok(echoes("my/raw", RAW_FIELDS_ECHOES))
    );
}

#[test]
fn raw_float_fields_compiled() {
    let modules = compile_modules(&[("gleam/string", STRING), ("my/raw", RAW_FIELDS)]);
    check_compiled(
        "inspect-raw-fields",
        &modules,
        "my/raw",
        &echoes("my/raw", RAW_FIELDS_ECHOES),
    );
}

/// Records with raw `Float` fields as dict keys: hashed, compared and
/// ordered by their fields (Floats numerically), like on Erlang.
const RAW_FIELD_DICTS: &str = r#"import gleam/dict

pub type Particle {
  Particle(x: Float, name: String, mass: Float)
}

pub type Pair(a) {
  Pair(a, Float)
}

pub fn main() {
  echo dict.from_list([
    #(Particle(2.5, "a", 1.0), 1),
    #(Particle(0.5, "b", 1.0), 2),
    #(Particle(0.5, "a", 1.0), 3),
    #(Particle(-1.0, "z", 1.0), 4),
    #(Particle(0.5, "b", 1.0), 5),
  ])
  echo dict.from_list([#(Pair("x", 1.5), Nil), #(Pair("x", 1.25), Nil)])
  echo dict.from_list([#(Particle(1.0, "p", 2.0), 1), #(Particle(1.0, "q", 2.0), 2)])
    == dict.from_list([#(Particle(1.0, "q", 2.0), 2), #(Particle(1.0, "p", 2.0), 1)])
  echo dict.from_list([#(Particle(1.0, "p", 2.0), 1)])
    == dict.from_list([#(Particle(1.0, "p", 2.5), 1)])
}
"#;

const RAW_FIELD_DICT_ECHOES: &[(u32, Option<&str>, &str)] = &[
    (
        12,
        None,
        "dict.from_list([#(Particle(-1.0, \"z\", 1.0), 4), #(Particle(0.5, \"a\", 1.0), 3), \
         #(Particle(0.5, \"b\", 1.0), 5), #(Particle(2.5, \"a\", 1.0), 1)])",
    ),
    (
        19,
        None,
        "dict.from_list([#(Pair(\"x\", 1.25), Nil), #(Pair(\"x\", 1.5), Nil)])",
    ),
    (20, None, "True"),
    (22, None, "False"),
];

#[test]
fn raw_float_field_dicts_compiled() {
    let modules = compile_modules(&[("gleam/dict", DICT), ("my/raw_dicts", RAW_FIELD_DICTS)]);
    check_compiled(
        "inspect-raw-field-dicts",
        &modules,
        "my/raw_dicts",
        &echoes("my/raw_dicts", RAW_FIELD_DICT_ECHOES),
    );
}

/// Bit arrays made in C (bit array expressions are not supported yet).
const BITS: &str = r#"@external(native, "./inspect_ffi.c", "inspect_ffi_bits")
fn bits(bytes: List(Int), bit_length: Int) -> BitArray

@external(native, "./inspect_ffi.c", "inspect_ffi_untyped")
fn untyped(value: a) -> String

pub fn main() {
  echo bits([104, 105], 16)
  echo bits([], 0)
  echo bits([255, 1], 16)
  echo bits([32], 3)
  echo bits([104, 80], 12)
  echo [bits([97], 8)]
  echo untyped(bits([255], 8))
}
"#;

/// Like on Erlang: byte-aligned UTF-8 prints as a string.
const BITS_ECHOES: &[(u32, Option<&str>, &str)] = &[
    (8, None, "\"hi\""),
    (9, None, "\"\""),
    (10, None, "<<255, 1>>"),
    (11, None, "<<1:size(3)>>"),
    (12, None, "<<104, 5:size(4)>>"),
    (13, None, "[\"a\"]"),
    (14, None, "\"<<255>>\""),
];

#[test]
fn bit_arrays_compiled() {
    let modules = compile_modules(&[("my/bits", BITS)]);
    check_compiled(
        "inspect-bit-arrays",
        &modules,
        "my/bits",
        &echoes("my/bits", BITS_ECHOES),
    );
}

/// Bit arrays built and sliced in Gleam, including unaligned slices and a
/// slice that is a view of a larger bit array. Expected output from
/// `gleam run --target erlang`.
const GLEAM_BITS: &str = r#"pub fn main() {
  echo <<104, 105, 33>>
  echo <<1:3>>
  let assert <<_:1, rest:bits>> = <<104, 105, 33>>
  echo rest
  let big = <<0:size(800), 104, 105, 255>>
  let assert <<_:size(800), tail:bits>> = big
  echo tail
  let assert <<_:size(795), view:bits>> = big
  echo view
  echo [rest, view]
}
"#;

const GLEAM_BITS_ECHOES: &[(u32, Option<&str>, &str)] = &[
    (2, None, "\"hi!\""),
    (3, None, "<<1:size(3)>>"),
    (5, None, "<<208, 210, 33:size(7)>>"),
    (8, None, "<<104, 105, 255>>"),
    (10, None, "<<3, 67, 79, 31:size(5)>>"),
    (
        11,
        None,
        "[<<208, 210, 33:size(7)>>, <<3, 67, 79, 31:size(5)>>]",
    ),
];

#[test]
fn gleam_bit_arrays_interpreted() {
    let modules = compile_modules(&[("my/bits", GLEAM_BITS)]);
    assert_eq!(
        interpret(&modules, "my/bits"),
        Ok(echoes("my/bits", GLEAM_BITS_ECHOES))
    );
}

#[test]
fn gleam_bit_arrays_compiled() {
    let modules = compile_modules(&[("my/bits", GLEAM_BITS)]);
    check_compiled(
        "inspect-gleam-bit-arrays",
        &modules,
        "my/bits",
        &echoes("my/bits", GLEAM_BITS_ECHOES),
    );
}

#[test]
fn floats_like_erlang() {
    // What Erlang's `float_to_list(X, [short])` gives.
    let cases = [
        (1.0, "1.0"),
        (-0.0, "-0.0"),
        (0.0, "0.0"),
        (0.1, "0.1"),
        (0.30000000000000004, "0.30000000000000004"),
        (100.0, "100.0"),
        (1000.0, "1.0e3"),
        (123456789.0, "123456789.0"),
        (0.0001, "0.0001"),
        (0.00012, "1.2e-4"),
        (0.003, "0.003"),
        (1.0e-5, "1.0e-5"),
        (2.5e-7, "2.5e-7"),
        (1.0e15, "1.0e15"),
        (1234567890123456.0, "1234567890123456.0"),
        (9007199254740991.0, "9007199254740991.0"),
        (9007199254740992.0, "9.007199254740992e15"),
        (12345678901234568.0, "1.2345678901234568e16"),
        (1.0e20, "1.0e20"),
        (1.5e300, "1.5e300"),
        (5.0e-324, "5.0e-324"),
        (1.7976931348623157e308, "1.7976931348623157e308"),
        (0.0012345678901234567, "0.0012345678901234567"),
        (0.00012345678901234567, "1.2345678901234567e-4"),
        // A tie between two shortest candidates: the even digit.
        (1.0e15 + 0.25, "1000000000000000.2"),
    ];
    for (value, expected) in cases {
        assert_eq!(format_float(value), expected, "{value:?}");
    }
}

// --- NIR -----------------------------------------------------------------

#[test]
fn nir_string_prefixes_inspect_and_echo() {
    // `compile` checks that the printer and the parser agree.
    let module = super::rc::compile(
        r#"
module t
type "t.Tree$type"/1 = Leaf | Node("t.Tree$type"($0), $0, List("t.Tree$type"($0)))
type "t.External$type"/0 =

fn "t.main"() {
  let v0* = "abc"
  let v1* = "ab"
  let v2! = string_starts_with(v0, v1)
  let v3* = string_drop_prefix(v0, v1)
  let v4! = #0
  let v5* = #1(v4, v3, v4)
  let v6* = inspect(v5) as "t.Tree$type"(String)
  let v7* = "header"
  let v8! = echo(v7, v6)
  let v9* = #0(v2, v6)
  return v9
}
"#,
    );
    let mut program = super::rc::program(&[module]);
    assert_eq!(
        program.run("t.main", vec![]),
        Ok(r#"#0(1, "Node(Leaf, \"c\", [])")"#.into())
    );
    assert_eq!(program.stderr(), "header\nNode(Leaf, \"c\", [])\n");
}

#[test]
fn nir_string_drop_prefix_of_another_prefix_is_malformed() {
    let module = super::rc::compile(
        r#"
module t
fn "t.main"() {
  let v0* = "abc"
  let v1* = "x"
  let v2* = string_drop_prefix(v0, v1)
  return v2
}
"#,
    );
    assert!(matches!(
        super::rc::run(&module, "t.main"),
        Err(InterpError::Malformed { .. })
    ));
}

#[test]
fn nir_type_parameters_out_of_scope() {
    let module = super::nir_text::parse(
        r#"
module t
type "t.T$type"/1 = A($0, List($1))

fn "t.main"(v0) {
  let v1* = inspect(v0) as List($0)
  return v1
}
"#,
    );
    assert_eq!(
        validate::module(&module, Phase::BeforeRc),
        Err(vec![
            "type t.T$type constructor A: type parameter $1 with 1 parameters in scope".into(),
            "t.main: inspect: type parameter $0 with 0 parameters in scope".into(),
        ])
    );
}
