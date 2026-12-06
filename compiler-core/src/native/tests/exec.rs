//! Execution tests of the native target: whole Gleam programs, run in the NIR
//! interpreter and as native executables, against the output of the Erlang
//! target.
//!
//! Each directory in `exec/cases/` is a program:
//!
//! - `main.gleam` (the module `main`, whose `main` function is run) and any
//!   other modules, `a/b.gleam` being the module `a/b`. Every case can import
//!   `exec_io` (`exec/support/exec_io.gleam`) to print.
//! - `expected.txt`: the expected stdout, generated from the Erlang target by
//!   `exec/regenerate.sh`.
//! - `panic.txt`, for a program that panics: lines the native stderr must
//!   contain (`error: let assert`, `message: ...`); the exit status must be 1.
//!   Written by hand.
//! - `erlang_differs.txt`, when the Erlang target legitimately behaves
//!   differently: why. `regenerate.sh` skips
//!   the case and `expected.txt` is written by hand.
//!
//! For every case:
//!
//! 1. Every module is type checked, lowered and reference counted (the NIR is
//!    validated before and after `rc`), and `main.main` runs in the NIR
//!    interpreter, which fails on a leak, a use after free or a double free.
//!    Its output and panic must match.
//! 2. If clang 22 is found, every module is compiled to bitcode and linked
//!    with the runtime and `exec/support/exec_ffi.c` at `-O0` and `-O2`; the
//!    executables run with `GLEAM_RT_CHECK_LEAKS=1` and their stdout and exit
//!    status must match. Without clang this step prints `skipped:`, or fails
//!    when `GLEAM_NATIVE_REQUIRE_TOOLS=1`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::sync::OnceLock;

use camino::{Utf8Path, Utf8PathBuf};
use ecow::EcoString;
use gleam_llvm_ir::compile::driver::{Tool, ToolKind};

use crate::analyse::{ModuleAnalyzerConstructor, TargetSupport};
use crate::ast::TypedModule;
use crate::build::{Origin, Target};
use crate::config::PackageConfig;
use crate::line_numbers::LineNumbers;
use crate::metadata::{ModuleDecoder, ModuleEncoder};
use crate::native::interp::{InterpError, Program, Word};
use crate::native::nir::{self, PanicKind};
use crate::native::{ModuleConfig, llvm, module_nir, runtime};
use crate::type_::{PRELUDE_MODULE_NAME, build_prelude};
use crate::uid::UniqueIdGenerator;
use crate::warning::{TypeWarningEmitter, WarningEmitter};

/// Declares a test per case directory, and the list of them.
macro_rules! cases {
    ($($name:ident),* $(,)?) => {
        $(
            #[test]
            fn $name() {
                run_case(stringify!($name));
            }
        )*

        const CASES: &[&str] = &[$(stringify!($name)),*];
    };
}

cases!(
    assert_fails,
    assert_message,
    assignment_values,
    borrowing,
    captures_and_pipes,
    case_guards,
    closures,
    closures_in_patterns,
    constants,
    constructors_as_values,
    deep_recursion,
    deep_structures,
    equality,
    expressions_in_odd_places,
    float_arithmetic,
    float_bit_arrays,
    float_boxing,
    float_fields,
    generics,
    hello,
    imported_types,
    int_arithmetic,
    int_promotion_div,
    int_promotion_mul,
    int_promotion_negate,
    labelled_args,
    let_assert_fails,
    let_assert_message,
    long_lists,
    long_lists_mapped,
    main_returns_float,
    main_returns_value,
    modules,
    negative_zero,
    panic_default,
    panic_in_branch,
    panic_in_closure,
    panic_message,
    pattern_bindings,
    patterns,
    records,
    reference_counting,
    reuse,
    shadowing,
    strings,
    tail_calls,
    todo_default,
    todo_message,
    tuples_blocks_bools,
    unique_arguments,
    use_expressions,
);

pub(super) const ENTRY_MODULE: &str = "main";
pub(super) const EXEC_IO_GLEAM: &str = include_str!("exec/support/exec_io.gleam");
pub(super) const EXEC_FFI_C: &str = include_str!("exec/support/exec_ffi.c");

