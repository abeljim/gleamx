//! Snapshot tests of lowering: each prints the NIR of `my/mod` (before
//! reference counting).

use crate::{
    analyse::TargetSupport,
    ast::TypedModule,
    build::{Origin, Target},
    config::PackageConfig,
    line_numbers::LineNumbers,
    native::{Error, ModuleConfig, lower, nir},
    type_::{ModuleInterface, PRELUDE_MODULE_NAME},
    uid::UniqueIdGenerator,
    warning::{TypeWarningEmitter, WarningEmitter},
};
use camino::{Utf8Path, Utf8PathBuf};
use ecow::EcoString;
use std::collections::HashMap;

/// Type check `src` as the module `my/mod` of package `thepackage`, with the
/// given `(package, module, source)` dependencies. Also returns the
/// interfaces of the modules it can import.
fn compile(
    src: &str,
    deps: Vec<(&str, &str, &str)>,
) -> (TypedModule, im::HashMap<EcoString, ModuleInterface>) {
    let mut modules = im::HashMap::new();
    let ids = UniqueIdGenerator::new();
    let _ = modules.insert(
        PRELUDE_MODULE_NAME.into(),
        crate::type_::build_prelude(&ids),
    );
    let mut direct_dependencies = HashMap::new();

    for (dep_package, dep_name, dep_src) in deps {
        let dep_config = PackageConfig {
            name: dep_package.into(),
            ..Default::default()
        };
        let parsed = crate::parse::parse_module(
            Utf8PathBuf::from("test/path"),
            dep_src,
            &WarningEmitter::null(),
        )
        .expect("dep syntax error");
        let mut ast = parsed.module;
        ast.name = dep_name.into();
        let dep = crate::analyse::ModuleAnalyzerConstructor::<()> {
            target: Target::Erlang,
            ids: &ids,
            origin: Origin::Src,
            importable_modules: &modules,
            warnings: &TypeWarningEmitter::null(),
            direct_dependencies: &HashMap::new(),
            dev_dependencies: &std::collections::HashSet::new(),
            target_support: TargetSupport::NotEnforced,
            package_config: &dep_config,
        }
        .infer_module(ast, LineNumbers::new(dep_src), "".into())
        .expect("dependency should type check");
        let _ = modules.insert(dep_name.into(), dep.type_info);
        let _ = direct_dependencies.insert(dep_package.into(), ());
    }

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
        target: Target::Erlang,
        ids: &ids,
        origin: Origin::Src,
        importable_modules: &modules,
        warnings: &TypeWarningEmitter::null(),
        direct_dependencies: &direct_dependencies,
        dev_dependencies: &std::collections::HashSet::new(),
        target_support: TargetSupport::NotEnforced,
        package_config: &config,
    }
    .infer_module(ast, LineNumbers::new(src), "src/my/mod.gleam".into())
    .expect("should type check");
    (module, modules)
}

fn lower_module(src: &str, deps: Vec<(&str, &str, &str)>) -> Result<nir::Module, Error> {
    let (module, modules) = compile(src, deps);
    let line_numbers = LineNumbers::new(src);
    lower::module(&ModuleConfig {
        module: &module,
        line_numbers: &line_numbers,
        path: Utf8Path::new("src/my/mod.gleam"),
        modules: &modules,
        root: None,
    })
}

/// Snapshot the NIR of a module, with optional `(module, source)`
/// dependencies.
macro_rules! assert_nir {
    ($(($name:expr, $module_src:expr)),+, $src:expr $(,)?) => {{
        let deps = vec![$(("thepackage", $name, $module_src)),*];
        let mut output = String::from("----- SOURCE CODE\n");
        for (_, name, src) in &deps {
            output.push_str(&format!("-- {name}.gleam\n{src}\n\n"));
        }
        let nir = lower_module($src, deps).expect("should lower");
        output.push_str(&format!("-- my/mod.gleam\n{}\n\n----- NIR\n{nir}", $src));
        insta::assert_snapshot!(insta::internals::AutoName, output, $src);
    }};
    ($src:expr $(,)?) => {{
        let nir = lower_module($src, vec![]).expect("should lower");
        let output = format!("----- SOURCE CODE\n{}\n\n----- NIR\n{nir}", $src);
        insta::assert_snapshot!(insta::internals::AutoName, output, $src);
    }};
}

