//! Tests of `rc`: hand-written NIR, the result snapshotted, validated, and
//! run in the interpreter (which checks for leaks and use after free).

use super::nir_text::parse;
use crate::native::interp::{InterpError, MemoryFault, Program};
use crate::native::validate::{self, Phase};
use crate::native::{nir, rc};

/// Parses NIR, checks it, inserts reference counting and checks the result.
pub fn compile(src: &str) -> nir::Module {
    let module = parse(src);
    if let Err(errors) = validate::module(&module, Phase::BeforeRc) {
        panic!("invalid input:\n{}\n\n{module}", errors.join("\n"));
    }
    let module = rc::module(module);
    if let Err(errors) = validate::module(&module, Phase::AfterRc) {
        panic!("invalid rc:\n{}\n\n{module}", errors.join("\n"));
    }
    // The printer and the parser agree.
    assert_eq!(parse(&module.to_string()), module);
    module
}

/// A program with the externals the tests use.
pub fn program(modules: &[nir::Module]) -> Program {
    let mut program = Program::new(modules).expect("program");
    let _ = program
        .external("string_length", |heap, args| {
            let length = heap.read_string(args[0]).map_err(|e| e.to_string())?.len();
            Ok(crate::native::interp::Word::int(length as i64).expect("length"))
        })
        .external("string_copy", |heap, args| {
            let string = heap
                .read_string(args[0])
                .map_err(|e| e.to_string())?
                .clone();
            Ok(heap.string(&string))
        });
    program
}

/// Runs `entry` (taking no arguments) and renders its result, checking
/// that nothing leaks.
pub fn run(module: &nir::Module, entry: &str) -> Result<String, InterpError> {
    program(std::slice::from_ref(module)).run(entry, vec![])
}

/// Snapshots `rc` of `src`, then runs `t.main` and checks its result.
macro_rules! assert_rc {
    ($src:expr, $expected:expr $(,)?) => {{
        let module = compile($src);
        let output = format!("----- BEFORE RC\n{}\n----- AFTER RC\n{module}", $src.trim());
        insta::assert_snapshot!(insta::internals::AutoName, output, $src);
        assert_eq!(run(&module, "t.main"), Ok(String::from($expected)));
        module
    }};
}

#[test]
fn straight_line() {
    let _ = assert_rc!(
        r#"
module t

fn "t.f"(v0:x, v1:y) {
  let v2:s* = string_concat(v0, v1)
  let v3* = #0(v2, v0)
  return v3
}

fn "t.main"() {
  let v0* = "a"
  let v1* = "b"
  let v2* = string_concat(v0, v1)
  let v3* = string_concat(v1, v0)
  let v4* = call "t.f"(v2, v3)
  return v4
}
"#,
        r#"#0("abba", "ab")"#
    );
}

#[test]
fn operand_used_twice() {
    let _ = assert_rc!(
        r#"
module t

fn "t.f"(v0:x*) {
  let v1* = #0(v0, v0, v0)
  return v1
}

fn "t.main"() {
  let v0! = 7
  let v1* = #0(v0)
  let v2* = call "t.f"(v1)
  return v2
}
"#,
        "#0(#0(7), #0(7), #0(7))"
    );
}

#[test]
fn used_after_a_consuming_use() {
    let _ = assert_rc!(
        r#"
module t

fn "t.id"(v0:x) {
  return v0
}

fn "t.f"(v0:x*) {
  let v1* = call "t.id"(v0)
  let v2* = #0(v1, v0)
  return v2
}

fn "t.main"() {
  let v0! = 7
  let v1* = #0(v0)
  let v2* = call "t.f"(v1)
  return v2
}
"#,
        "#0(#0(7), #0(7))"
    );
}

#[test]
fn unused_params_and_bindings() {
    let _ = assert_rc!(
        r#"
module t

fn "t.f"(v0:x*, v1:unused*, v2:n!) {
  let v3:unused_too* = #1(v0)
  let v4:unused_call* = call "t.f2"(v2)
  let v5* = #0(v2)
  return v5
}

fn "t.f2"(v0:n!) {
  let v1* = #0(v0)
  return v1
}

fn "t.main"() {
  let v0! = 1
  let v1* = #0(v0)
  let v2* = #0(v0)
  let v3* = call "t.f"(v1, v2, v0)
  return v3
}
"#,
        "#0(1)"
    );
}

#[test]
fn variable_used_in_one_branch() {
    let _ = assert_rc!(
        r#"
module t

fn "t.f"(v0:c!, v1:x*, v2:y*) {
  if v0 {
    return v1
  } else {
    let v3* = #0(v1, v2)
    return v3
  }
}

fn "t.main"() {
  let v0! = 1
  let v1* = #0(v0)
  let v2* = #0(v0, v0)
  let v3! = #1
  let v4* = call "t.f"(v3, v1, v2)
  let v5* = #0(v0)
  let v6* = #0(v0, v0)
  let v7! = #0
  let v8* = call "t.f"(v7, v5, v6)
  let v9* = #0(v4, v8)
  return v9
}
"#,
        "#0(#0(1), #0(#0(1), #0(1, 1)))"
    );
}

