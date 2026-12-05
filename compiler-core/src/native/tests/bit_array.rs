//! Bit arrays end to end: Gleam programs are type checked for the native
//! target, lowered, reference counted and validated, then run in the NIR
//! interpreter (which checks for leaks and use after free) and, when clang 22
//! is available, compiled with the runtime and run at `-O0` and `-O2` with
//! leak checking.
//!
//! The programs check their results with `assert`, so a run passes when it
//! exits normally. Unless marked as native only, each one was also run with
//! `gleam run --target erlang`, where its asserts hold too. Most cases are the
//! bit array suites of `test/language/test/language_test.gleam`; values are
//! passed through `id` so the segments are built at runtime and not folded
//! at compile time.

use super::llvm::run as run_clang;
use crate::{
    analyse::TargetSupport,
    build::{Origin, Target},
    config::PackageConfig,
    line_numbers::LineNumbers,
    native::{
        Error, ModuleConfig,
        interp::{InterpError, Program},
        lower, module_nir, nir,
    },
    type_::PRELUDE_MODULE_NAME,
    uid::UniqueIdGenerator,
    warning::{TypeWarningEmitter, WarningEmitter},
};
use camino::{Utf8Path, Utf8PathBuf};
use std::collections::HashMap;

/// The NIR (after `rc`, validated) of `src` as the module `my/mod`, and of
/// its `(module, source)` dependencies, type checked for the native target.
fn compile(src: &str, deps: &[(&str, &str)]) -> Result<Vec<nir::Module>, Error> {
    let ids = UniqueIdGenerator::new();
    let mut modules = im::HashMap::new();
    let _ = modules.insert(
        PRELUDE_MODULE_NAME.into(),
        crate::type_::build_prelude(&ids),
    );
    let mut direct_dependencies = HashMap::new();
    let _ = direct_dependencies.insert("thepackage".into(), ());
    let config = PackageConfig {
        name: "thepackage".into(),
        ..Default::default()
    };
    let mut nir_modules = vec![];
    let all = deps.iter().copied().chain(std::iter::once(("my/mod", src)));
    for (name, source) in all {
        let parsed = crate::parse::parse_module(
            Utf8PathBuf::from("test/path"),
            source,
            &WarningEmitter::null(),
        )
        .expect("syntax error");
        let mut ast = parsed.module;
        ast.name = name.into();
        let path = format!("src/{name}.gleam");
        let module = crate::analyse::ModuleAnalyzerConstructor::<()> {
            target: Target::Native,
            ids: &ids,
            origin: Origin::Src,
            importable_modules: &modules,
            warnings: &TypeWarningEmitter::null(),
            direct_dependencies: &direct_dependencies,
            dev_dependencies: &std::collections::HashSet::new(),
            target_support: TargetSupport::NotEnforced,
            package_config: &config,
        }
        .infer_module(ast, LineNumbers::new(source), path.clone().into())
        .expect("should type check");
        let line_numbers = LineNumbers::new(source);
        let nir = module_nir(&ModuleConfig {
            module: &module,
            line_numbers: &line_numbers,
            path: Utf8Path::new(&path),
            modules: &modules,
            root: None,
        })?;
        let _ = modules.insert(name.into(), module.type_info);
        nir_modules.push(nir);
    }
    // The main module first, as the clang runner expects.
    nir_modules.rotate_right(1);
    Ok(nir_modules)
}

/// Runs `my/mod.main` in the interpreter: its rendered result, after checking
/// nothing leaked.
fn interpret(modules: &[nir::Module]) -> Result<String, InterpError> {
    let mut program = Program::new(modules)?;
    let _ = program.external("test_identity", |heap, args| {
        let [value] = args else {
            return Err("test_identity takes one argument".into());
        };
        heap.dup(*value).map_err(|error| error.to_string())?;
        Ok(*value)
    });
    program.run("my/mod.main", vec![])
}

/// Runs `f` on a thread with a large stack: `lower`, `rc` and `validate`
/// recurse once per statement nesting level, and every `let assert` nests the
/// rest of the block, so the long test functions need more than the 2 MiB of
/// a test thread in debug builds.
fn with_large_stack(f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(f)
        .expect("spawn a test thread")
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
}

/// Runs a program that must finish normally in the interpreter and, when
/// clang is available, natively.
fn assert_runs(name: &str, src: &str, deps: &[(&str, &str)]) {
    let name = name.to_string();
    let src = src.to_string();
    let deps: Vec<(String, String)> = deps
        .iter()
        .map(|(name, src)| (name.to_string(), src.to_string()))
        .collect();
    with_large_stack(move || {
        let deps: Vec<(&str, &str)> = deps
            .iter()
            .map(|(name, src)| (name.as_str(), src.as_str()))
            .collect();
        runs(&name, &src, &deps)
    });
}

fn runs(name: &str, src: &str, deps: &[(&str, &str)]) {
    let modules = compile(src, deps).expect("should lower");
    match interpret(&modules) {
        Ok(_) => {}
        Err(error) => panic!("{name} in the interpreter: {error}"),
    }
    let Some(runs) = run_clang(name, &modules) else {
        return;
    };
    for (run, opt_level) in runs.iter().zip(["-O0", "-O2"]) {
        assert_eq!(
            (run.status, run.stdout.as_str()),
            (0, ""),
            "{name} at {opt_level}, stderr:\n{}",
            run.stderr
        );
    }
}

/// Runs a program that must panic with `message`.
#[track_caller]
fn assert_panics(name: &str, src: &str, message: &str) {
    let modules = compile(src, &[]).expect("should lower");
    match interpret(&modules) {
        Err(InterpError::Panic {
            message: Some(actual),
            ..
        }) if actual == message => {}
        other => panic!("{name}: expected a panic with {message:?}, got {other:?}"),
    }
    let Some(runs) = run_clang(name, &modules) else {
        return;
    };
    for (run, opt_level) in runs.iter().zip(["-O0", "-O2"]) {
        assert_eq!(run.status, 1, "{name} at {opt_level}: {}", run.stderr);
        assert!(
            run.stderr.contains(message),
            "{name} at {opt_level}: {}",
            run.stderr
        );
    }
}

/// The NIR of `my/mod` before reference counting.
fn lowered(src: &str) -> nir::Module {
    let ids = UniqueIdGenerator::new();
    let mut modules = im::HashMap::new();
    let _ = modules.insert(
        PRELUDE_MODULE_NAME.into(),
        crate::type_::build_prelude(&ids),
    );
    let parsed =
        crate::parse::parse_module(Utf8PathBuf::from("test/path"), src, &WarningEmitter::null())
            .expect("syntax error");
    let mut ast = parsed.module;
    ast.name = "my/mod".into();
    let config = PackageConfig {
        name: "thepackage".into(),
        ..Default::default()
    };
    let module = crate::analyse::ModuleAnalyzerConstructor::<()> {
        target: Target::Native,
        ids: &ids,
        origin: Origin::Src,
        importable_modules: &modules,
        warnings: &TypeWarningEmitter::null(),
        direct_dependencies: &HashMap::new(),
        dev_dependencies: &std::collections::HashSet::new(),
        target_support: TargetSupport::NotEnforced,
        package_config: &config,
    }
    .infer_module(ast, LineNumbers::new(src), "src/my/mod.gleam".into())
    .expect("should type check");
    let line_numbers = LineNumbers::new(src);
    lower::module(&ModuleConfig {
        module: &module,
        line_numbers: &line_numbers,
        path: Utf8Path::new("src/my/mod.gleam"),
        modules: &modules,
        root: None,
    })
    .expect("should lower")
}