/// Assert lowering fails with `Unsupported`, naming `feature`, at the source
/// text `at`.
#[track_caller]
fn assert_unsupported(src: &str, feature: &str, at: &str) {
    match lower_module(src, vec![]) {
        Err(Error::Unsupported {
            feature: actual,
            location,
        }) => {
            assert!(
                actual.contains(feature),
                "expected unsupported {feature:?}, got {actual:?}"
            );
            let text = &src[location.start as usize..location.end as usize];
            assert!(
                text.contains(at),
                "expected the error at {at:?}, got {text:?}"
            );
        }
        Ok(module) => panic!("expected unsupported {feature:?}, got\n{module}"),
    }
}

// --- Functions and calls -------------------------------------------------

#[test]
fn function_linkage_and_lines() {
    assert_nir!(
        r#"
pub fn public(x) { x }

fn private(x: Int) -> Int {
  x
}
"#
    );
}

#[test]
fn literals() {
    assert_nir!(
        r#"
pub fn main() {
  let _ = 1
  let _ = -4_611_686_018_427_387_904
  let _ = 2.5
  let _ = "hello\n"
  let _ = Nil
  let _ = True
  let _ = False
  #()
}
"#
    );
}

#[test]
fn big_int_literals() {
    assert_nir!(
        r#"
const big = 4_611_686_018_427_387_904

pub fn main(x: Int) {
  let _ = -4_611_686_018_427_387_905
  let _ = x == 100_000_000_000_000_000_000
  case x {
    1 -> big
    100_000_000_000_000_000_000 -> 2
    -100_000_000_000_000_000_000 -> 3
    _ -> x
  }
}
"#
    );
}

#[test]
fn case_on_big_int_literals_only() {
    assert_nir!(
        r#"
pub fn main(x: Int) {
  case x {
    100_000_000_000_000_000_000 -> 1
    _ -> 2
  }
}
"#
    );
}

#[test]
fn tail_and_non_tail_calls() {
    assert_nir!(
        r#"
pub fn add(a: Int, b: Int) -> Int { a + b }

pub fn main() {
  let x = add(1, 2)
  add(x, add(3, 4))
}
"#
    );
}

#[test]
fn labelled_arguments() {
    assert_nir!(
        r#"
pub fn sub(from a: Int, take b: Int) -> Int { a - b }

pub fn main() {
  sub(take: 1, from: 2)
}
"#
    );
}

#[test]
fn imported_functions() {
    assert_nir!(
        ("other", "pub fn f(x: Int) -> Int { x }"),
        r#"
import other.{f as g}

pub fn main() {
  let a = other.f(1)
  g(a)
}
"#
    );
}

#[test]
fn functions_as_values() {
    assert_nir!(
        ("other", "pub fn f(x: Int) -> Int { x }"),
        r#"
import other

fn local(x: Int) -> Int { x }

pub fn main() {
  let a = local
  let b = other.f
  a(b(1))
}
"#
    );
}

#[test]
fn returned_function_called() {
    assert_nir!(
        r#"
fn make() { fn(x: Int) { x } }

pub fn main() {
  make()(1)
}
"#
    );
}

#[test]
fn pipes() {
    assert_nir!(
        r#"
fn add(a: Int, b: Int) -> Int { a + b }
fn adder(a: Int) -> fn(Int) -> Int { fn(b) { a + b } }

pub fn main() {
  1
  |> add(2)
  |> add(3, _)
  |> adder(4)
}
"#
    );
}

#[test]
fn use_() {
    assert_nir!(
        r#"
fn with(x: Int, f: fn(Int) -> Int) -> Int { f(x) }

pub fn main() {
  use a <- with(1)
  use b <- with(a)
  a + b
}
"#
    );
}