#[test]
fn switch_on_tag_with_field() {
    let _ = assert_rc!(
        r#"
module t

fn "t.head_or"(v0:list, v1:default) {
  switch tag v0 {
    1 ->
      let v2:head = v0.0 (fields/2)
      return v2
    _ ->
      return v1
  }
}

fn "t.main"() {
  let v0! = 1
  let v1* = #0(v0)
  let v2 = #0
  let v3 = #1(v1, v2)
  let v4* = #0(v0, v0)
  let v5 = call "t.head_or"(v3, v4)
  let v6 = #0
  let v7* = #0(v0, v0, v0)
  let v8 = call "t.head_or"(v6, v7)
  let v9* = #0(v5, v8)
  return v9
}
"#,
        "#0(#0(1), #0(1, 1, 1))"
    );
}

#[test]
fn field_projections() {
    let _ = assert_rc!(
        r#"
module t

fn "t.swap"(v0:pair*) {
  let v1:a = v0.0 (fields/2)
  let v2:b = v0.1 (fields/2)
  let v3:unused = v0.1 (fields/2)
  let v4* = #0(v2, v1)
  return v4
}

fn "t.first_of_first"(v0:pair*) {
  let v1* = v0.0 (fields/2)
  let v2 = v1.0 (fields/1)
  return v2
}

fn "t.main"() {
  let v0! = 1
  let v1! = 2
  let v2* = #0(v0)
  let v3* = #0(v1)
  let v4* = #0(v2, v3)
  let v5* = call "t.swap"(v4)
  let v6* = call "t.first_of_first"(v5)
  return v6
}
"#,
        "2"
    );
}

/// Fields only read while their object is alive need no reference: they
/// are lent, and the object is dropped after their last use.
#[test]
fn lent_fields() {
    let _ = assert_rc!(
        r#"
module t

fn "t.total"(v0:point*) {
  let v1:x = v0.0 (fields/2)
  let v2:y = v0.1 (fields/2)
  let v3 = int_add(v1, v2)
  return v3
}

fn "t.main"() {
  let v0! = 1
  let v1! = 2
  let v2* = #0(v0, v1)
  let v3 = call "t.total"(v2)
  return v3
}
"#,
        "3"
    );
}

/// A field used after its object is consumed owns a reference.
#[test]
fn field_used_after_its_object_is_consumed() {
    let _ = assert_rc!(
        r#"
module t

fn "t.wrap"(v0:pair*) {
  let v1* = #0(v0)
  return v1
}

fn "t.f"(v0:pair*) {
  let v1:a = v0.0 (fields/2)
  let v2:b = v0.1 (fields/2)
  let v3* = call "t.wrap"(v0)
  let v4 = int_add(v1, v2)
  let v5* = #0(v3, v4)
  return v5
}

fn "t.main"() {
  let v0! = 1
  let v1! = 2
  let v2* = #0(v0, v1)
  let v3* = call "t.f"(v2)
  return v3
}
"#,
        "#0(#0(#0(1, 2)), 3)"
    );
}

/// A lent field used in a join point's body: the jumps hand its object
/// over, and the body drops it after the field's last use.
#[test]
fn lent_field_in_a_join_point() {
    let _ = assert_rc!(
        r#"
module t

fn "t.f"(v0:pair*, v1:flag!) {
  let v2:a = v0.0 (fields/2)
  join j0(v3:b!) {
    let v4 = int_add(v2, v3)
    return v4
  }
  if v1 {
    let v5! = 10
    jump j0(v5)
  } else {
    let v6! = 20
    jump j0(v6)
  }
}

fn "t.main"() {
  let v0! = 1
  let v1* = #0(v0, v0)
  let v2! = #1
  let v3 = call "t.f"(v1, v2)
  return v3
}
"#,
        "11"
    );
}

#[test]
fn switch_on_int() {
    let _ = assert_rc!(
        r#"
module t

fn "t.f"(v0:n!, v1:s*) {
  switch int v0 {
    0 ->
      return v1
    1 ->
      let v2* = #0(v1, v1)
      return v2
    _ ->
      let v3! = 0
      return v3
  }
}

fn "t.main"() {
  let v0! = 0
  let v1! = 1
  let v2! = 2
  let v3* = #0(v0)
  let v4* = #0(v1)
  let v5* = #0(v2)
  let v6 = call "t.f"(v0, v3)
  let v7 = call "t.f"(v1, v4)
  let v8 = call "t.f"(v2, v5)
  let v9* = #0(v6, v7, v8)
  return v9
}
"#,
        "#0(#0(0), #0(#0(1), #0(1)), 0)"
    );
}

#[test]
fn nested_joins() {
    let _ = assert_rc!(
        r#"
module t

fn "t.f"(v0:x*, v1:y*, v2:c!) {
  join j0(v3:r) {
    let v4* = #0(v3, v1)
    return v4
  }
  join j1(v5:s) {
    if v2 {
      jump j0(v5)
    } else {
      let v6* = #1(v5, v0)
      jump j0(v6)
    }
  }
  if v2 {
    jump j1(v0)
  } else {
    jump j0(v0)
  }
}

fn "t.main"() {
  let v0! = 1
  let v1! = 2
  let v2* = #0(v0)
  let v3* = #0(v1)
  let v4! = #1
  let v5* = call "t.f"(v2, v3, v4)
  let v6* = #0(v0)
  let v7* = #0(v1)
  let v8! = #0
  let v9* = call "t.f"(v6, v7, v8)
  let v10* = #0(v5, v9)
  return v10
}
"#,
        "#0(#0(#0(1), #0(2)), #0(#0(1), #0(2)))"
    );
}