macro_rules! assert_nir {
    ($src:expr $(,)?) => {{
        let nir = lowered($src);
        let output = format!("----- SOURCE CODE\n{}\n\n----- NIR\n{nir}", $src);
        insta::assert_snapshot!(insta::internals::AutoName, output, $src);
    }};
}

const ID: &str = r#"
fn id(x) { x }

@external(erlang, "bits_ffi", "identity")
@external(native, "./ffi.c", "test_identity")
fn codepoint(n: Int) -> UtfCodepoint
"#;

fn program(body: &str) -> String {
    program_with(body, "")
}

/// A program whose `main` runs `body`, with the definitions `rest`.
fn program_with(body: &str, rest: &str) -> String {
    format!("{ID}\npub fn main() {{\n{body}\n  Nil\n}}\n{rest}")
}

// --- Lowering ----------------------------------------------------------------

#[test]
fn lower_literal_bit_array_is_static() {
    assert_nir!(
        r#"
pub fn main() {
  <<1, 2:4, "abc":utf8, 1.5:float-32, <<3>>:bits, -1:size(12)-little>>
}
"#
    );
}

#[test]
fn lower_dynamic_segments() {
    assert_nir!(
        r#"
pub fn main(i: Int, f: Float, s: String, b: BitArray, n: Int) {
  <<1, i:size(n)-unit(2), f:32-float-native, s:utf16-little, b:bits-size(n), b:bits>>
}
"#
    );
}

#[test]
fn lower_float_segment_with_dynamic_size() {
    assert_nir!(
        r#"
pub fn main(f: Float, n: Int) {
  <<f:float-size(n)>>
}
"#
    );
}

#[test]
fn lower_pattern_with_dynamic_size() {
    assert_nir!(
        r#"
pub fn main(bits: BitArray) {
  case bits {
    <<len, payload:bytes-size(len), rest:bits>> -> #(payload, rest)
    <<0x12, _:5, 1.5:float-16, "ok":utf8, _:bytes>> -> #(<<>>, <<>>)
    _ -> #(bits, bits)
  }
}
"#
    );
}

#[test]
fn lower_module_constant() {
    assert_nir!(
        r#"
pub const data = <<1, 2:size(16), "Gleam":utf8, 4.2:float, <<<<1, 2, 3>>:bits, 1024>>:bits>>

pub fn main() {
  data
}
"#
    );
}

#[test]
fn lower_utf8_codepoint_pattern() {
    assert_nir!(
        r#"
pub fn main(bits: BitArray) {
  case bits {
    <<c:utf8_codepoint, 0, rest:bits>> -> #(c, rest)
    <<c:utf8_codepoint>> -> #(c, <<>>)
    _ -> panic
  }
}
"#
    );
}

#[test]
fn lower_codepoint_patterns_with_segments_after() {
    assert_nir!(
        r#"
pub fn main(bits: BitArray) {
  case bits {
    <<a:utf16_codepoint-little, b:utf8_codepoint, len, payload:bytes-size(len), c:utf32_codepoint, rest:bytes>> ->
      #(a, b, payload, c, rest)
    _ -> panic
  }
}
"#
    );
}

// --- Construction ------------------------------------------------------------

#[test]
fn construction() {
    assert_runs(
        "bits-construction",
        &program(
            r#"
  // Strings
  assert <<"Gleam":utf8, "👍":utf8>> == <<"Gleam":utf8, "👍":utf8>>
  assert <<"Gleam":utf8, "👍":utf8>> != <<"👍":utf8>>
  assert <<"abc":utf8>> == <<97, 98, 99>>
  assert <<id("abc"):utf8>> == <<97, 98, 99>>
  assert <<"😀":utf8>> == <<"\u{1F600}":utf8>>
  assert <<id("😀"):utf8, id("!"):utf8>> == <<240, 159, 152, 128, 33>>
  assert <<id(""):utf8>> == <<>>
  // Bit arrays
  assert <<<<1>>:bits, 2>> == <<1, 2>>
  assert <<id(<<1>>):bits, 2>> == <<1, 2>>
  assert <<id(<<1, 2>>):bits, id(<<3:4>>):bits>> == <<1, 2, 3:4>>
  assert <<id(<<1, 2, 3>>):bits-size(16)>> == <<1, 2>>
  assert <<id(<<0xFF, 0xFF>>):bits-size(id(9))>> == <<0xFF, 1:1>>
  // Ints
  assert <<1>> == <<1:int>>
  assert <<id(1)>> == <<1:int>>
  assert <<80_000:16>> == <<56, 128>>
  assert <<id(80_000):16>> == <<56, 128>>
  assert <<-80_000:16>> == <<199, 128>>
  assert <<id(-80_000):16>> == <<199, 128>>
  assert <<-1:64>> == <<255, 255, 255, 255, 255, 255, 255, 255>>
  assert <<id(-1):64>> == <<255, 255, 255, 255, 255, 255, 255, 255>>
  assert <<-489_391_639_457_909_760:56>> == <<53, 84, 229, 150, 16, 180, 0>>
  assert <<id(-489_391_639_457_909_760):56>> == <<53, 84, 229, 150, 16, 180, 0>>
  assert <<id(-1):100>>
    == <<255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 15:4>>
  assert <<id(5):100-little>> == <<5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0:4>>
  assert <<id(1):16-native>> == <<1, 0>>
  assert <<id(0x123):12-little>> == <<0x23, 1:4>>
  // Floats
  assert <<0, 0>> == <<0.0:float-16>>
  assert <<0x00, 0xbc>> == <<-1.0:float-16-little>>
  assert <<0x00, 0xbc>> == <<id(-1.0):float-16-little>>
  assert <<0xf0, 0x3c>> == <<1.234375:float-16-little>>
  assert <<0xf0, 0x3c>> == <<id(1.234375):float-16-little>>
  assert <<0xfb, 0xff>> == <<id(-65_504.0):float-16>>
  assert <<60, 0>> == <<1.0:float-16>>
  assert <<60, 0>> == <<id(1.0):float-16>>
  assert <<124, 0>> == <<id(100_000.0):float-16>>
  assert <<124, 0>> == <<id(65_520.0):float-16>>
  assert <<0x2E, 0x66>> == <<id(0.1):float-16>>
  assert <<0, 1>> == <<id(5.960464477539063e-8):float-16>>
  assert <<63, 240, 0, 0, 0, 0, 0, 0>> == <<1.0:float>>
  assert <<63, 240, 0, 0, 0, 0, 0, 0>> == <<id(1.0):float>>
  assert <<63, 128, 0, 0>> == <<id(1.0):float-32>>
  assert <<63, 140, 204, 205>> == <<id(1.1):float-32>>
  assert <<0, 0, 0, 0, 0, 0, 240, 63>> == <<id(1.0):float-64-little>>
  assert <<63, 240, 0, 0, 0, 0, 0, 0>> == <<id(1.0):float-64-big>>
  assert <<id(1.5):float-size(id(32))>> == <<63, 192, 0, 0>>
  // Codepoints
  assert <<codepoint(127_757):utf16_codepoint>> == <<216, 60, 223, 13>>
  assert <<codepoint(127_757):utf16_codepoint-little>> == <<60, 216, 13, 223>>
  assert <<codepoint(127_757):utf32_codepoint>> == <<0, 1, 243, 13>>
  assert <<codepoint(127_757):utf32_codepoint-little>> == <<13, 243, 1, 0>>
  assert <<codepoint(0x1F600):utf8_codepoint>> == <<"😀":utf8>>
  assert <<codepoint(0x41):utf8_codepoint, codepoint(0xE9):utf8_codepoint>>
    == <<"Aé":utf8>>
  assert <<codepoint(0x20AC):utf16_codepoint>> == <<0x20, 0xAC>>
  // UTF-16 and UTF-32 literals
  assert <<"Hello, 🌍!":utf16>>
    == <<0, 72, 0, 101, 0, 108, 0, 108, 0, 111, 0, 44, 0, 32, 216, 60, 223, 13, 0, 33>>
  assert <<"Hello, 🌍!":utf32-little>>
    == <<
      72, 0, 0, 0, 101, 0, 0, 0, 108, 0, 0, 0, 108, 0, 0, 0, 111, 0, 0, 0, 44, 0, 0,
      0, 32, 0, 0, 0, 13, 243, 1, 0, 33, 0, 0, 0,
    >>
"#,
        ),
        &[],
    );
}