#[test]
fn function_capture() {
    assert_nir!(
        r#"
fn add(a: Int, b: Int) -> Int { a + b }

pub fn main() {
  let x = 1
  let f = add(_, x)
  f(2)
}
"#
    );
}

#[test]
fn anonymous_functions_capture_variables() {
    assert_nir!(
        r#"
pub fn main(a: Int, s: String) {
  let f = fn(b: Int) {
    let g = fn(c: Int) { a + b + c }
    #(g(1), s)
  }
  f(2)
}
"#
    );
}

#[test]
fn anonymous_function_shadowing() {
    assert_nir!(
        r#"
pub fn main(x: Int) {
  fn(y: Int) {
    let z = x
    let x = y
    z + x
  }
}
"#
    );
}

#[test]
fn blocks() {
    assert_nir!(
        r#"
pub fn main() {
  let x = {
    let y = 1
    y + 1
  }
  {
    let y = x
    y
  }
}
"#
    );
}

// --- Data ----------------------------------------------------------------

#[test]
fn lists() {
    assert_nir!(
        r#"
pub fn main(rest: List(Int)) {
  let _ = []
  let _ = [1, 2]
  [3, ..rest]
}
"#
    );
}

#[test]
fn tuples() {
    assert_nir!(
        r#"
pub fn main() {
  let t = #(1, "a", 2.0)
  let #(_, b, _) = t
  #(t.0, b, #())
}
"#
    );
}

#[test]
fn custom_types() {
    assert_nir!(
        r#"
pub type Shape {
  Circle(radius: Float)
  Square(side: Float, label: String)
  Empty
}

pub type Colour {
  Red
  Green
}

pub type Box {
  Box(Int)
}

pub fn main() {
  let _ = Circle(1.0)
  let _ = Square(label: "s", side: 2.0)
  let _ = Empty
  let _ = Green
  Box(1)
}
"#
    );
}

#[test]
fn constructors_as_values() {
    assert_nir!(
        ("other", "pub type T { T(Int, Int) U }"),
        r#"
import other

pub type Pair { Pair(Int, Int) }

pub fn main() {
  let _ = Pair
  let _ = Ok
  let _ = other.T
  let _ = other.U
  Pair
}
"#
    );
}

#[test]
fn record_access() {
    assert_nir!(
        ("other", "pub type R { R(a: Int, b: String) }"),
        r#"
import other

pub type Person { Person(name: String, age: Int) }

pub type Shared {
  One(x: Int, y: Int)
  Two(x: Int)
}

pub fn main(p: Person, r: other.R, s: Shared) {
  #(p.age, r.b, s.x)
}
"#
    );
}

#[test]
fn record_access_on_inferred_variant() {
    assert_nir!(
        r#"
pub type Shared {
  One(x: Int, y: Int)
  Two(x: Int)
}

pub fn main(s: Shared) {
  case s {
    One(..) as one -> one.y
    Two(..) -> 0
  }
}
"#
    );
}

#[test]
fn record_update() {
    assert_nir!(
        r#"
pub type Person { Person(name: String, age: Int, alive: Bool) }

fn make() { Person("a", 1, True) }

pub fn main(p: Person) {
  let q = Person(..p, age: 2)
  Person(..make(), name: q.name)
}
"#
    );
}

// --- Operators -----------------------------------------------------------

#[test]
fn int_and_float_operators() {
    assert_nir!(
        r#"
pub fn main(a: Int, b: Int, x: Float, y: Float) {
  #(
    a + b, a - b, a * b, a / b, a % b,
    a < b, a <= b, a > b, a >= b,
    x +. y, x -. y, x *. y, x /. y,
    x <. y, x <=. y, x >. y, x >=. y,
    -a, !{ a < b },
  )
}
"#
    );
}

#[test]
fn equality() {
    assert_nir!(
        r#"
pub type Colour { Red Green }

pub fn main(a: Int, x: Float, s: String, c: Colour, l: List(Int), n: Nil) {
  #(a == a, x == x, s == s, c == c, l == l, n == n, a != a, s != s, l != l)
}
"#
    );
}