#[test]
fn join_param_unused_and_jump_from_inner_join() {
    let _ = assert_rc!(
        r#"
module t

fn "t.f"(v0:x*, v1:c!) {
  join j0(v2:unused, v3:n!) {
    let v4* = #0(v3, v0)
    return v4
  }
  join j1(v5:s*) {
    jump j0(v5, v1)
  }
  if v1 {
    let v6* = #0(v1)
    jump j1(v6)
  } else {
    let v7! = 0
    jump j0(v7, v7)
  }
}

fn "t.main"() {
  let v0! = 1
  let v1* = #0(v0)
  let v2! = #1
  let v3* = call "t.f"(v1, v2)
  return v3
}
"#,
        "#0(1, #0(1))"
    );
}

#[test]
fn loop_over_a_list() {
    let _ = assert_rc!(
        r#"
module t

fn "t.sum"(v0:list) {
  join j0(v1:xs, v2:acc!) {
    switch tag v1 {
      1 ->
        let v3:head! = v1.0 (fields/2)
        let v4:tail = v1.1 (fields/2)
        let v5! = int_add(v2, v3)
        jump j0(v4, v5)
      _ ->
        return v2
    }
  }
  let v6! = 0
  jump j0(v0, v6)
}

fn "t.main"() {
  let v0! = 1
  let v1! = 2
  let v2 = #0
  let v3 = #1(v0, v2)
  let v4 = #1(v1, v3)
  let v5! = call "t.sum"(v4)
  return v5
}
"#,
        "3"
    );
}

#[test]
fn loop_with_free_variable() {
    let _ = assert_rc!(
        r#"
module t

fn "t.repeat"(v0:s*, v1:n!) {
  join j0(v2:i!, v3:acc) {
    let v4! = 0
    let v5! = int_gt(v2, v4)
    if v5 {
      let v6! = 1
      let v7! = int_sub(v2, v6)
      let v8 = #1(v0, v3)
      jump j0(v7, v8)
    } else {
      let v9! = call_external "string_length"(v0)
      let v10* = #0(v9, v3)
      return v10
    }
  }
  let v11 = #0
  jump j0(v1, v11)
}

fn "t.main"() {
  let v0* = "ab"
  let v1* = call_external "string_copy"(v0)
  let v2! = 3
  let v3* = call "t.repeat"(v1, v2)
  return v3
}

external string_length/1 from "ffi.c"
external string_copy/1 from "ffi.c"
"#,
        r#"#0(2, #1("ab", #1("ab", #1("ab", 0))))"#
    );
}

#[test]
fn closures() {
    let _ = assert_rc!(
        r#"
module t

fn "t.pair_with$1"(v0:closure*, v1:x) {
  let v2:captured = v0.0 (closure/1)
  let v3* = #0(v1, v2)
  return v3
}

fn "t.apply"(v0:f*, v1:x) {
  let v2 = call_closure v0(v1)
  return v2
}

fn "t.id"(v0:x) {
  return v0
}

fn "t.main"() {
  let v0! = 1
  let v1* = #0(v0)
  let v2* = closure "t.pair_with$1"[v1]
  let v3! = 2
  let v4* = call_closure v2(v3)
  let v5! = 3
  let v6* = call "t.apply"(v2, v5)
  let v7* = fn "t.id"/1
  let v8* = call_closure v7(v6)
  let v9* = #0(v4, v8, v1)
  return v9
}
"#,
        "#0(#0(2, #0(1)), #0(3, #0(1)), #0(1))"
    );
}

#[test]
fn closure_called_with_itself() {
    let _ = assert_rc!(
        r#"
module t

fn "t.const$1"(v0:closure*, v1:x) {
  let v2:captured = v0.0 (closure/1)
  return v2
}

fn "t.main"() {
  let v0! = 1
  let v1* = #0(v0)
  let v2* = closure "t.const$1"[v1]
  let v3 = call_closure v2(v2)
  return v3
}
"#,
        "#0(1)"
    );
}

#[test]
fn aliasing() {
    let _ = assert_rc!(
        r#"
module t

fn "t.f"(v0:x*) {
  let v1:y* = v0
  let v2* = #0(v0, v1)
  let v3:z* = v2
  let v4:unused* = v3
  return v2
}

fn "t.main"() {
  let v0! = 1
  let v1* = #0(v0)
  let v2* = call "t.f"(v1)
  let v3* = v2
  return v3
}
"#,
        "#0(#0(1), #0(1))"
    );
}

#[test]
fn immediates_are_not_counted() {
    let _ = assert_rc!(
        r#"
module t

fn "t.f"(v0:n!, v1:m!, v2:unused!) {
  let v3! = int_add(v0, v1)
  let v4* = #0(v3, v3, v0)
  let v5! = v3
  let v6* = #0(v5, v4)
  return v6
}

fn "t.main"() {
  let v0! = 1
  let v1! = 2
  let v2* = call "t.f"(v0, v1, v0)
  return v2
}
"#,
        "#0(3, #0(3, 3, 1))"
    );
}