#[test]
fn sized_construction() {
    assert_runs(
        "bits-sized",
        &program(
            r#"
  assert <<257:size(8)>> == <<1>>
  let i = 257
  assert <<i:size(8)>> == <<1>>
  assert <<257:size(16)>> == <<1, 1>>
  assert <<i:size(16)>> == <<1, 1>>
  assert <<257:size(24)>> == <<0, 1, 1>>
  assert <<i:size(24)>> == <<0, 1, 1>>
  assert <<4_294_967_297:size(40)>> == <<1, 0, 0, 0, 1>>
  let i = 4_294_967_297
  assert <<i:size(40)>> == <<1, 0, 0, 0, 1>>
  assert <<100_000:24-little>> == <<160, 134, 1>>
  let i = 100_000
  assert <<i:24-little>> == <<160, 134, 1>>
  assert <<-1:32-big>> == <<255, 255, 255, 255>>
  let i = -1
  assert <<i:32-big>> == <<255, 255, 255, 255>>
  assert <<100_000_000_000:32-little>> == <<0, 232, 118, 72>>
  let i = 100_000_000_000
  assert <<i:32-little>> == <<0, 232, 118, 72>>
  assert <<>> == <<256:size(-1)>>
  let i = 256
  assert <<i:size(-1)>> == <<>>
  assert <<i:size(id(-5))>> == <<>>
  assert <<9_007_199_254_740_991:size(64)>> == <<0, 31, 255, 255, 255, 255, 255, 255>>
  let i = 9_007_199_254_740_991
  assert <<i:size(64)>> == <<0, 31, 255, 255, 255, 255, 255, 255>>
  assert <<i:size(4)-unit(16)>> == <<0, 31, 255, 255, 255, 255, 255, 255>>
  let size = 5
  assert <<405:size(size)-unit(2)>> == <<101, 1:2>>
"#,
        ),
        &[],
    );
}

#[test]
fn unaligned_construction() {
    assert_runs(
        "bits-unaligned",
        &program(
            r#"
  assert <<0xFF:6, 0:2>> == <<0xFC>>
  assert <<id(0xFF):6, id(0):2>> == <<0xFC>>
  assert <<0xFF:6, 0:3, 0x75:9>> == <<252, 29, 1:2>>
  assert <<id(0xFF):6, id(0):3, id(0x75):9>> == <<252, 29, 1:2>>
  assert <<-1:55, 44:11-little, 0x75:9-big>>
    == <<255, 255, 255, 255, 255, 255, 254, 88, 14, 5:3>>
  assert <<id(-1):55, id(44):11-little, id(0x75):9-big>>
    == <<255, 255, 255, 255, 255, 255, 254, 88, 14, 5:3>>
  assert <<0:1, 2:2, 2:3, 1:1>> == <<0b0100101:7>>
  assert <<id(0):1, id(2):2, id(2):3, id(1):1>> == <<0b0100101:7>>
  assert <<-100:6, -10:32-little, -10:32-big, -100:48-big, -100:48-little>>
    == <<
      115, 219, 255, 255, 255, 255, 255, 255, 219, 255, 255, 255, 255, 254, 114,
      115, 255, 255, 255, 255, 63:6,
    >>
  assert <<
      id(-100):6,
      id(-10):32-little,
      id(-10):32-big,
      id(-100):48-big,
      id(-100):48-little,
    >>
    == <<
      115, 219, 255, 255, 255, 255, 255, 255, 219, 255, 255, 255, 255, 254, 114,
      115, 255, 255, 255, 255, 63:6,
    >>
  assert <<2:3, 2.9283123:float-little, -1.375e5:32-float-big>>
    == <<91, 153, 120, 255, 229, 205, 160, 232, 25, 0, 200, 224, 0:3>>
  assert <<id(2):3, id(2.9283123):float-little, id(-1.375e5):32-float-big>>
    == <<91, 153, 120, 255, 229, 205, 160, 232, 25, 0, 200, 224, 0:3>>
  assert <<
      7:6,
      <<1:3>>:bits,
      <<1, 2, 3>>:bits,
      1:1,
      <<-1124.789e4:float-little>>:bits,
    >>
    == <<28, 128, 129, 1, 192, 0, 0, 16, 8, 157, 25, 112, 1:2>>
  assert <<
      id(7):6,
      id(<<1:3>>):bits,
      id(<<1, 2, 3>>):bits,
      id(1):1,
      id(<<-1124.789e4:float-little>>):bits,
    >>
    == <<28, 128, 129, 1, 192, 0, 0, 16, 8, 157, 25, 112, 1:2>>
  assert <<9_444_732_965_739_289_353_650_176:75>>
    == <<255, 255, 255, 255, 255, 248, 0, 0, 0, 0:size(3)>>
  assert <<0b100101:6>> == <<<<0b10010100>>:bits-6>>
  assert <<0b100101:6>> == <<id(<<0b10010100>>):bits-6>>
  assert <<0xE7>> == <<<<0xEC>>:bits-4, 7:4>>
  assert <<0xE7>> == <<id(<<0xEC>>):bits-4, id(7):4>>
  let three = 3
  let two = 2
  assert <<0b11001:5>> == <<<<0b11011100>>:bits-size(three), 1:size(two)>>
  assert <<id("a"):utf8, id(1):3, id("b"):utf8, codepoint(0x1F600):utf8_codepoint>>
    == <<"a":utf8, 1:3, "b":utf8, "😀":utf8>>
  assert <<id(1):3, id(1.5):float-16, codepoint(0x20AC):utf16_codepoint-little>>
    == <<1:3, 1.5:float-16, 0xAC, 0x20>>
"#,
        ),
        &[],
    );
}

