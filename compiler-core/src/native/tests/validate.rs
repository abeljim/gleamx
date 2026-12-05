//! Tests of the NIR validator.

use super::nir_text::parse;
use crate::native::validate::{self, Phase};

fn errors(src: &str, phase: Phase) -> Vec<String> {
    match validate::module(&parse(src), phase) {
        Ok(()) => vec![],
        Err(errors) => errors,
    }
}

#[track_caller]
fn assert_errors(src: &str, phase: Phase, expected: &[&str]) {
    assert_eq!(errors(src, phase), expected);
}

#[test]
fn valid_before_and_after_rc() {
    let src = r#"
module t
fn "t.f"(v0:x*, v1:n!) {
  let v2* = #0(v0, v1)
  return v2
}
"#;
    assert_errors(src, Phase::BeforeRc, &[]);
    assert_errors(src, Phase::AfterRc, &[]);
}

#[test]
fn dup_and_drop_before_rc() {
    assert_errors(
        r#"
module t
fn "t.f"(v0:x*) {
  dup v0
  drop v0
  return v0
}
"#,
        Phase::BeforeRc,
        &["t.f: dup of v0 before rc", "t.f: drop of v0 before rc"],
    );
}

#[test]
fn defined_twice() {
    assert_errors(
        r#"
module t
fn "t.f"(v0:x!) {
  let v1! = 1
  let v1! = 2
  return v1
}
"#,
        Phase::BeforeRc,
        &["t.f: v1 is defined twice"],
    );
}

#[test]
fn used_out_of_scope() {
    assert_errors(
        r#"
module t
fn "t.f"(v0:c!) {
  join j0() {
    return v1
  }
  if v0 {
    let v1! = 1
    jump j0()
  } else {
    return v1
  }
}
"#,
        Phase::BeforeRc,
        &[
            "t.f: v1 is used out of scope",
            "t.f: v1 is used out of scope",
        ],
    );
}

#[test]
fn join_param_out_of_scope_in_rest() {
    assert_errors(
        r#"
module t
fn "t.f"() {
  join j0(v0:x!) {
    return v0
  }
  return v0
}
"#,
        Phase::BeforeRc,
        &["t.f: v0 is used out of scope"],
    );
}

#[test]
fn jumps() {
    assert_errors(
        r#"
module t
fn "t.f"(v0:x!) {
  join j0(v1:a!) {
    jump j1(v1)
  }
  join j1(v2:b!) {
    jump j0(v2, v2)
  }
  jump j2()
}
"#,
        Phase::BeforeRc,
        &[
            "t.f: jump to j1 which is not in scope",
            "t.f: jump to j0 with 2 arguments, it takes 1",
            "t.f: jump to j2 which is not in scope",
        ],
    );
}

#[test]
fn join_defined_twice() {
    assert_errors(
        r#"
module t
fn "t.f"(v0:x!) {
  join j0() {
    return v0
  }
  join j0() {
    return v0
  }
  jump j0()
}
"#,
        Phase::BeforeRc,
        &["t.f: join point j0 is defined twice"],
    );
}

#[test]
fn expressions() {
    assert_errors(
        r#"
module t
external ext/1 from "ffi.c"
fn "t.f"(v0:x!) {
  let v1! = int_add(v0)
  let v2! = call "t.f"(v0, v0)
  let v3! = call_external "ext"(v0, v0)
  let v4! = call_external "missing"(v0)
  let v5* = #0(v0)
  let v6! = v5.1 (fields/1)
  return v6
}
"#,
        Phase::BeforeRc,
        &[
            "t.f: int_add with 1 arguments, it takes 2",
            "t.f: call to t.f with 2 arguments, it takes 1",
            "t.f: call to external ext with 2 arguments, it takes 1",
            "t.f: call to undeclared external missing",
            "t.f: field 1 of v5 with layout of 1 fields",
        ],
    );
}

#[test]
fn construct_without_fields() {
    let mut module = parse(
        r#"
module t
fn "t.f"(v0:x!) {
  let v1* = #0(v0)
  return v1
}
"#,
    );
    let crate::native::nir::Stmt::Let { expr, .. } = &mut module.functions[0].body else {
        panic!("not a let")
    };
    *expr = crate::native::nir::Expr::Construct {
        tag: 0,
        fields: vec![],
        raw: 0,
    };
    assert_eq!(
        validate::module(&module, Phase::BeforeRc),
        Err(vec!["t.f: construct without fields".into()])
    );
}

#[test]
fn switch_keys() {
    assert_errors(
        r#"
module t
fn "t.f"(v0:x!) {
  switch int v0 {
    1 ->
      return v0
    1 ->
      return v0
    _ ->
      return v0
  }
}
"#,
        Phase::BeforeRc,
        &["t.f: switch on v0 has case 1 twice"],
    );
}

#[test]
fn variable_not_in_table() {
    let mut module = parse(
        r#"
module t
fn "t.f"(v0:x!) {
  return v0
}
"#,
    );
    module.functions[0].body = crate::native::nir::Stmt::Return(crate::native::nir::Var(7));
    assert_eq!(
        validate::module(&module, Phase::BeforeRc),
        Err(vec!["t.f: v7 is not in the variable table".into()])
    );
}

#[test]
fn function_defined_twice() {
    assert_errors(
        r#"
module t
fn "t.f"(v0:x!) {
  return v0
}
fn "t.f"(v0:x!) {
  return v0
}
"#,
        Phase::BeforeRc,
        &["function t.f is defined twice"],
    );
}

// --- Linearity --------------------------------------------------------------