#[test]
fn string_concatenation() {
    assert_nir!(
        r#"
pub fn main(a: String) {
  a <> "!"
}
"#
    );
}

#[test]
fn boolean_operators() {
    assert_nir!(
        r#"
fn f(x: Bool) -> Bool { x }

pub fn main(a: Bool, b: Bool) {
  let c = a && f(b)
  let d = a || f(b)
  c && d || f(a)
}
"#
    );
}

// --- Case ----------------------------------------------------------------

#[test]
fn case_on_custom_type() {
    assert_nir!(
        r#"
pub type Shape {
  Circle(radius: Float)
  Square(side: Float)
  Empty
}

pub fn area(shape: Shape) -> Float {
  case shape {
    Circle(r) -> r *. r
    Square(side:) -> side *. side
    Empty -> 0.0
  }
}
"#
    );
}

#[test]
fn case_on_list() {
    assert_nir!(
        r#"
pub fn sum(list: List(Int), acc: Int) -> Int {
  case list {
    [] -> acc
    [first, ..rest] -> sum(rest, acc + first)
  }
}
"#
    );
}

#[test]
fn case_nested_patterns() {
    assert_nir!(
        r#"
pub fn main(x: Result(#(Int, List(Int)), Nil)) {
  case x {
    Ok(#(1, [a])) -> a
    Ok(#(n, [_, b, ..])) -> n + b
    Ok(_) -> 0
    Error(Nil) -> -1
  }
}
"#
    );
}

#[test]
fn case_multiple_subjects() {
    assert_nir!(
        r#"
pub fn main(a: Bool, b: Bool) {
  case a, b {
    True, True -> 1
    False, _ -> 2
    _, False -> 3
  }
}
"#
    );
}

#[test]
fn case_alternative_patterns() {
    assert_nir!(
        r#"
pub type T { A(Int) B(Int) C }

pub fn main(t: T) {
  case t {
    A(x) | B(x) -> x
    C -> 0
  }
}
"#
    );
}

#[test]
fn case_int_float_string_literals() {
    assert_nir!(
        r#"
pub fn main(i: Int, f: Float, s: String) {
  let a = case i {
    0 -> 10
    1 | 2 -> 20
    _ -> 30
  }
  let b = case f {
    1.5 -> 1
    _ -> 2
  }
  case s {
    "a" -> a
    "b" -> b
    _ -> 0
  }
}
"#
    );
}

#[test]
fn case_assignments() {
    assert_nir!(
        r#"
pub fn main(x: List(#(Int, Int))) {
  case x {
    [#(a, _) as pair, ..] as all -> #(a, pair, all)
    _ -> #(0, #(0, 0), [])
  }
}
"#
    );
}

#[test]
fn case_non_tail() {
    assert_nir!(
        r#"
fn f(x: Int) -> Int { x }

pub fn main(x: Bool) {
  let y = case x {
    True -> f(1)
    False -> 2
  }
  f(y)
}
"#
    );
}

#[test]
fn case_guards() {
    assert_nir!(
        r#"
pub type Person { Person(name: String, age: Int) }

const limit = 10

pub fn main(x: #(Int, Float), p: Person, l: List(Int), outer: Int) {
  case x, p, l {
    #(a, _), _, _ if a > limit && a < 100 -> 1
    #(_, f), _, _ if f >. 1.0 || f <=. 0.0 -> 2
    _, Person(age:, ..), _ if age == outer -> 3
    _, _, [h, ..] if h + 1 >= outer * 2 -> 4
    _, _, _ if !{ outer < 0 } -> 5
    _, person, _ if person.name != "x" -> 6
    y, _, _ if y.1 == 2.0 -> 7
    _, _, list if list == [1, 2] -> 8
    _, _, _ if outer % 2 - 1 / 1 == 0 -> 9
    _, _, _ if 1.0 +. 2.0 -. 3.0 *. 4.0 /. 5.0 <. 6.0 -> 10
    _, _, _ if limit >= outer -> 11
    _, _, _ if outer <= 2 -> 12
    _, _, _ if 1.0 >=. 0.5 -> 13
    _, _, _ -> 0
  }
}
"#
    );
}

#[test]
fn case_guard_on_module_constant() {
    assert_nir!(
        ("other", "pub const values = #(1, 2)\npub const one = 1"),
        r#"
import other

pub fn main(x: #(Int, Int)) {
  case x {
    _ if x == other.values -> 1
    #(a, _) if a == other.one -> 2
    _ -> 0
  }
}
"#
    );
}

#[test]
fn case_guard_shared_clause() {
    // The catch-all clause is reached both when the guard fails and when
    // the value is an `Error`, so its body is a join point.
    assert_nir!(
        r#"
pub fn main(x: Result(Int, Int)) {
  case x {
    Ok(a) if a > 1 -> a
    _ -> 0
  }
}
"#
    );
}

#[test]
fn string_prefix_pattern() {
    // The rest is only computed in the branch that uses it.
    assert_nir!(
        r#"
pub fn main(x: String) -> String {
  case x {
    "a" <> rest -> rest
    "b" <> _ -> "b"
    _ -> x
  }
}
"#
    );
}

#[test]
fn string_prefix_patterns_and_literals() {
    // Overlapping prefixes are checked in order: once `"wib"` matched, the
    // rest is checked against `"ble"`.
    assert_nir!(
        r#"
pub fn main(x: String) -> String {
  case x {
    "wibble" -> "exactly"
    "wib" as start <> rest -> start <> rest
    "w" <> rest -> rest
    _ -> ""
  }
}
"#
    );
}

#[test]
fn string_prefix_alternatives_and_nesting() {
    assert_nir!(
        r#"
pub fn main(x: #(String, Int)) -> String {
  case x {
    #("x" <> rest, 1) | #("y" <> rest, _) -> rest
    #("é" <> rest, n) if n > 2 -> rest
    _ -> ""
  }
}
"#
    );
}

#[test]
fn let_assert_string_prefix() {
    assert_nir!(
        r#"
pub fn main(x: String) -> String {
  let assert "key=" <> value = x
  value
}
"#
    );
}

// --- Assignments and assertions -----------------------------------------

#[test]
fn let_destructuring() {
    assert_nir!(
        r#"
pub type Point { Point(x: Int, y: Int) }

pub fn main(p: Point, t: #(Int, #(Int, Int))) {
  let Point(x:, y:) = p
  let #(a, #(b, _)) = t
  x + y + a + b
}
"#
    );
}

#[test]
fn let_assert() {
    assert_nir!(
        r#"
pub fn main(x: Result(Int, Nil), l: List(Int)) {
  let assert Ok(a) = x
  let assert [first, ..] = l as "empty list"
  a + first
}
"#
    );
}

#[test]
fn let_assert_last_statement() {
    assert_nir!(
        r#"
pub fn main(x: Result(Int, Nil)) {
  let assert Ok(_) = x
}
"#
    );
}

#[test]
fn assert_() {
    assert_nir!(
        r#"
pub fn main(x: Int) {
  assert x > 0
  assert x < 10 as "too big"
  x
}
"#
    );
}

#[test]
fn panic_and_todo() {
    assert_nir!(
        r#"
pub fn a() { panic }
pub fn b() { panic as "oh no" }
pub fn c() { todo }
pub fn d() { todo as "later" }
pub fn e(x: Int) -> Int {
  let y = panic
  x + y
}
pub fn f() {}
"#
    );
}

#[test]
fn echo() {
    assert_nir!(
        r#"
pub fn main(x: Int) {
  echo x
  echo [x] as "a list"
  x
  |> echo
  |> fn(x) { x + 1 }
  |> echo as "piped"
}
"#
    );
}

#[test]
fn type_descriptors() {
    // Custom types are referred to by symbol; their descriptors list the
    // constructors, whose fields refer to the type's parameters. Type
    // variables at the inspection site are unknown.
    assert_nir!(
        ("other/types", "pub type Pair(a, b) { Pair(a, b) }"),
        r#"
import other/types.{type Pair}

pub type Tree(a) {
  Leaf
  Node(Tree(a), a, List(Tree(a)))
}

pub type External

pub fn main(tree: Tree(Pair(Int, b)), r: Result(#(Float, fn(Int) -> Bool), b)) {
  echo tree
  echo r
}
"#
    );
}

#[test]
fn dict_type_descriptor() {
    // `gleam/dict.Dict` is the runtime's dict: a descriptor of its own, also
    // in the fields of custom types.
    assert_nir!(
        ("gleam/dict", "pub type Dict(k, v)"),
        r#"
import gleam/dict.{type Dict}

pub type Index(a) {
  Index(Dict(String, List(a)))
}

pub fn main(d: Dict(Bool, Index(Int)), e: Dict(a, Float)) {
  echo d
  echo e
}
"#
    );
}

#[test]
fn string_inspect_is_an_intrinsic() {
    assert_nir!(
        (
            "gleam/string",
            "pub fn inspect(term: anything) -> String { todo }"
        ),
        r#"
import gleam/string

pub fn main(x: Result(Int, Nil)) -> String {
  string.inspect(x)
}
"#
    );
}

#[test]
fn bit_array_big_int_with_dynamic_size() {
    assert_nir!("pub fn main(n) { <<100_000_000_000_000_000_000:size(n)>> }");
}

#[test]
fn too_many_fields_unsupported() {
    let elements = (0..256)
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let src = format!("pub fn main() {{ #({elements}) }}");
    assert_unsupported(&src, "more than 255 fields", "#(0, 1");
}

// --- Constants -----------------------------------------------------------

#[test]
fn module_constants() {
    assert_nir!(
        (
            "other",
            "pub const name = \"other\"\npub const pair = #(1, 2)\npub type T { T(Int) }"
        ),
        r#"
import other

pub type Wrapper { Wrapper(value: Int) Nothing }

const int = 1
pub const float = 2.5
pub const string = "a" <> other.name
pub const tuple = #(int, "b", [1, 2])
pub const record = Wrapper(value: int)
pub const nothing = Nothing
pub const function = main
pub const constructor = other.T
pub const reference = tuple
pub const other_pair = other.pair
pub const empty = #()

pub fn main() {
  #(int, float, string, tuple, record, nothing, other.name, other.pair)
}
"#
    );
}

#[test]
fn invalid_bit_array_constant_unsupported() {
    assert_unsupported(
        "pub const x = <<<<1>>:bits-size(16)>>",
        "constant bit arrays with invalid segments",
        "<<<<1>>",
    );
}

// --- Externals -----------------------------------------------------------

#[test]
fn function_without_native_implementation_is_left_out() {
    assert_nir!(
        r#"@external(erlang, "a", "b")
fn f() -> Int

@external(erlang, "a", "c")
fn g() -> Int {
  f()
}

pub fn h() -> Int {
  1
}"#
    );
}

#[test]
fn external_with_gleam_body() {
    assert_nir!(
        r#"
@external(erlang, "a", "b")
pub fn f(x: Int) -> Int { x + 1 }
"#
    );
}

#[test]
fn external_wrapper() {
    let function = lower::external_wrapper_function(
        "my/mod.print".into(),
        nir::Linkage::Public,
        3,
        vec![nir::Repr::Boxed],
        nir::Repr::Immediate,
        "my_print".into(),
    );
    insta::assert_snapshot!(format!("{function}"));
}

#[test]
fn native_external() {
    assert_nir!(
        r#"
@external(native, "./ffi.c", "my_print")
pub fn print(s: String) -> Nil

pub fn main() {
  print("hello")
}
"#
    );
}

// --- More ---------------------------------------------------------------

#[test]
fn string_escapes() {
    assert_nir!(
        r#"
pub const quoted = "\"q\"\t"

pub fn main(s: String) {
  case s {
    "\n" -> "\u{1F600}\\"
    _ -> quoted
  }
}
"#
    );
}

#[test]
fn unqualified_imports() {
    assert_nir!(
        (
            "other",
            "pub type T { T(a: Int, b: Int) U }\npub const one = 1\npub const pair = #(1, 2)"
        ),
        r#"
import other.{T, U, one as uno, pair as twin}

pub fn main() {
  let _ = T(b: 2, a: 1)
  let _ = T
  let _ = U
  let _ = twin
  case uno {
    1 -> T(1, 2)
    _ -> U
  }
}
"#
    );
}

#[test]
fn constants_with_labels_and_constructors() {
    assert_nir!(
        r#"
pub type Point { Point(x: Int, y: Int) }

pub const point = Point(y: 2, x: 1)
pub const ok = Ok
pub const points = [point, Point(3, 4)]
"#
    );
}

#[test]
fn closure_capturing_pattern_variables() {
    assert_nir!(
        r#"
pub fn main(x: Result(Int, Int)) {
  case x {
    Ok(a) | Error(a) -> fn(b: Int) { a + b }
  }
}
"#
    );
}

#[test]
fn panic_in_non_tail_branch() {
    assert_nir!(
        r#"
fn f(x: Int) -> Int { x }

pub fn main(x: Int) {
  let y = case x {
    0 -> panic as "zero"
    _ -> x
  }
  f(y)
}
"#
    );
}

#[test]
fn case_on_nil_and_single_variant() {
    assert_nir!(
        r#"
pub type Box { Box(inner: Int) }

pub fn main(n: Nil, b: Box) {
  let x = case n {
    Nil -> 1
  }
  case b {
    Box(1) -> x
    Box(inner) -> inner
  }
}
"#
    );
}

#[test]
fn self_recursion_is_a_tail_call() {
    assert_nir!(
        r#"
pub fn loop(n: Int, acc: Int) -> Int {
  case n == 0 {
    True -> acc
    False -> loop(n - 1, acc + n)
  }
}
"#
    );
}

#[test]
fn and_in_tail_position() {
    assert_nir!(
        r#"
pub fn all(list: List(Bool)) -> Bool {
  case list {
    [] -> True
    [x, ..rest] -> x && all(rest)
  }
}
"#
    );
}

// --- Float boxing -------------------------------------------------------------

#[test]
fn float_self_recursion_is_an_unboxed_tail_call() {
    // Float parameters and result are unboxed: no boxing in the loop, and
    // the recursive call is still `let v = call ..; return v`.
    assert_nir!(
        r#"
pub fn loop(i: Int, x: Float, acc: Float) -> Float {
  case i {
    0 -> acc
    _ -> loop(i - 1, x *. 1.5 +. 0.5, acc +. x /. { x +. 1.0 })
  }
}
"#
    );
}

#[test]
fn float_boxed_in_uniform_positions() {
    // Boxed for fields, list elements, generic arguments and inspection
    // (literals are static objects); unboxed when read from a field or
    // returned by a generic function.
    assert_nir!(
        r#"
pub type Point {
  Point(x: Float, y: Float)
}

fn identity(x: a) -> a { x }

pub fn main(p: Point, f: Float) -> Float {
  let sum = p.x +. f
  let q = Point(sum, 2.0)
  let list = [sum, f]
  let back = identity(sum)
  let assert [first, ..] = list
  echo back
  first +. q.y +. back
}
"#
    );
}

#[test]
fn float_rebuilt_record_reuses_boxed_fields() {
    // Fields only moved from a record to another are read again as words,
    // not unboxed and boxed again; a Float boxed once is not boxed again.
    assert_nir!(
        r#"
pub type Body {
  Body(x: Float, v: Float, mass: Float)
}

pub fn step(b: Body, dt: Float) {
  let x = b.x +. b.v *. dt
  let swapped = case b {
    Body(x: bx, v: v, mass: m) -> Body(v, bx, m)
  }
  #(Body(..b, x: x), swapped, [x, x])
}
"#
    );
}

#[test]
fn float_closures_take_and_return_words() {
    // An anonymous function unboxes its Float arguments on entry and boxes
    // its Float result; captured Floats are boxed in the closure and read
    // back unboxed; closure calls box arguments and unbox results.
    assert_nir!(
        r#"
pub fn main(offset: Float) -> Float {
  let shift = fn(x: Float) { x +. offset }
  shift(1.0) +. shift(offset)
}
"#
    );
}

#[test]
fn float_function_values_are_boxed_wrappers() {
    // A function with Float parameters or result used as a value is its
    // `$boxed` wrapper: public functions always get one, private ones when
    // used as values.
    assert_nir!(
        ("other", "pub fn double(x: Float) -> Float { x *. 2.0 }"),
        r#"
import other

fn half(x: Float) -> Float { x /. 2.0 }

fn unused(x: Float) -> Float { x }

pub fn apply(f: fn(Float) -> Float, x: Float) -> Float { f(x) }

pub const halver = half

pub fn main() -> Float {
  apply(other.double, 1.0) +. apply(halver, 2.0) +. unused(other.double(3.0))
}
"#
    );
}

#[test]
fn float_generic_and_unboxed_calls() {
    // Calls follow the callee's declared type: a generic parameter takes a
    // boxed Float even when instantiated with Float; `other.scale` takes and
    // returns unboxed Floats.
    assert_nir!(
        (
            "other",
            r#"
pub fn scale(x: Float, factor: Float) -> Float { x *. factor }
pub fn pick(a: a, b: a) -> a { b }
"#
        ),
        r#"
import other

pub fn main(x: Float) -> Float {
  let y = other.scale(x, 2.0)
  other.pick(x, y)
}
"#
    );
}

#[test]
fn float_external_wrappers() {
    // C externals take and return words: the wrapper boxes and unboxes, and
    // the `$boxed` wrapper calls the C function directly.
    assert_nir!(
        r#"
@external(native, "./ffi.c", "c_scale")
pub fn scale(x: Float, by: Int) -> Float

pub fn main() -> Float {
  scale(1.5, 2)
}
"#
    );
}

#[test]
fn raw_float_fields() {
    // Fields declared `Float` hold the double (`raw[..]`): constructing,
    // reading, updating and matching them involves no boxing. A generic
    // field instantiated at `Float` is a boxed `Float`, and the constructor
    // as a function unboxes its arguments.
    assert_nir!(
        r#"
pub type Particle {
  Particle(x: Float, name: String, mass: Float)
}

pub type Box(a) {
  Box(value: a)
}

pub fn new(x: Float) -> Particle {
  Particle(x, "p", 1.0)
}

pub fn x(p: Particle) -> Float {
  p.x
}

pub fn moved(p: Particle, dx: Float) -> Particle {
  Particle(..p, x: p.x +. dx)
}

pub fn is_heavy(p: Particle) -> Bool {
  case p {
    Particle(mass: 1.0, ..) -> False
    Particle(mass: m, ..) if m >. 2.0 -> True
    _ -> False
  }
}

pub fn boxed(x: Float) -> Float {
  Box(x).value
}

pub fn make() {
  Particle
}
"#
    );
}

#[test]
fn raw_float_fields_of_other_modules() {
    // Another module's type: its constructors come from the module
    // interfaces, so the layout is the same as in its own module. `r` is
    // shared by variants of different layouts.
    assert_nir!(
        (
            "other",
            r#"
pub type Shape {
  Circle(r: Float)
  Ring(r: Float, label: String)
}

pub const unit = Circle(1.0)
"#
        ),
        r#"
import other.{Circle, Ring}

pub const shapes = [other.unit, Ring(2.0, "ring")]

pub fn radius(shape: other.Shape) -> Float {
  shape.r
}

pub fn grow(shape: other.Shape) -> other.Shape {
  case shape {
    Circle(r) -> Circle(r *. 2.0)
    Ring(r, label) -> Ring(..shape, r: r +. 1.0, label: label)
  }
}
"#
    );
}