/// `<<s:utf16>>` and `<<s:utf32>>` with a `String` variable encode it, like
/// literals and the JavaScript target. (The Erlang target writes its UTF-8
/// bytes instead.) Native only.
#[test]
fn utf16_and_utf32_string_variables() {
    assert_runs(
        "bits-utf16-variables",
        &program(
            r#"
  let s = id("Hello, 🌍!")
  assert <<s:utf16>> == <<"Hello, 🌍!":utf16>>
  assert <<s:utf16-little>> == <<"Hello, 🌍!":utf16-little>>
  assert <<s:utf32>> == <<"Hello, 🌍!":utf32>>
  assert <<s:utf32-little>> == <<"Hello, 🌍!":utf32-little>>
  assert <<1:1, s:utf16, 1:1>> == <<1:1, "Hello, 🌍!":utf16, 1:1>>
"#,
        ),
        &[],
    );
}

#[test]
fn invalid_float_size_panics() {
    assert_panics(
        "bits-float-size",
        &program("  let _ = <<id(1.0):float-size(id(12))>>"),
        "Float segments must be 16, 32 or 64 bits",
    );
}

#[test]
fn short_bits_segment_panics() {
    assert_panics(
        "bits-short",
        &program("  let _ = <<id(<<1, 2>>):bits-size(17)>>"),
        "Bit array segment is shorter than its size",
    );
}

/// `Int` segments of `Int`s outside the fixnum range, with dynamic sizes and
/// values, and sizes outside it.
#[test]
fn big_int_segments() {
    assert_runs(
        "bits-big-ints",
        &program(
            r#"  let big = id(100_000_000_000_000_000_000)
  assert <<big:size(id(72))>> == <<100_000_000_000_000_000_000:72>>
  assert <<100_000_000_000_000_000_000:size(id(72))>> == <<100_000_000_000_000_000_000:72>>
  assert <<{ 0 - big }:size(id(80))-little>> == <<-100_000_000_000_000_000_000:80-little>>
  assert <<big:8, { big + 1 }:8>> == <<0, 1>>
  assert <<1:size(id(-100_000_000_000_000_000_000))>> == <<>>
  let assert <<x:72>> = <<big:72>>
  assert x == big
  let assert <<y:72-signed-little>> = <<{ 0 - big }:72-little>>
  assert y == 0 - big
  let assert <<100_000_000_000_000_000_000:72, rest:bits>> = <<big:72, 5>>
  assert rest == <<5>>
  let huge = id(100_000_000_000_000_000_000)
  let negative = id(-100_000_000_000_000_000_000)
  assert case <<1, 2>> {
    <<_:size(huge), _:bits>> -> False
    _ -> True
  }
  assert case <<1, 2>> {
    <<_:size(negative), _:bits>> -> False
    _ -> True
  }"#,
        ),
        &[],
    );
}

/// Native only: Erlang raises a `badarg` or `system_limit` error.
#[test]
fn huge_segment_size_panics() {
    assert_panics(
        "bits-huge-size",
        &program("  let _ = <<1:size(id(100_000_000_000_000_000_000))>>"),
        "Bit array segment size is too large",
    );
}

// --- Patterns ----------------------------------------------------------------

const IMPORTABLE: &str = r#"
pub const data = <<
  0x1,
  2,
  2:size(16),
  0x4:size(32),
  "Gleam":utf8,
  4.2:float,
  <<<<1, 2, 3>>:bits, "Gleam":utf8, 1024>>:bits,
>>

pub fn get_bit_array() {
  <<
    0x1,
    2,
    2:size(16),
    0x4:size(32),
    "Gleam":utf8,
    4.2:float,
    <<<<1, 2, 3>>:bits, "Gleam":utf8, 1024>>:bits,
  >>
}
"#;