fn cases_dir() -> Utf8PathBuf {
    Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/native/tests/exec/cases")
}

#[test]
fn every_case_has_a_test() {
    let mut on_disk: Vec<String> = std::fs::read_dir(cases_dir())
        .expect("read cases directory")
        .map(|entry| {
            entry
                .expect("directory entry")
                .file_name()
                .into_string()
                .expect("UTF-8 case name")
        })
        .collect();
    on_disk.sort();
    let mut listed: Vec<&str> = CASES.to_vec();
    listed.sort_unstable();
    assert_eq!(on_disk, listed, "add new cases to `cases!` in exec.rs");
}

// --- Cases -----------------------------------------------------------------

struct Case {
    name: String,
    /// `(module name, source)`, `exec_io` included.
    modules: Vec<(EcoString, String)>,
    stdout: String,
    /// The lines stderr must contain, if the program panics.
    panic: Option<Vec<String>>,
}

impl Case {
    fn load(name: &str) -> Case {
        let dir = cases_dir().join(name);
        let mut modules = vec![("exec_io".into(), EXEC_IO_GLEAM.to_string())];
        gleam_files(&dir, &dir, &mut modules);
        assert!(
            modules.iter().any(|(module, _)| module == ENTRY_MODULE),
            "case {name} has no main.gleam"
        );
        let read = |file: &str| std::fs::read_to_string(dir.join(file)).ok();
        let stdout = read("expected.txt")
            .unwrap_or_else(|| panic!("case {name} has no expected.txt: run regenerate.sh"));
        let panic = read("panic.txt").map(|text| {
            text.lines()
                .filter(|line| !line.trim().is_empty())
                .map(String::from)
                .collect()
        });
        Case {
            name: name.into(),
            modules,
            stdout,
            panic,
        }
    }
}

fn gleam_files(root: &Utf8Path, dir: &Utf8Path, modules: &mut Vec<(EcoString, String)>) {
    let mut entries: Vec<(Utf8PathBuf, bool)> = std::fs::read_dir(dir)
        .expect("read case directory")
        .map(|entry| {
            let entry = entry.expect("directory entry");
            let is_dir = entry.file_type().expect("file type").is_dir();
            let path = Utf8PathBuf::try_from(entry.path()).expect("UTF-8 path");
            (path, is_dir)
        })
        .collect();
    entries.sort();
    for (path, is_dir) in entries {
        if is_dir {
            gleam_files(root, &path, modules);
        } else if path.extension() == Some("gleam") {
            let relative = path
                .strip_prefix(root)
                .expect("inside the case")
                .with_extension("");
            let name = relative.as_str().replace('\\', "/");
            let src = std::fs::read_to_string(&path).expect("read module");
            modules.push((name.into(), src));
        }
    }
}

fn run_case(name: &str) {
    let case = Case::load(name);
    let modules = compile(&case.modules);
    check_interpreter(&case, &modules);
    check_native(&case, &modules);
}

/// A function with thousands of statements: NIR statements nest as deep as
/// the function is long, so every pass over them must cope (regression: the
/// recursive passes overflowed the stack).
#[test]
fn very_long_function() {
    let mut src = String::from("import exec_io\n\npub fn main() -> Nil {\n  let x = 0\n");
    let mut stdout = String::new();
    let mut x = 0;
    for i in 0..6000 {
        x += i;
        src.push_str(&format!("  let x = x + {i}\n"));
        if i % 1000 == 0 {
            src.push_str("  exec_io.println(exec_io.int(x))\n");
            stdout.push_str(&format!("{x}\n"));
        } else {
            // A heap value that is dropped straight away.
            src.push_str("  let _ = [x]\n");
        }
    }
    src.push_str("  Nil\n}\n");
    let case = Case {
        name: "very_long_function".into(),
        modules: vec![
            ("exec_io".into(), EXEC_IO_GLEAM.to_string()),
            (ENTRY_MODULE.into(), src),
        ],
        stdout,
        panic: None,
    };
    let modules = compile(&case.modules);
    check_interpreter(&case, &modules);
    check_native(&case, &modules);
}