#[test]
fn linearity_leak_and_double_use() {
    assert_errors(
        r#"
module t
fn "t.f"(v0:x*, v1:y*) {
  let v2* = #0(v0, v0)
  return v2
}
"#,
        Phase::AfterRc,
        &[
            "t.f: v0 is consumed but not owned",
            "t.f: v1 has 1 references at return, expected 0",
        ],
    );
}

#[test]
fn borrowed_field_must_be_dupped() {
    assert_errors(
        r#"
module t
fn "t.f"(v0:x*) {
  let v1 = v0.0 (fields/1)
  drop v0
  return v1
}
"#,
        Phase::AfterRc,
        &["t.f: v1 is returned but is a borrowed field"],
    );
}

#[test]
fn borrowed_field_read_after_its_object_is_dropped() {
    assert_errors(
        r#"
module t
fn "t.f"(v0:x*) {
  let v1 = v0.0 (fields/1)
  drop v0
  dup v1
  return v1
}
"#,
        Phase::AfterRc,
        &[
            "t.f: dup of v1 which is not alive",
            "t.f: v1 is returned but is a borrowed field",
        ],
    );
}

#[test]
fn borrowed_field_read_while_its_object_is_alive() {
    assert_errors(
        r#"
module t
fn "t.f"(v0:x*) {
  let v1 = v0.0 (fields/1)
  let v2 = v1.0 (fields/1)
  dup v2
  drop v0
  return v2
}
"#,
        Phase::AfterRc,
        &[],
    );
}

#[test]
fn immediates_are_not_counted() {
    assert_errors(
        r#"
module t
fn "t.f"(v0:x!, v1:unused!) {
  let v2* = #0(v0, v0)
  drop v0
  return v2
}
"#,
        Phase::AfterRc,
        &["t.f: drop of immediate v0"],
    );
}

#[test]
fn join_body_owns_params_and_free_variables() {
    let src = r#"
module t
fn "t.f"(v0:x*, v1:y*) {
  join j0(v2:a*, v3:unused*) {
    drop v3
    let v4* = #0(v2, v1)
    return v4
  }
  dup v0
  jump j0(v0, v0)
}
"#;
    assert_errors(src, Phase::AfterRc, &[]);
}

#[test]
fn join_body_leaks_a_param() {
    assert_errors(
        r#"
module t
fn "t.f"(v0:x*) {
  join j0(v1:a*, v2:unused*) {
    return v1
  }
  dup v0
  jump j0(v0, v0)
}
"#,
        Phase::AfterRc,
        &["t.f: v2 has 1 references at return, expected 0"],
    );
}

#[test]
fn loop_must_hand_over_free_variables() {
    assert_errors(
        r#"
module t
fn "t.f"(v0:s*, v1:n!) {
  join j0(v2:i!) {
    let v3! = 0
    let v4! = int_gt(v2, v3)
    if v4 {
      let v5! = 1
      let v6! = int_sub(v2, v5)
      drop v0
      jump j0(v6)
    } else {
      return v0
    }
  }
  jump j0(v1)
}
"#,
        Phase::AfterRc,
        &["t.f: v0 has 0 references at jump to j0, expected 1"],
    );
}

#[test]
fn panic_may_leak() {
    assert_errors(
        r#"
module t
fn "t.f"(v0:x*, v1:m*) {
  panic in f line 1 message v1
}
"#,
        Phase::AfterRc,
        &[],
    );
}

#[test]
fn unboxed_floats_and_words_are_not_mixed() {
    assert_errors(
        r#"
module t
fn "t.g"(v0:x%) {
  return v0
}
fn "t.f"(v0:x%, v1:boxed*) {
  let v2% = float_add(v0, v1)
  let v3* = #0(v0)
  let v4* = float_unbox(v1)
  let v5 = call "t.g"(v1)
  let v6* = v0
  let v7* = bits[float(v1, v5) big]
  join j0(v8%) {
    return v8
  }
  if v0 {
    jump j0(v1)
  } else {
    return v1
  }
}
"#,
        Phase::BeforeRc,
        &[
            "t.f: bit array float segment v1 is Boxed",
            "t.f: float_add v1 is not an unboxed Float",
            "t.f: field v0 is not a word",
            "t.f: result v4 is not an unboxed Float",
            "t.f: argument to t.g v1 is not an unboxed Float",
            "t.f: moved v0 is not a word",
            "t.f: condition v0 is not a word",
            "t.f: argument to j0 v1 is not an unboxed Float",
            "t.f: returns v1 but also returns unboxed Floats",
        ],
    );
}

#[test]
fn raw_fields_are_unboxed_floats() {
    // A raw field holds an unboxed `Float`: constructed from one, read into
    // one, and only for fields within the object.
    assert_errors(
        r#"
module t
const "t.c" = #0 raw[0](1, 2.5)
const "t.d" = #0 raw[2](1.5, 2.5)
fn "t.f"(v0:x%, v1:boxed*) {
  let v2* = #0 raw[0](v1, v0)
  let v3* = v2.0 (fields/2 raw[0])
  let v4% = v2.1 (fields/2 raw[0])
  let v5* = #0 raw[3](v1, v1)
  let v6* = v2.0 (fields/1 raw[1])
  return v6
}
"#,
        Phase::BeforeRc,
        &[
            "constant t.c: raw field 0 is not a Float",
            "constant t.d: raw fields 0x4 beyond 2 fields",
            "t.f: construct with raw fields 0x8 beyond its 2 fields",
            "t.f: field 0 of v2 with raw fields 0x2 beyond its 1 fields",
            "t.f: field v1 is not an unboxed Float",
            "t.f: field v0 is not a word",
            "t.f: result v3 is not an unboxed Float",
        ],
    );
}