#[test]
fn bit_array_match() {
    assert_runs(
        "bits-match",
        &format!(
            "import importable\n{}",
            program(
                r#"
  let assert <<1, x>> = id(<<1, 2>>)
  assert x == 2
  let assert <<a:8>> = id(<<1>>)
  assert a == 1
  let assert <<a:16, b:8>> = id(<<1, 2, 3>>)
  assert #(a, b) == #(258, 3)
  let assert <<a:int-32-little-signed, b:signed-big-24>> =
    id(<<255, 255, 255, 255, 255, 216, 240>>)
  assert #(a, b) == #(-1, -10_000)
  let assert <<a:16-unsigned, b:40-signed-little>> =
    id(<<255, 255, 255, 255, 240, 216, 255>>)
  assert #(a, b) == #(65_535, -655_294_465)
  let assert <<a:64-signed>> = id(<<255, 255, 255, 255, 255, 255, 255, 255>>)
  assert a == -1
  let assert <<a:56-big-unsigned>> = id(<<0x00, 0xaa, 255, 255, 255, 255, 255>>)
  assert a == 0xaaffffffffff
  let assert <<a:56-little-unsigned>> = id(<<255, 255, 255, 255, 255, 0xaa, 0x00>>)
  assert a == 0xaaffffffffff
  let assert <<a:float, b:int>> = id(<<63, 240, 0, 0, 0, 0, 0, 0, 1>>)
  assert #(a, b) == #(1.0, 1)
  let assert <<a:float>> = id(<<1.23:float>>)
  assert a == 1.23
  let assert <<a:float-32>> = id(<<63, 176, 0, 0>>)
  assert a == 1.375
  let assert <<a:64-float-little>> = id(<<61, 10, 215, 163, 112, 61, 18, 64>>)
  assert a == 4.56
  let assert <<a:float-16>> = id(<<0, 0>>)
  assert a == 0.0
  let assert <<a:float-16>> = id(<<0x3C, 0xF0>>)
  assert a == 1.234375
  let assert <<a:float-16-little>> = id(<<0xFF, 0xFB>>)
  assert a == -65_504.0
  let assert <<_, rest:bytes>> = id(<<1>>)
  assert rest == <<>>
  let assert <<_, rest:bytes>> = id(<<1, 2, 3>>)
  assert rest == <<2, 3>>
  let assert <<x:2-bytes, _:bytes>> = id(<<1, 2, 3>>)
  assert x == <<1, 2>>
  assert importable.get_bit_array()
    == <<
      0x1,
      2,
      2:size(16),
      0x4:size(32),
      "Gleam":utf8,
      4.2:float,
      <<<<1, 2, 3>>:bits, "Gleam":utf8, 1024>>:bits,
    >>
  assert importable.data == importable.get_bit_array()
  assert <<71, 108, 101, 97, 109>> == <<"Gleam":utf8>>
  let assert <<i:40-signed, _:bits>> = id(<<231, 255, 255, 255, 254, 123>>)
  assert i == -103_079_215_106
  let assert <<_, i:40-signed, _:bits>> = id(<<142, 231, 255, 255, 253, 123, 17>>)
  assert i == -103_079_215_749
  let assert <<a, b:size(a), c:size(b)>> = id(<<2, 3:2, 7:3>>)
  assert a + b + c == 12
  // Assignment patterns
  let assert <<10 as a, _>> = id(<<10, 20>>)
  assert a == 10
  let assert <<3.14 as pi:float>> = id(<<3.14>>)
  assert pi == 3.14
  let assert <<"Hello" as h:utf8, ", world!">> = id(<<"Hello, world!">>)
  assert h == "Hello"
  // Literal segments
  assert case id(<<0x20, "😀👍":utf8, 0x20>>) {
    <<" ":utf8, "😀👍":utf8, 0x20>> -> True
    _ -> False
  }
  assert case id(<<1.1:float-32>>) {
    <<1.1:float-32>> -> False
    <<_:float-32>> -> True
    _ -> False
  }
  assert case id(<<255>>) {
    <<-1:8>> -> False
    <<-1:8-signed>> -> True
    _ -> False
  }
  assert case id(<<"Hello, world":utf16>>) {
    <<"Hello, world":utf16>> -> True
    _ -> False
  }
  assert case id(<<"Hello, 🌍!":utf32-little>>) {
    <<"Hello, 🌍!":utf32>> -> False
    <<"Hello, 🌍!":utf32-little>> -> True
    _ -> False
  }
  let assert <<a:16-native>> = id(<<1, 0>>)
  assert a == 1
  let assert <<1:16-native>> = id(<<1, 0>>)
  let size = 0
  assert case id(<<>>) {
    <<_:bytes-size(size), _:bytes>> -> True
    _ -> False
  }
  // Bit arrays inside other patterns, and several subjects.
  let assert #(<<a>>, [<<b:4, _:4>>, ..]) = #(id(<<1>>), [id(<<0xF0>>)])
  assert #(a, b) == #(1, 15)
  let result = case id(<<1, 2>>), id(<<3:4>>) {
    <<1, x>>, <<y:4>> -> x + y
    _, _ -> 0
  }
  assert result == 5
  let result = case id(Ok(<<7, "end":utf8>>)) {
    Ok(<<n, "end":utf8>>) -> n
    Ok(_) -> 0
    Error(_) -> -1
  }
  assert result == 7
"#,
            )
        ),
        &[("importable", IMPORTABLE)],
    );
}

#[test]
fn unaligned_patterns() {
    assert_runs(
        "bits-unaligned-patterns",
        &program(
            r#"
  let assert <<a:4, b:4, c:3, d:4, e:1>> = id(<<0xAB, 0b11010101>>)
  assert #(a, b, c, d, e) == #(0xA, 0xB, 0b110, 0b1010, 0b1)
  let assert <<a:12, b:4>> = id(<<0xB6, 0xE3>>)
  assert #(a, b) == #(0xB6E, 0x03)
  let assert <<a:4, b:12>> = id(<<0xB6, 0xE3>>)
  assert #(a, b) == #(0x0B, 0x6E3)
  let assert <<a:12-little, b:4>> = id(<<0xB6, 0xE3>>)
  assert #(a, b) == #(0xEB6, 0x03)
  let assert <<a:4, b:12-little>> = id(<<0xB6, 0xE3>>)
  assert #(a, b) == #(0x0B, 0x36E)
  let assert <<a:5, b:11>> = id(<<0xB6, 0xE3>>)
  assert #(a, b) == #(22, 1763)
  let assert <<_:8, a:17>> = id(<<0xFF, 0xB6, 0xE3, 1:1>>)
  assert a == 93_639
  let assert <<a:17, _:bits>> = id(<<0xA6, 0xE3, 6:3>>)
  assert a == 85_447
  let assert <<a:7-signed, _:bits>> = id(<<0b10011010>>)
  assert a == -51
  let assert <<_:5, a:13-big, _:bits>> = id(<<0xA5, 0x6C, 0xAA>>)
  assert a == 5554
  let assert <<_:5, a:13-little-signed, _:bits>> = id(<<0xA5, 0x6C, 0xAA>>)
  assert a == -3411
  let assert <<_:3, a:8-big-signed, _:bits>> = id(<<253, 94>>)
  assert a == -22
  let assert <<_:3, a:12-big-unsigned, _:bits>> = id(<<233, 164>>)
  assert a == 1234
  let assert <<_:3, a:12-little, _:bits>> = id(<<250, 72>>)
  assert a == 1234
  let assert <<_:7, a:22, _:bits>> = id(<<250, 72, 223, 189>>)
  assert a == 596_983
  let assert <<_:1, a:23, _:bits>> = id(<<146, 192, 70, 25, 1:1>>)
  assert a == 1_228_870
  let assert <<_:1, a:32>> = id(<<217, 150, 209, 191, 0:1>>)
  assert a == 3_006_112_638
  let assert <<_:1, a:32-signed>> = id(<<146, 192, 70, 25, 1:1>>)
  assert a == 629_181_491
  let assert <<_:1, a:32-little-unsigned>> = id(<<251, 24, 47, 227, 1:1>>)
  assert a == 3_344_904_438
  let assert <<a:33-little-unsigned>> = id(<<240, 102, 91, 101, 1:1>>)
  assert a == 5_995_456_240
  let assert <<a:40-big-signed, _:8>> = id(<<231, 255, 255, 255, 254, 123>>)
  assert a == -103_079_215_106
  let assert <<_:1, a:54-big-unsigned, _:bits>> =
    id(<<0, 231, 255, 255, 253, 123, 17>>)
  assert a == 127_543_348_739_464
  let assert <<_:8, a:54-little-signed, _:bits>> =
    id(<<142, 231, 255, 255, 253, 123, 17, 139>>)
  assert a == -8_425_025_061_257_241
  let assert <<_:7, a:55-little-signed, _:bits>> =
    id(<<142, 231, 255, 255, 253, 123, 17, 139>>)
  assert a == -8_293_899_692_933_261
  let assert <<_:8, a:40-big-signed, _:8>> =
    id(<<142, 231, 255, 255, 253, 123, 17>>)
  assert a == -103_079_215_749
  let assert <<_:14, a:71-little-signed, _:bits>> =
    id(<<250, 72, 223, 189, 41, 97, 165, 0, 0, 0, 0, 177>>)
  assert a == 70_821_197_049_655
  let assert <<_:11, a:float-32, _:bits>> = id(<<112, 152, 127, 244, 0, 7, 0:2>>)
  assert a == -511.25
  let assert <<_:7, a:float-little, _:bits>> =
    id(<<8, 0, 0, 0, 1, 129, 39, 103, 129, 127:7>>)
  assert a == -5011.75
  let assert <<a:bits-7, b:bits-3>> = id(<<0b11001011, 0b01:2>>)
  assert #(a, b) == #(<<0b1100101:7>>, <<0b101:3>>)
  let assert <<a:bits-16, b:bits-13, c:bits-11, d:bits-24>> =
    id(<<0x47, 0x9A, 0x25, 0x0C, 0xDA, 0xF1, 0xEE, 0x31>>)
  assert #(a, b, c, d)
    == #(<<71, 154>>, <<37, 1:5>>, <<155, 2:3>>, <<0xF1, 0xEE, 0x31>>)
  let assert <<a:bits-3, b:bytes-2, c:bytes>> =
    id(<<0b110:3, 0x12, 0xAB, 0x95, 0xFE>>)
  assert #(a, b, c) == #(<<0b110:3>>, <<0x12, 0xAB>>, <<0x95, 0xFE>>)
  assert case id(<<0x12, 0xAB, 0x95, 0xFE>>) {
    <<0x34, _:5, _:bytes>> -> False
    _ -> True
  }
  assert case id(<<1:3, "abc":utf8, 1.5:float-16, 0x123:12-little>>) {
    <<1:3, "abc":utf8, 1.5:float-16, 0x123:12-little>> -> True
    _ -> False
  }
"#,
        ),
        &[],
    );
}