#[test]
fn externals_borrow() {
    let _ = assert_rc!(
        r#"
module t
external string_length/1 from "ffi.c"
external string_copy/1 from "ffi.c"

fn "t.length"(v0:s*) {
  let v1! = call_external "string_length"(v0)
  return v1
}

fn "t.length_and_copy"(v0:s*) {
  let v1! = call_external "string_length"(v0)
  let v2* = call_external "string_copy"(v0)
  let v3* = #0(v1, v2)
  return v3
}

fn "t.main"() {
  let v0* = "abc"
  let v1* = call_external "string_copy"(v0)
  let v2! = call "t.length"(v1)
  let v3* = call_external "string_copy"(v0)
  let v4* = call "t.length_and_copy"(v3)
  let v5* = #0(v2, v4)
  return v5
}
"#,
        r#"#0(3, #0(3, "abc"))"#
    );
}

#[test]
fn panic_path_needs_no_drops() {
    let module = assert_rc!(
        r#"
module t

fn "t.f"(v0:c!, v1:x*, v2:y*) {
  if v0 {
    let v3* = "boom"
    panic in f line 3 message v3
  } else {
    return v1
  }
}

fn "t.main"() {
  let v0! = 1
  let v1* = #0(v0)
  let v2* = #0(v0)
  let v3! = #0
  let v4* = call "t.f"(v3, v1, v2)
  return v4
}

fn "t.main_panics"() {
  let v0! = 1
  let v1* = #0(v0)
  let v2* = #0(v0)
  let v3! = #1
  let v4* = call "t.f"(v3, v1, v2)
  return v4
}
"#,
        "#0(1)"
    );
    assert_eq!(
        run(&module, "t.main_panics"),
        Err(InterpError::Panic {
            kind: nir::PanicKind::Panic,
            message: Some("boom".into()),
            function: "f".into(),
            line: 3,
        })
    );
}

#[test]
fn tail_calls_stay_tail_calls() {
    let _ = assert_rc!(
        r#"
module t

fn "t.count"(v0:n!, v1:keep*, v2:other*) {
  switch int v0 {
    0 ->
      return v1
    _ ->
      let v3! = 1
      let v4! = int_sub(v0, v3)
      let v5* = #0(v4)
      let v6! = v5.0 (fields/1)
      let v7* = call "t.count"(v6, v1, v2)
      return v7
  }
}

fn "t.main"() {
  let v0! = 1000000
  let v1! = 1
  let v2* = #0(v1)
  let v3* = #0(v1, v1)
  let v4* = call "t.count"(v0, v2, v3)
  return v4
}
"#,
        "#0(1)"
    );
}

#[test]
fn deep_recursion() {
    let _ = assert_rc!(
        r#"
module t

fn "t.sum"(v0:n!, v1:boxed*) {
  switch int v0 {
    0 ->
      let v2! = v1.0 (fields/1)
      return v2
    _ ->
      let v3! = 1
      let v4! = int_sub(v0, v3)
      let v5! = call "t.sum"(v4, v1)
      let v6! = int_add(v0, v5)
      return v6
  }
}

fn "t.main"() {
  let v0! = 1000000
  let v1! = 0
  let v2* = #0(v1)
  let v3! = call "t.sum"(v0, v2)
  return v3
}
"#,
        "500000500000"
    );
}

#[test]
fn long_list_is_freed() {
    let _ = assert_rc!(
        r#"
module t

fn "t.build"(v0:n!, v1:acc) {
  switch int v0 {
    0 ->
      return v1
    _ ->
      let v2! = 1
      let v3! = int_sub(v0, v2)
      let v4* = #0(v0)
      let v5 = #1(v4, v1)
      let v6 = call "t.build"(v3, v5)
      return v6
  }
}

fn "t.main"() {
  let v0! = 1000000
  let v1 = #0
  let v2 = call "t.build"(v0, v1)
  let v3! = 0
  return v3
}
"#,
        "0"
    );
}

#[test]
fn constants() {
    let _ = assert_rc!(
        r#"
module t
const "t.c" = #0(1, "a", #2, fn "t.id"/1)
private const "t.d" = const "t.c"

fn "t.id"(v0:x) {
  return v0
}

fn "t.main"() {
  let v0* = const "t.d"
  let v1* = v0.3 (fields/4)
  let v2! = 5
  let v3 = call_closure v1(v2)
  let v4* = #0(v3, v0)
  return v4
}
"#,
        r#"#0(5, #0(1, "a", 2, fn "t.id"/1[]))"#
    );
}

// --- Rejected placements ----------------------------------------------------

/// Hand-written reference counting that is wrong: the validator rejects it,
/// and running it shows the error.
fn assert_wrong(src: &str, validator_error: &str) -> Result<String, InterpError> {
    let module = parse(src);
    let errors = validate::module(&module, Phase::AfterRc).expect_err("validator accepts it");
    assert!(
        errors.iter().any(|error| error.contains(validator_error)),
        "{errors:#?}"
    );
    run(&module, "t.main")
}

const MAIN: &str = r#"
fn "t.main"() {
  let v0! = 1
  let v1* = #0(v0)
  let v2* = #0(v1)
  let v3* = call "t.f"(v2)
  return v3
}
"#;