// --- Compiling ---------------------------------------------------------------

/// The NIR (after `rc`) of every module of a case. Each module is compiled
/// twice: against the interfaces of the modules it imports as the type checker
/// made them, and as read back from the build cache (in which constants lack
/// some information), and both must give the same NIR.
pub(super) fn compile(sources: &[(EcoString, String)]) -> Vec<nir::Module> {
    let fresh = compile_with(sources, Interfaces::Fresh);
    let cached = compile_with(sources, Interfaces::Cached);
    for (fresh, cached) in fresh.iter().zip(&cached) {
        // Compared as text: the derived `PartialEq` recurses once per
        // statement.
        let (fresh_text, cached_text) = (fresh.to_string(), cached.to_string());
        assert!(
            fresh_text == cached_text,
            "{} lowers differently with cached interfaces:\n{fresh_text}\n\n{cached_text}",
            fresh.name
        );
    }
    fresh
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Interfaces {
    Fresh,
    /// Round-tripped through the cache's encoding.
    Cached,
}

fn compile_with(sources: &[(EcoString, String)], interfaces_kind: Interfaces) -> Vec<nir::Module> {
    let ids = UniqueIdGenerator::new();
    let mut interfaces = im::HashMap::new();
    let _ = interfaces.insert(PRELUDE_MODULE_NAME.into(), build_prelude(&ids));
    let config = PackageConfig {
        name: "exec_case".into(),
        ..Default::default()
    };

    let mut pending: Vec<(EcoString, &str, crate::ast::UntypedModule)> = sources
        .iter()
        .map(|(name, src)| {
            let parsed = crate::parse::parse_module(
                Utf8PathBuf::from(format!("src/{name}.gleam")),
                src,
                &WarningEmitter::null(),
            )
            .unwrap_or_else(|error| panic!("syntax error in {name}: {error:?}"));
            let mut module = parsed.module;
            module.name = name.clone();
            (name.clone(), src.as_str(), module)
        })
        .collect();

    let mut nir = vec![];
    while !pending.is_empty() {
        // The next module whose imports are all analysed.
        let index = pending
            .iter()
            .position(|(_, _, module)| {
                module
                    .dependencies(Target::Native)
                    .iter()
                    .all(|(dependency, _)| interfaces.contains_key(dependency))
            })
            .unwrap_or_else(|| {
                let names: Vec<_> = pending.iter().map(|(name, _, _)| name.clone()).collect();
                panic!("import cycle or unknown import among {names:?}")
            });
        let (name, src, module) = pending.remove(index);
        let path = Utf8PathBuf::from(format!("src/{name}.gleam"));
        let typed: TypedModule = ModuleAnalyzerConstructor::<()> {
            target: Target::Native,
            ids: &ids,
            origin: Origin::Src,
            importable_modules: &interfaces,
            warnings: &TypeWarningEmitter::null(),
            direct_dependencies: &HashMap::new(),
            dev_dependencies: &std::collections::HashSet::new(),
            target_support: TargetSupport::Enforced,
            package_config: &config,
        }
        .infer_module(module, LineNumbers::new(src), path.clone())
        .into_result()
        .unwrap_or_else(|errors| panic!("{name} does not type check: {errors:?}"));

        let line_numbers = LineNumbers::new(src);
        let module_config = ModuleConfig {
            module: &typed,
            line_numbers: &line_numbers,
            path: &path,
            modules: &interfaces,
            root: None,
        };
        nir.push(
            module_nir(&module_config)
                .unwrap_or_else(|error| panic!("{name} does not lower: {error:?}")),
        );
        let interface = match interfaces_kind {
            Interfaces::Fresh => typed.type_info,
            Interfaces::Cached => {
                let bytes = ModuleEncoder::new(&typed.type_info)
                    .encode()
                    .expect("encode module interface");
                ModuleDecoder::new(ids.clone())
                    .read(bytes.as_slice())
                    .expect("decode module interface")
            }
        };
        let _ = interfaces.insert(name, interface);
    }
    nir
}

// --- The interpreter -----------------------------------------------------------

fn check_interpreter(case: &Case, modules: &[nir::Module]) {
    let stdout = Rc::new(RefCell::new(String::new()));
    let mut program = match Program::new(modules) {
        Ok(program) => program,
        Err(error) => panic!("{}: interpreter: {error}", case.name),
    };
    add_externals(&mut program, &stdout);
    let result = program.run(&format!("{ENTRY_MODULE}.main"), vec![]);
    let stdout = stdout.borrow().clone();

    let stderr = match result {
        Ok(_) => None,
        Err(error @ InterpError::Panic { .. }) => Some(interpreter_panic(&error)),
        Err(error) => panic!(
            "{}: interpreter: {error}\nstdout so far:\n{stdout}",
            case.name
        ),
    };
    assert_eq!(
        stdout, case.stdout,
        "{}: interpreter stdout (stderr: {stderr:?})",
        case.name
    );
    match (&case.panic, stderr) {
        (None, None) => {}
        (None, Some(stderr)) => panic!("{}: interpreter panicked:\n{stderr}", case.name),
        (Some(_), None) => panic!("{}: interpreter did not panic", case.name),
        (Some(expected), Some(stderr)) => {
            // The interpreter knows no module:
            // only check the kinds of line it shows.
            for line in expected {
                let key = line.split(':').next().unwrap_or_default();
                let shown = stderr
                    .lines()
                    .any(|actual| actual.split(':').next() == Some(key));
                assert!(
                    !shown || stderr.lines().any(|actual| actual == line),
                    "{}: interpreter stderr lacks {line:?}:\n{stderr}",
                    case.name
                );
            }
        }
    }
}

/// A panic as the runtime prints it, without the module.
fn interpreter_panic(error: &InterpError) -> String {
    match error {
        InterpError::Panic {
            kind,
            message,
            function,
            line,
        } => {
            let (name, default_message) = match kind {
                PanicKind::Panic => ("panic", "`panic` expression evaluated."),
                PanicKind::Todo => (
                    "todo",
                    "`todo` expression evaluated. This code has not yet been implemented.",
                ),
                PanicKind::LetAssert => (
                    "let assert",
                    "Pattern match failed, no pattern matched the value.",
                ),
                PanicKind::Assert => ("assert", "Assertion failed."),
            };
            let message = message.as_deref().unwrap_or(default_message);
            format!("error: {name}\nfunction: {function}\nline: {line}\nmessage: {message}\n")
        }
        _ => unreachable!("not a panic"),
    }
}

/// The externals of `exec_io`, printing to `stdout`. Each takes one
/// argument.
fn add_externals(program: &mut Program, stdout: &Rc<RefCell<String>>) {
    fn argument(args: &[Word]) -> Result<Word, String> {
        match args {
            [arg] => Ok(*arg),
            _ => Err(format!("expected one argument, got {}", args.len())),
        }
    }
    let out = stdout.clone();
    let _ = program
        .external("exec_print", move |heap, args| {
            let text = heap.read_string(argument(args)?);
            out.borrow_mut().push_str(text.map_err(|e| e.to_string())?);
            Ok(Word::NIL)
        })
        .external("exec_int_to_string", |heap, args| {
            let value = heap.read_int(argument(args)?).map_err(|e| e.to_string())?;
            Ok(heap.string(&value.to_string()))
        })
        .external("exec_float_to_string", |heap, args| {
            let value = heap
                .read_float(argument(args)?)
                .map_err(|e| e.to_string())?;
            Ok(heap.string(&format!("{value:.6}")))
        })
        .external("exec_float_exact", |heap, args| {
            let value = heap
                .read_float(argument(args)?)
                .map_err(|e| e.to_string())?;
            Ok(heap.string(&c_scientific(value)))
        })
        .external("exec_identity", |heap, args| {
            let value = argument(args)?;
            heap.dup(value).map_err(|e| e.to_string())?;
            Ok(value)
        });
}

/// `x` like C's `%.16e`: `1.0000000000000001e-01`.
fn c_scientific(x: f64) -> String {
    let rust = format!("{x:.16e}");
    let (mantissa, exponent) = rust.split_once('e').expect("an exponent");
    let exponent: i32 = exponent.parse().expect("an exponent");
    let sign = if exponent < 0 { '-' } else { '+' };
    format!("{mantissa}e{sign}{:02}", exponent.abs())
}

// --- Native executables --------------------------------------------------------

pub(super) fn tools_required() -> bool {
    std::env::var("GLEAM_NATIVE_REQUIRE_TOOLS").is_ok_and(|value| value == "1")
}

/// clang 22 or newer, or `None` (after printing `skipped:`).
pub(super) fn clang() -> Option<&'static Path> {
    static CLANG: OnceLock<Result<PathBuf, String>> = OnceLock::new();
    let found = CLANG.get_or_init(|| match Tool::find(ToolKind::Clang) {
        Ok(tool) => Ok(tool.path().to_path_buf()),
        Err(error) => Err(error.to_string()),
    });
    match found {
        Ok(path) => Some(path),
        Err(error) => {
            assert!(
                !tools_required(),
                "GLEAM_NATIVE_REQUIRE_TOOLS=1 but there is no clang 22: {error}"
            );
            eprintln!("skipped: no clang 22: {error}");
            None
        }
    }
}