#[test]
fn dynamic_size_patterns() {
    assert_runs(
        "bits-dynamic-size",
        &program_with(
            r#"
  let size = 8
  let assert <<value:size(size)>> = id(<<42>>)
  assert value == 42
  let size = 3
  let other_size = 5
  let third_size = 8
  let assert <<value:size(size), second:size(other_size), last:size(third_size)>> =
    id(<<5:3, 8:5, 128>>)
  assert #(value, second, last) == #(5, 8, 128)
  let size = 2
  let assert <<first_bytes:bytes-size(size), _rest:bytes>> = id(<<1, 2, 3, 4>>)
  assert first_bytes == <<1, 2>>
  let size = 6
  let assert <<bits:bits-size(size), _rest:bits>> = id(<<0b10010100, 6, 2938>>)
  assert bits == <<0b100101:6>>
  let size = 7
  let assert <<123:size(size)>> = id(<<123:7>>)
  let size = 4
  let size = size + 2
  let assert <<value:size(size)>> = id(<<61:6>>)
  assert value == 61
  let assert <<len, payload:bits-size(len * 8 - 4)>> = id(<<4, 1, 2, 3, 4:4>>)
  assert payload == <<1, 2, 3, 4:4>>
  let assert <<len, payload:bytes-size(len / 8 + 2)>> = id(<<32, 1, 2, 3, 4, 5, 6>>)
  assert payload == <<1, 2, 3, 4, 5, 6>>
  let additional = 5
  let assert <<len, payload:bits-size(len + additional * 8)>> =
    id(<<8, 1, 2, 3, 4, 5, 6>>)
  assert payload == <<1, 2, 3, 4, 5, 6>>
  let assert <<len, payload:bits-size({ len + 1 } * 8)>> = id(<<3, 1, 2, 3, 4>>)
  assert payload == <<1, 2, 3, 4>>
  assert case id(<<1, 2, 3, 4>>) {
    <<a, b:size(a - 100_000), _c:size(b)>> -> False
    _ -> True
  }
  let result = case id(<<3, 1, 2, 3, 9>>) {
    <<0, _:bits>> -> 0
    <<len, payload:bytes-size(len), rest:bits>> if rest == <<9>> ->
      len + count(payload)
    _ -> -1
  }
  assert result == 6
  let result = case id(<<2, 1:1, 0:1, 1:1>>) {
    <<n, x:size(n), y:1>> | <<_, y:1, n:1, x:size(n)>> -> #(n, x, y)
    _ -> #(0, 0, 0)
  }
  assert result == #(2, 2, 1)
  let assert <<n, a:size(n)-unit(4), b:float-size(n)-unit(16)>> =
    id(<<2, 0xAB, 1.5:float-32>>)
  assert #(n, a, b) == #(2, 0xAB, 1.5)
  assert case id(<<12, 0, 0:4>>) {
    <<n, _:float-size(n)>> -> False
    _ -> True
  }
"#,
            r#"
fn count(bits: BitArray) -> Int {
  case bits {
    <<_, rest:bytes>> -> 1 + count(rest)
    _ -> 0
  }
}
"#,
        ),
        &[],
    );
}

#[test]
fn non_finite_floats_do_not_match() {
    assert_runs(
        "bits-non-finite",
        &program(
            r#"
  assert case id(<<0x7C00:16>>) {
    <<_:float-16>> -> False
    _ -> True
  }
  assert case id(<<0x7E00:16>>) {
    <<_:float-16>> -> False
    _ -> True
  }
  assert case id(<<0x7F800000:32>>) {
    <<_:float-32>> -> False
    _ -> True
  }
  assert case id(<<0x7FF8000000000000:64>>) {
    <<_:float>> -> False
    _ -> True
  }
  assert case id(<<1:16>>) {
    <<x:float-16>> -> x == 5.960464477539063e-8
    _ -> False
  }
"#,
        ),
        &[],
    );
}