#[test]
fn missing_drop_leaks() {
    let result = assert_wrong(
        &format!(
            r#"
module t
fn "t.f"(v0:x*) {{
  let v1! = 1
  return v1
}}
{MAIN}"#
        ),
        "v0 has 1 references at return",
    );
    assert!(matches!(result, Err(InterpError::Leaks(_))), "{result:?}");
}

#[test]
fn missing_dup_frees_twice() {
    let result = assert_wrong(
        &format!(
            r#"
module t
fn "t.f"(v0:x*) {{
  let v1* = #0(v0, v0)
  return v1
}}
{MAIN}"#
        ),
        "v0 is consumed but not owned",
    );
    assert!(
        matches!(
            result,
            Err(InterpError::Memory {
                fault: MemoryFault::DoubleFree,
                ..
            })
        ),
        "{result:?}"
    );
}

#[test]
fn missing_field_dup_is_use_after_free() {
    let result = assert_wrong(
        &format!(
            r#"
module t
fn "t.f"(v0:x*) {{
  let v1* = v0.0 (fields/1)
  drop v0
  let v2* = v1.0 (fields/1)
  dup v2
  drop v1
  return v2
}}
{MAIN}"#
        ),
        "v1 is read but not alive",
    );
    assert!(
        matches!(
            result,
            Err(InterpError::Memory {
                fault: MemoryFault::UseAfterFree,
                ..
            })
        ),
        "{result:?}"
    );
}

#[test]
fn drop_too_early_is_use_after_free() {
    let result = assert_wrong(
        &format!(
            r#"
module t
fn "t.f"(v0:x*) {{
  drop v0
  let v1* = v0.0 (fields/1)
  dup v1
  return v1
}}
{MAIN}"#
        ),
        "v0 is read but not alive",
    );
    assert!(
        matches!(
            result,
            Err(InterpError::Memory {
                fault: MemoryFault::UseAfterFree,
                ..
            })
        ),
        "{result:?}"
    );
}

#[test]
fn extra_drop_is_double_free() {
    let result = assert_wrong(
        &format!(
            r#"
module t
fn "t.f"(v0:x*) {{
  drop v0
  drop v0
  let v1! = 1
  return v1
}}
{MAIN}"#
        ),
        "v0 is dropped but not owned",
    );
    assert!(
        matches!(
            result,
            Err(InterpError::Memory {
                fault: MemoryFault::DoubleFree,
                ..
            })
        ),
        "{result:?}"
    );
}

#[test]
fn dup_of_freed_object() {
    let result = assert_wrong(
        &format!(
            r#"
module t
fn "t.f"(v0:x*) {{
  drop v0
  dup v0
  return v0
}}
{MAIN}"#
        ),
        "dup of v0 which is not alive",
    );
    assert!(
        matches!(
            result,
            Err(InterpError::Memory {
                fault: MemoryFault::DupAfterFree,
                ..
            })
        ),
        "{result:?}"
    );
}

#[test]
fn branch_missing_drop_leaks() {
    let result = assert_wrong(
        r#"
module t
fn "t.f"(v0:c!, v1:x*) {
  if v0 {
    return v1
  } else {
    let v2! = 0
    return v2
  }
}
fn "t.main"() {
  let v0! = 1
  let v1* = #0(v0)
  let v2! = #0
  let v3 = call "t.f"(v2, v1)
  return v3
}
"#,
        "v1 has 1 references at return",
    );
    assert!(matches!(result, Err(InterpError::Leaks(_))), "{result:?}");
}

#[test]
fn jump_missing_drop_leaks() {
    let result = assert_wrong(
        r#"
module t
fn "t.f"(v0:x*, v1:y*) {
  join j0(v2:r*) {
    return v2
  }
  jump j0(v0)
}
fn "t.main"() {
  let v0! = 1
  let v1* = #0(v0)
  let v2* = #0(v0)
  let v3 = call "t.f"(v1, v2)
  return v3
}
"#,
        "v1 has 1 references at jump to j0",
    );
    assert!(matches!(result, Err(InterpError::Leaks(_))), "{result:?}");
}

#[test]
fn join_free_variable_not_handed_over() {
    // The body consumes `v1`, so the jump must hand it over: dropping it
    // before the jump frees it before the body uses it.
    let result = assert_wrong(
        r#"
module t
fn "t.f"(v0:x*, v1:y*) {
  join j0(v2:r*) {
    let v3* = #0(v2, v1)
    return v3
  }
  drop v1
  jump j0(v0)
}
fn "t.main"() {
  let v0! = 1
  let v1* = #0(v0)
  let v2* = #0(v0)
  let v3 = call "t.f"(v1, v2)
  return v3
}
"#,
        "v1 has 0 references at jump to j0, expected 1",
    );
    assert!(
        matches!(
            result,
            Err(InterpError::Memory {
                fault: MemoryFault::UseAfterFree,
                ..
            })
        ),
        "{result:?}"
    );
}