/// A fresh directory, removed when dropped.
pub(super) struct TestDir(pub(super) PathBuf);

impl TestDir {
    pub(super) fn new(name: &str) -> TestDir {
        let dir =
            std::env::temp_dir().join(format!("gleam-native-exec-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create test directory");
        TestDir(dir)
    }

    pub(super) fn write(&self, name: &str, contents: impl AsRef<[u8]>) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, contents).expect("write test file");
        path
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn check_native(case: &Case, modules: &[nir::Module]) {
    let Some(clang) = clang() else { return };
    let dir = TestDir::new(&case.name);
    let mut inputs = vec![];
    // With debug info, so every case also checks it is valid (clang drops
    // invalid debug info with a warning).
    let case_dir = cases_dir().join(&case.name);
    for module in modules {
        let file = crate::native::bitcode_file_name(&module.name);
        let source = llvm::SourceFile {
            path: format!("{}.gleam", module.name),
            directory: case_dir.to_string(),
        };
        inputs.push(dir.write(&file, llvm::module(module, Some(&source))));
    }
    // `main` returning a `Float` is called through its `$boxed` wrapper.
    let mut main = crate::native::function_symbol(ENTRY_MODULE, "main");
    let boxed = crate::native::boxed_symbol(&main);
    if modules
        .iter()
        .any(|module| module.functions.iter().any(|f| f.symbol == boxed))
    {
        main = boxed;
    }
    inputs.push(dir.write("entry.bc", llvm::entry(&main, &[])));
    let _ = dir.write("gleam_rt.h", runtime::GLEAM_RT_H);
    inputs.push(dir.write("gleam_rt.c", runtime::GLEAM_RT_C));
    inputs.push(dir.write("exec_ffi.c", EXEC_FFI_C));

    for opt_level in ["-O0", "-O2"] {
        let exe = dir.0.join(format!("program{opt_level}"));
        let output = Command::new(clang)
            .arg(opt_level)
            .arg("-g")
            .arg("-Wno-override-module")
            .args(&inputs)
            .arg("-lm")
            .arg("-pthread")
            .arg("-o")
            .arg(&exe)
            .output()
            .expect("run clang");
        let clang_stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success() && !clang_stderr.contains("debug info"),
            "{}: clang {opt_level} failed or dropped the debug info:\n{clang_stderr}",
            case.name,
        );
        let output = Command::new(&exe)
            .env("GLEAM_RT_CHECK_LEAKS", "1")
            .output()
            .expect("run the program");
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let status = output.status.code();
        let expected_status = if case.panic.is_some() { 1 } else { 0 };
        assert_eq!(
            (status, stdout.as_ref()),
            (Some(expected_status), case.stdout.as_str()),
            "{} at {opt_level}: exit status and stdout, stderr:\n{stderr}",
            case.name
        );
        for line in case.panic.iter().flatten() {
            assert!(
                stderr.lines().any(|actual| actual == line),
                "{} at {opt_level}: stderr lacks {line:?}:\n{stderr}",
                case.name
            );
        }
    }
}