#[test]
fn codepoint_patterns() {
    assert_runs(
        "bits-codepoints",
        &program_with(
            r#"
  // UTF-8, 1 to 4 bytes
  assert utf8(id(<<"a":utf8>>)) == Ok(#(codepoint(0x61), <<>>))
  assert utf8(id(<<"é":utf8, 1>>)) == Ok(#(codepoint(0xE9), <<1>>))
  assert utf8(id(<<"€":utf8>>)) == Ok(#(codepoint(0x20AC), <<>>))
  assert utf8(id(<<"🌍":utf8, "x":utf8>>)) == Ok(#(codepoint(127_757), <<"x">>))
  assert utf8(id(<<0x7F, 0xFF>>)) == Ok(#(codepoint(0x7F), <<0xFF>>))
  assert utf8(id(<<0xF4, 0x8F, 0xBF, 0xBF>>)) == Ok(#(codepoint(0x10FFFF), <<>>))
  assert utf8(id(<<0xED, 0x9F, 0xBF>>)) == Ok(#(codepoint(0xD7FF), <<>>))
  // Invalid UTF-8: overlong, surrogates, above U+10FFFF, continuation bytes,
  // truncated
  assert utf8(id(<<0xC0, 0x80>>)) == Error(Nil)
  assert utf8(id(<<0xC1, 0xBF>>)) == Error(Nil)
  assert utf8(id(<<0xE0, 0x80, 0x80>>)) == Error(Nil)
  assert utf8(id(<<0xF0, 0x80, 0x80, 0x80>>)) == Error(Nil)
  assert utf8(id(<<0xED, 0xA0, 0x80>>)) == Error(Nil)
  assert utf8(id(<<0xF4, 0x90, 0x80, 0x80>>)) == Error(Nil)
  assert utf8(id(<<0xF5, 0x80, 0x80, 0x80>>)) == Error(Nil)
  assert utf8(id(<<0x80>>)) == Error(Nil)
  assert utf8(id(<<0xC3, 0x41>>)) == Error(Nil)
  assert utf8(id(<<0xE2, 0x82>>)) == Error(Nil)
  assert utf8(id(<<0xE2, 0x82, 0x2C:7>>)) == Error(Nil)
  assert utf8(id(<<>>)) == Error(Nil)
  assert utf8(id(<<0x41:7>>)) == Error(Nil)
  // Unaligned
  let assert <<_:3, c:utf8_codepoint, rest:bits>> = id(<<1:3, "€":utf8, 5:5>>)
  assert c == codepoint(0x20AC)
  assert rest == <<5:5>>

  // UTF-16
  assert utf16(id(<<"🌍":utf16>>)) == Ok(#(codepoint(127_757), <<>>))
  assert utf16(id(<<"a":utf16, 1>>)) == Ok(#(codepoint(0x61), <<1>>))
  assert utf16(id(<<0xFF, 0xFF>>)) == Ok(#(codepoint(0xFFFF), <<>>))
  assert utf16_little(id(<<"🌍":utf16-little, 7>>))
    == Ok(#(codepoint(127_757), <<7>>))
  assert utf16_little(id(<<"a":utf16-little>>)) == Ok(#(codepoint(0x61), <<>>))
  // Read with the other endianness, the first unit is a codepoint on its own
  assert utf16_little(id(<<"🌍":utf16>>))
    == Ok(#(codepoint(0x3CD8), <<0xDF, 0x0D>>))
  // Unpaired surrogates, truncated
  assert utf16(id(<<0xD8, 0x3C>>)) == Error(Nil)
  assert utf16(id(<<0xD8, 0x3C, 0xDF>>)) == Error(Nil)
  assert utf16(id(<<0xDF, 0x0D, 0x00, 0x41>>)) == Error(Nil)
  assert utf16(id(<<0xD8, 0x3C, 0x00, 0x41>>)) == Error(Nil)
  assert utf16_little(id(<<0x3C, 0xD8, 0x3C, 0xD8>>)) == Error(Nil)
  assert utf16(id(<<0x41>>)) == Error(Nil)

  // UTF-32
  assert utf32(id(<<"🌍":utf32>>)) == Ok(#(codepoint(127_757), <<>>))
  assert utf32(id(<<0x10FFFF:32, 3>>)) == Ok(#(codepoint(0x10FFFF), <<3>>))
  assert utf32_little(id(<<"🌍":utf32-little, 2:2>>))
    == Ok(#(codepoint(127_757), <<2:2>>))
  assert utf32(id(<<0x110000:32>>)) == Error(Nil)
  assert utf32(id(<<0xD800:32>>)) == Error(Nil)
  assert utf32(id(<<0xDFFF:32>>)) == Error(Nil)
  assert utf32(id(<<0:24>>)) == Error(Nil)
  assert utf32_little(id(<<0x110000:32-little>>)) == Error(Nil)

  // The language tests
  let assert <<cp:utf16_codepoint-little>> = id(<<"🌍":utf16-little>>)
  assert cp == codepoint(127_757)
  let assert <<cp:utf32_codepoint-little>> = id(<<"🌍":utf32-little>>)
  assert cp == codepoint(127_757)

  // Segments after codepoints
  assert mixed(id(<<"é":utf8, "🌍":utf16, 2, 7, 8, "€":utf32-little, 1.5:float-32, 9>>))
    == Ok(#(
      codepoint(0xE9),
      codepoint(127_757),
      <<7, 8>>,
      codepoint(0x20AC),
      <<9>>,
    ))
  assert mixed(id(<<"é":utf8, "🌍":utf16, 2, 7, 8, "€":utf32-little, 1.5:float-32>>))
    == Ok(#(codepoint(0xE9), codepoint(127_757), <<7, 8>>, codepoint(0x20AC), <<>>))
  assert mixed(id(<<"é":utf8, "🌍":utf16, 3, 7, 8, "€":utf32-little, 1.5:float-32>>))
    == Error(Nil)
  assert mixed(id(<<"é":utf8, 0xD8, 0x3C, 2, 7, 8, "€":utf32-little, 1.5:float-32>>))
    == Error(Nil)

  // Several clauses
  assert classify(id(<<"ab":utf8, 1>>)) == 1
  assert classify(id(<<"€":utf8>>)) == 2
  assert classify(id(<<"€":utf8, 0>>)) == 3
  assert classify(id(<<"a€":utf8, 1, 2>>)) == 6
  assert classify(id(<<"a€":utf8, 1:4>>)) == 0
  assert classify(id(<<0xFF, 0xFF>>)) == 5
  assert classify(id(<<0xFF, 0xFF, 0xFF>>)) == 0
  assert classify(id(<<"aé":utf8>>)) == 4
  assert classify(id(<<"€€":utf8>>)) == 4
  assert count(id(<<"añ€🌍":utf8>>), 0) == 4
  assert count(id(<<"añ€🌍":utf8, 0xFF>>), 0) == -1
  assert count(id(<<>>), 0) == 0
  assert first_two(id(<<"🌍🌍":utf16-little>>)) == 2
  assert first_two(id(<<"🌍a":utf16-little>>)) == 1
  assert first_two(id(<<"a":utf16-little>>)) == 1
  assert first_two(id(<<0x00, 0xD8>>)) == 0
"#,
            r#"
fn utf8(bits: BitArray) -> Result(#(UtfCodepoint, BitArray), Nil) {
  case bits {
    <<c:utf8_codepoint, rest:bits>> -> Ok(#(c, rest))
    _ -> Error(Nil)
  }
}

fn utf16(bits: BitArray) -> Result(#(UtfCodepoint, BitArray), Nil) {
  case bits {
    <<c:utf16_codepoint, rest:bits>> -> Ok(#(c, rest))
    _ -> Error(Nil)
  }
}

fn utf16_little(bits: BitArray) -> Result(#(UtfCodepoint, BitArray), Nil) {
  case bits {
    <<c:utf16_codepoint-little, rest:bits>> -> Ok(#(c, rest))
    _ -> Error(Nil)
  }
}

fn utf32(bits: BitArray) -> Result(#(UtfCodepoint, BitArray), Nil) {
  case bits {
    <<c:utf32_codepoint, rest:bits>> -> Ok(#(c, rest))
    _ -> Error(Nil)
  }
}

fn utf32_little(bits: BitArray) -> Result(#(UtfCodepoint, BitArray), Nil) {
  case bits {
    <<c:utf32_codepoint-little, rest:bits>> -> Ok(#(c, rest))
    _ -> Error(Nil)
  }
}

fn mixed(
  bits: BitArray,
) -> Result(
  #(UtfCodepoint, UtfCodepoint, BitArray, UtfCodepoint, BitArray),
  Nil,
) {
  case bits {
    <<
      a:utf8_codepoint,
      b:utf16_codepoint,
      len,
      payload:bytes-size(len),
      c:utf32_codepoint-little,
      1.5:float-32,
      rest:bytes,
    >> -> Ok(#(a, b, payload, c, rest))
    _ -> Error(Nil)
  }
}

fn classify(bits: BitArray) -> Int {
  case bits {
    <<"ab":utf8, _:bits>> -> 1
    <<_:utf8_codepoint>> -> 2
    <<_:utf8_codepoint, 0>> -> 3
    <<_:utf8_codepoint, _:utf8_codepoint>> -> 4
    <<_:16>> -> 5
    <<_:utf8_codepoint, _:utf8_codepoint, rest:bytes>> -> 4 + count_bytes(rest)
    _ -> 0
  }
}

fn count_bytes(bits: BitArray) -> Int {
  case bits {
    <<_, rest:bytes>> -> 1 + count_bytes(rest)
    _ -> 0
  }
}

fn count(bits: BitArray, acc: Int) -> Int {
  case bits {
    <<_:utf8_codepoint, rest:bits>> -> count(rest, acc + 1)
    <<>> -> acc
    _ -> -1
  }
}

fn first_two(bits: BitArray) -> Int {
  case bits {
    <<a:utf16_codepoint-little, b:utf16_codepoint-little, _:bits>>
      if a == b
    -> 2
    <<_:utf16_codepoint-little, _:bits>> -> 1
    _ -> 0
  }
}
"#,
        ),
        &[],
    );
}

// --- Slices and reference counting ------------------------------------------

#[test]
fn slices() {
    assert_runs(
        "bits-slices",
        &program_with(
            r#"
  // Long enough for slices to share the bytes of the bit array.
  let big = make(id(200), <<>>)
  assert count(big) == 200
  assert sum(big, 0) == 19_900
  let assert <<_:3, rest:bits>> = big
  let assert <<_:5, aligned:bytes>> = rest
  assert count(aligned) == 199
  assert sum(aligned, 0) == 19_900
  // A slice of a slice, kept after the original is gone.
  let slices = keep(big, [])
  assert count_list(slices, 0) == 200
  let assert [last, ..] = slices
  assert last == <<199>>
  let assert [_, _, _, three_from_end, ..] = slices
  assert three_from_end == <<196, 197, 198, 199>>
  // Equality between slices and flat bit arrays.
  let assert <<_, middle:bytes-size(150), _:bytes>> = big
  assert middle == make_from(1, 151, <<>>)
  assert <<middle:bits, 0:1>> == <<make_from(1, 151, <<>>):bits, 0:1>>
  let assert <<_:1, unaligned:bits-size(1000), _:bits>> = big
  let assert <<_:1, again:bits-size(1000), _:bits>> = big
  assert unaligned == again
  assert #(unaligned, 1) == #(again, 1)
  assert unaligned != middle
"#,
            r#"
fn make(n: Int, acc: BitArray) -> BitArray {
  make_from(0, n, acc)
}

fn make_from(from: Int, to: Int, acc: BitArray) -> BitArray {
  case from >= to {
    True -> acc
    False -> make_from(from + 1, to, <<acc:bits, from>>)
  }
}

fn count(bits: BitArray) -> Int {
  case bits {
    <<_, rest:bytes>> -> 1 + count(rest)
    _ -> 0
  }
}

fn sum(bits: BitArray, acc: Int) -> Int {
  case bits {
    <<byte, rest:bits>> -> sum(rest, acc + byte)
    _ -> acc
  }
}

fn keep(bits: BitArray, acc: List(BitArray)) -> List(BitArray) {
  case bits {
    <<_, rest:bytes>> -> keep(rest, [bits, ..acc])
    _ -> acc
  }
}

fn count_list(list: List(a), acc: Int) -> Int {
  case list {
    [] -> acc
    [_, ..rest] -> count_list(rest, acc + 1)
  }
}
"#,
        ),
        &[],
    );
}

#[test]
fn guards_and_constants() {
    assert_runs(
        "bits-guards",
        &program_with(
            r#"
  assert classify(<<1, 2>>) == 1
  assert classify(id(<<3>>)) == 2
  assert classify(id(<<1, 2, 3>>)) == 3
  assert local == <<1, 2, 3:4>>
  assert id(local) == <<1, 2, 3:4>>
"#,
            r#"
const header = <<1, 2>>

const local = <<header:bits, 3:4>>

fn classify(bits: BitArray) -> Int {
  case bits {
    b if b == header -> 1
    b if b == <<3>> -> 2
    _ -> 3
  }
}
"#,
        ),
        &[],
    );
}

// --- NIR ---------------------------------------------------------------------

/// A slice long enough to share its bytes keeps them alive after the bit
/// array it was taken from is dropped; a short one is a copy. Written as NIR,
/// which also checks the printer and parser agree on bit array operations.
#[test]
fn slices_hold_a_reference_to_their_bytes() {
    let module = super::rc::compile(
        r#"
module t

fn "t.rest"(v0:bits*, v1:from!) {
  let v2:rest* = bits_slice(v0:bits*, v1:from!)
  return v2:rest*
}

fn "t.main"() {
  let v0! = 7
  let v1! = 600
  let v2* = bits[<<1, 5:3>>, int(v0!, v1!) little]
  let v3! = 5
  let v4* = call "t.rest"(v2*, v3!)
  let v5! = 400
  let v6* = call "t.rest"(v4*, v5!)
  let v7! = bits_length(v6*)
  let v8! = 6
  let v9! = 8
  let v10! = bits_read_int(v4*, v8!, v9!) little unsigned
  let v11! = 0
  let v12! = bits_matches(v4*, v11!, <<1:3, 5:3, 0:2>>)
  let v13* = #0(v7!, v10!, v12!, v6*)
  return v13*
}
"#,
    );
    let zeros = vec!["0"; 25].join(", ");
    assert_eq!(
        super::rc::run(&module, "t.main"),
        Ok(format!("#0(206, 7, 1, <<{zeros}, 0:6>>)"))
    );
}