#[test]
fn unboxed_floats_are_not_counted() {
    // Unboxed Floats get no dup or drop; a box made by `float_box` is owned
    // and dropped after the `float_unbox` borrowing it; reading a field into
    // an unboxed Float does not dup the field (the double is copied out).
    let _ = assert_rc!(
        r#"
module t

fn "t.scale"(v0:x%, v1:by%) {
  let v2% = float_mul(v0, v1)
  return v2
}

fn "t.main"() {
  let v0% = 1.5
  let v1* = float_box(v0)
  let v2* = #0(v1, v1)
  let v3% = v2.0 (fields/2)
  let v4% = float_unbox(v1)
  let v5% = call "t.scale"(v3, v4)
  let v6% = float_add(v5, v0)
  let v7* = float_box(v6)
  return v7
}
"#,
        "3.75",
    );
}

// --- Random programs --------------------------------------------------------

mod random {
    use super::*;
    use crate::native::nir::{
        Expr, Function, JoinId, Linkage, Module, ObjectLayout, PrimOp, Repr, Stmt, SwitchOn, Var,
        VarInfo,
    };

    /// xorshift64*: small, seeded, deterministic.
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }

        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }

        fn chance(&mut self, percent: u64) -> bool {
            self.next() % 100 < percent
        }

        fn pick<T: Clone>(&mut self, items: &[T]) -> T {
            items[self.below(items.len())].clone()
        }
    }

    /// The shape of a value, so fields are read from objects that have them.
    #[derive(Clone, Debug, PartialEq)]
    enum Shape {
        Int,
        Object(Vec<Shape>),
    }

    struct Generator {
        rng: Rng,
        vars: Vec<VarInfo>,
        shapes: Vec<Shape>,
        next_join: u32,
    }

    #[derive(Clone)]
    struct Scope {
        vars: Vec<Var>,
        /// Join points in scope with their parameter shapes. Loops are
        /// generated separately, so jumps here never go backwards.
        joins: Vec<(JoinId, Vec<Shape>)>,
    }

    impl Generator {
        fn var(&mut self, shape: Shape) -> Var {
            let var = Var(self.vars.len() as u32);
            let repr = match &shape {
                Shape::Int => Repr::Immediate,
                Shape::Object(_) if self.rng.chance(50) => Repr::Any,
                Shape::Object(_) => Repr::Boxed,
            };
            self.vars.push(VarInfo { name: None, repr });
            self.shapes.push(shape);
            var
        }

        fn shape(&self, var: Var) -> Shape {
            self.shapes[var.0 as usize].clone()
        }

        fn with_shape(&self, scope: &Scope, shape: &Shape) -> Vec<Var> {
            scope
                .vars
                .iter()
                .copied()
                .filter(|var| &self.shape(*var) == shape)
                .collect()
        }

        fn objects(&self, scope: &Scope) -> Vec<Var> {
            scope
                .vars
                .iter()
                .copied()
                .filter(|var| matches!(self.shape(*var), Shape::Object(_)))
                .collect()
        }

        fn ints(&self, scope: &Scope) -> Vec<Var> {
            self.with_shape(scope, &Shape::Int)
        }

        fn stmt(&mut self, scope: &Scope, fuel: u32) -> Stmt {
            if fuel == 0 {
                return self.terminal(scope);
            }
            match self.rng.below(12) {
                0..=5 => self.let_(scope, fuel),
                6 => {
                    let objects = self.objects(scope);
                    if objects.is_empty() {
                        return self.let_(scope, fuel);
                    }
                    let value = self.rng.pick(&objects);
                    let cases = (0..self.rng.below(3))
                        .map(|key| (key as i64, self.stmt(scope, fuel / 2)))
                        .collect();
                    Stmt::Switch {
                        value,
                        on: SwitchOn::Tag,
                        cases,
                        default: Box::new(self.stmt(scope, fuel / 2)),
                    }
                }
                7 => {
                    let ints = self.ints(scope);
                    let condition = self.var(Shape::Int);
                    let (a, b) = (self.rng.pick(&ints), self.rng.pick(&ints));
                    let mut inner = scope.clone();
                    inner.vars.push(condition);
                    Stmt::Let {
                        var: condition,
                        expr: Expr::Prim {
                            op: PrimOp::IntLt,
                            args: vec![a, b],
                        },
                        body: Box::new(Stmt::If {
                            condition,
                            then: Box::new(self.stmt(&inner, fuel / 2)),
                            otherwise: Box::new(self.stmt(&inner, fuel / 2)),
                        }),
                    }
                }
                8 | 9 => self.join(scope, fuel),
                10 => self.loop_(scope, fuel),
                _ => self.terminal(scope),
            }
        }

        fn terminal(&mut self, scope: &Scope) -> Stmt {
            if !scope.joins.is_empty() && self.rng.chance(60) {
                let (id, shapes) = self.rng.pick(&scope.joins);
                let args: Option<Vec<Var>> = shapes
                    .iter()
                    .map(|shape| {
                        let candidates = self.with_shape(scope, shape);
                        (!candidates.is_empty()).then(|| self.rng.pick(&candidates))
                    })
                    .collect();
                if let Some(args) = args {
                    return Stmt::Jump { id, args };
                }
            }
            if self.rng.chance(3) {
                return Stmt::Panic {
                    kind: nir::PanicKind::Todo,
                    message: None,
                    function: "f".into(),
                    line: 1,
                };
            }
            Stmt::Return(self.rng.pick(&scope.vars))
        }

        fn let_(&mut self, scope: &Scope, fuel: u32) -> Stmt {
            let (expr, shape) = self.expr(scope);
            let var = self.var(shape);
            let mut inner = scope.clone();
            inner.vars.push(var);
            Stmt::Let {
                var,
                expr,
                body: Box::new(self.stmt(&inner, fuel - 1)),
            }
        }

        fn expr(&mut self, scope: &Scope) -> (Expr, Shape) {
            let objects = self.objects(scope);
            loop {
                match self.rng.below(10) {
                    0 => return (Expr::Int(self.rng.below(5) as i64), Shape::Int),
                    1 | 2 => {
                        let fields: Vec<Var> = (0..1 + self.rng.below(3))
                            .map(|_| self.rng.pick(&scope.vars))
                            .collect();
                        let shapes = fields.iter().map(|var| self.shape(*var)).collect();
                        let tag = self.rng.below(3) as u32;
                        return (
                            Expr::Construct {
                                tag,
                                fields,
                                raw: 0,
                            },
                            Shape::Object(shapes),
                        );
                    }
                    3 if !objects.is_empty() => {
                        let object = self.rng.pick(&objects);
                        let Shape::Object(fields) = self.shape(object) else {
                            unreachable!()
                        };
                        let index = self.rng.below(fields.len());
                        let expr = Expr::Field {
                            object,
                            index: index as u32,
                            layout: ObjectLayout::fields(fields.len() as u32),
                        };
                        return (expr, fields[index].clone());
                    }
                    4 => {
                        let var = self.rng.pick(&scope.vars);
                        return (Expr::Var(var), self.shape(var));
                    }
                    5 => {
                        let var = self.rng.pick(&scope.vars);
                        let call = Expr::Call {
                            symbol: "t.id".into(),
                            args: vec![var],
                        };
                        return (call, self.shape(var));
                    }
                    6 => {
                        let a = self.rng.pick(&scope.vars);
                        let b = self.rng.pick(&scope.vars);
                        let call = Expr::Call {
                            symbol: "t.pair".into(),
                            args: vec![a, b],
                        };
                        return (call, Shape::Object(vec![self.shape(a), self.shape(b)]));
                    }
                    7 => {
                        // `t.pair_via_closure` makes a closure capturing
                        // the first value and calls it with the second.
                        let captured = self.rng.pick(&scope.vars);
                        let arg = self.rng.pick(&scope.vars);
                        let shape = Shape::Object(vec![self.shape(arg), self.shape(captured)]);
                        let call = Expr::Call {
                            symbol: "t.pair_via_closure".into(),
                            args: vec![captured, arg],
                        };
                        return (call, shape);
                    }
                    9 => {
                        // Consumes a value, returns an Int.
                        let var = self.rng.pick(&scope.vars);
                        let call = Expr::Call {
                            symbol: "t.forget".into(),
                            args: vec![var],
                        };
                        return (call, Shape::Int);
                    }
                    8 => {
                        let a = self.rng.pick(&scope.vars);
                        let b = self.rng.pick(&scope.vars);
                        return (
                            Expr::Prim {
                                op: PrimOp::Eq,
                                args: vec![a, b],
                            },
                            Shape::Int,
                        );
                    }
                    _ => {}
                }
            }
        }

        /// `join j(params) { body } rest`, where `rest` may jump to `j`.
        fn join(&mut self, scope: &Scope, fuel: u32) -> Stmt {
            let id = JoinId(self.next_join);
            self.next_join += 1;
            let mut body_scope = scope.clone();
            let mut shapes = vec![];
            let params: Vec<Var> = (0..self.rng.below(3))
                .map(|_| {
                    let like = self.rng.pick(&scope.vars);
                    let shape = self.shape(like);
                    shapes.push(shape.clone());
                    self.var(shape)
                })
                .collect();
            body_scope.vars.extend(params.iter().copied());
            let body = self.stmt(&body_scope, fuel / 2);
            let mut rest_scope = scope.clone();
            rest_scope.joins.push((id, shapes));
            let rest = self.stmt(&rest_scope, fuel / 2);
            Stmt::Join {
                id,
                params,
                body: Box::new(body),
                rest: Box::new(rest),
            }
        }

        /// A counting loop: `join j(i, acc) { if i > 0 { ..; jump j(i - 1,
        /// acc') } else { .. } } jump j(n, x)`.
        fn loop_(&mut self, scope: &Scope, fuel: u32) -> Stmt {
            let id = JoinId(self.next_join);
            self.next_join += 1;
            let acc_init = self.rng.pick(&scope.vars);
            let acc_shape = self.shape(acc_init);
            let i = self.var(Shape::Int);
            let acc = self.var(acc_shape.clone());
            let zero = self.var(Shape::Int);
            let more = self.var(Shape::Int);
            let one = self.var(Shape::Int);
            let next = self.var(Shape::Int);
            let mut inner = scope.clone();
            inner.vars.extend([i, acc, zero, more, one, next]);
            // The loop body: some lets, then the jump back with an
            // accumulator of the same shape.
            let mut lets = vec![];
            let mut body_scope = inner.clone();
            for _ in 0..self.rng.below(3) {
                let (expr, shape) = self.expr(&body_scope);
                let var = self.var(shape);
                body_scope.vars.push(var);
                lets.push((var, expr));
            }
            let candidates = self.with_shape(&body_scope, &acc_shape);
            let new_acc = self.rng.pick(&candidates);
            let mut again = Stmt::Jump {
                id,
                args: vec![next, new_acc],
            };
            for (var, expr) in lets.into_iter().rev() {
                again = Stmt::Let {
                    var,
                    expr,
                    body: Box::new(again),
                };
            }
            let mut exit_scope = inner.clone();
            exit_scope.vars.retain(|var| *var != one && *var != next);
            let exit = self.stmt(&exit_scope, fuel / 2);
            let body = Stmt::Let {
                var: zero,
                expr: Expr::Int(0),
                body: Box::new(Stmt::Let {
                    var: more,
                    expr: Expr::Prim {
                        op: PrimOp::IntGt,
                        args: vec![i, zero],
                    },
                    body: Box::new(Stmt::If {
                        condition: more,
                        then: Box::new(Stmt::Let {
                            var: one,
                            expr: Expr::Int(1),
                            body: Box::new(Stmt::Let {
                                var: next,
                                expr: Expr::Prim {
                                    op: PrimOp::IntSub,
                                    args: vec![i, one],
                                },
                                body: Box::new(again),
                            }),
                        }),
                        otherwise: Box::new(exit),
                    }),
                }),
            };
            let count = self.var(Shape::Int);
            let mut rest_scope = scope.clone();
            rest_scope.vars.push(count);
            Stmt::Join {
                id,
                params: vec![i, acc],
                body: Box::new(body),
                rest: Box::new(Stmt::Let {
                    var: count,
                    expr: Expr::Int(self.rng.below(4) as i64),
                    body: Box::new(Stmt::Jump {
                        id,
                        args: vec![count, acc_init],
                    }),
                }),
            }
        }
    }

    const HELPERS: &str = r#"
module t

fn "t.id"(v0:x) {
  return v0
}

fn "t.pair"(v0:a, v1:b) {
  let v2* = #0(v0, v1)
  return v2
}

fn "t.pair_with$1"(v0:closure*, v1:x) {
  let v2:captured = v0.0 (closure/1)
  let v3* = #0(v1, v2)
  return v3
}

fn "t.forget"(v0:x) {
  let v1! = 0
  return v1
}

fn "t.pair_via_closure"(v0:captured, v1:x) {
  let v2* = closure "t.pair_with$1"[v0]
  let v3* = call_closure v2(v1)
  return v3
}
"#;

    fn program_for(seed: u64) -> Module {
        let mut generator = Generator {
            rng: Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
            vars: vec![],
            shapes: vec![],
            next_join: 0,
        };
        // Start with an Int, a boxed Int and a pair.
        let a = generator.var(Shape::Int);
        let b = generator.var(Shape::Object(vec![Shape::Int]));
        let c = generator.var(Shape::Object(vec![
            Shape::Object(vec![Shape::Int]),
            Shape::Int,
        ]));
        let scope = Scope {
            vars: vec![a, b, c],
            joins: vec![],
        };
        let body = generator.stmt(&scope, 14);
        let body = Stmt::Let {
            var: a,
            expr: Expr::Int(1),
            body: Box::new(Stmt::Let {
                var: b,
                expr: Expr::Construct {
                    tag: 0,
                    fields: vec![a],
                    raw: 0,
                },
                body: Box::new(Stmt::Let {
                    var: c,
                    expr: Expr::Construct {
                        tag: 1,
                        fields: vec![b, a],
                        raw: 0,
                    },
                    body: Box::new(body),
                }),
            }),
        };
        let mut module = parse(HELPERS);
        module.functions.push(Function {
            symbol: "t.main".into(),
            linkage: Linkage::Public,
            params: vec![],
            vars: generator.vars,
            body,
            line: 1,
            borrowed: vec![],
            borrowed_return: None,
            lent: vec![],
        });
        module
    }

    #[test]
    fn random_programs() {
        let mut ran = 0;
        for seed in 0..600 {
            let module = program_for(seed);
            if let Err(errors) = validate::module(&module, Phase::BeforeRc) {
                panic!(
                    "seed {seed}: bad program:\n{}\n\n{module}",
                    errors.join("\n")
                );
            }
            // Without reference counting nothing is freed, so this is the
            // expected result (it leaks, which `call` does not check).
            let expected = {
                let mut program = program(std::slice::from_ref(&module));
                program
                    .call("t.main", vec![])
                    .map(|word| program.render(word))
            };
            let module = rc::module(module);
            if let Err(errors) = validate::module(&module, Phase::AfterRc) {
                panic!(
                    "seed {seed}: invalid rc:\n{}\n\n{module}",
                    errors.join("\n")
                );
            }
            match (run(&module, "t.main"), expected) {
                (Ok(got), Ok(expected)) => {
                    assert_eq!(got, expected, "seed {seed}:\n{module}");
                    ran += 1;
                }
                (Err(InterpError::Panic { .. }), Err(InterpError::Panic { .. })) => {}
                (got, expected) => {
                    panic!("seed {seed}: got {got:?}, expected {expected:?}\n\n{module}")
                }
            }
        }
        assert!(ran > 400, "only {ran} programs returned");
    }
}
