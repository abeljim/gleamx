//! Tests of `reuse`: hand-written NIR, through `reuse` and `rc`, the result
//! snapshotted, validated, and run in the interpreter (which checks for
//! leaks and use after free, and that a reused object is a reset one).

use super::nir_text::parse;
use super::rc::run;
use crate::native::validate::{self, Phase};
use crate::native::{nir, rc, reuse};

/// Parses NIR, then runs `reuse` and `rc`, checking each step.
fn compile(src: &str) -> (nir::Module, nir::Module) {
    let module = parse(src);
    if let Err(errors) = validate::module(&module, Phase::BeforeRc) {
        panic!("invalid input:\n{}\n\n{module}", errors.join("\n"));
    }
    let reused = reuse::module(module);
    if let Err(errors) = validate::module(&reused, Phase::BeforeRc) {
        panic!("invalid reuse:\n{}\n\n{reused}", errors.join("\n"));
    }
    assert_eq!(parse(&reused.to_string()), reused);
    let counted = rc::module(reused.clone());
    if let Err(errors) = validate::module(&counted, Phase::AfterRc) {
        panic!("invalid rc:\n{}\n\n{counted}", errors.join("\n"));
    }
    assert_eq!(parse(&counted.to_string()), counted);
    (reused, counted)
}

/// Snapshots `reuse` and `rc` of `src`, then runs `t.main` and checks its
/// result.
macro_rules! assert_reuse {
    ($src:expr, $expected:expr $(,)?) => {{
        let (reused, counted) = compile($src);
        let output = format!(
            "----- BEFORE\n{}\n----- AFTER REUSE\n{reused}\n----- AFTER RC\n{counted}",
            $src.trim()
        );
        insta::assert_snapshot!(insta::internals::AutoName, output, $src);
        assert_eq!(run(&counted, "t.main"), Ok(String::from($expected)));
    }};
}

/// `map(list, fn(x) { #(x) })`, on a unique list (its cells are reused) and
/// on a shared one (left intact).
#[test]
fn map_reuses_unique_cells() {
    assert_reuse!(
        r#"
module t

fn "t.map"(v0:list) {
  switch tag v0 {
    1 ->
      let v1:x = v0.0 (fields/2)
      let v2:rest = v0.1 (fields/2)
      let v3* = #0(v1)
      let v4 = call "t.map"(v2)
      let v5 = #1(v3, v4)
      return v5
    _ ->
      let v6 = #0
      return v6
  }
}

fn "t.main"() {
  let v0! = 1
  let v1! = 2
  let v2 = #0
  let v3 = #1(v1, v2)
  let v4 = #1(v0, v3)
  let v5 = call "t.map"(v4)
  let v6 = #1(v1, v2)
  let v7 = #1(v0, v6)
  let v8 = call "t.map"(v7)
  let v9* = #0(v5, v8, v7)
  return v9
}
"#,
        "#0(#1(#0(1), #1(#0(2), 0)), #1(#0(1), #1(#0(2), 0)), #1(1, #1(2, 0)))"
    );
}

/// The reset is where the object dies on each path: in the branch that no
/// longer uses it, and after the last use in the other.
#[test]
fn reset_per_branch() {
    assert_reuse!(
        r#"
module t

fn "t.f"(v0:pair*, v1:flag!) {
  let v2:a = v0.0 (fields/2)
  if v1 {
    let v3* = #0(v2, v2)
    return v3
  } else {
    let v4:b = v0.1 (fields/2)
    let v5* = #0(v0, v4)
    let v6* = #0(v5, v2)
    return v6
  }
}

fn "t.main"() {
  let v0! = 1
  let v1! = 2
  let v2* = #0(v0, v1)
  let v3! = #1
  let v4 = call "t.f"(v2, v3)
  let v5* = #0(v0, v1)
  let v6! = #0
  let v7 = call "t.f"(v5, v6)
  let v8* = #0(v4, v7)
  return v8
}
"#,
        "#0(#0(1, 1), #0(#0(#0(1, 2), 2), 1))"
    );
}

/// No construct of the same size follows: no reset.
#[test]
fn no_reset_without_a_construct_of_the_same_size() {
    assert_reuse!(
        r#"
module t

fn "t.f"(v0:pair*) {
  let v1:a = v0.0 (fields/2)
  let v2* = #0(v1)
  return v2
}

fn "t.main"() {
  let v0! = 1
  let v1* = #0(v0, v0)
  let v2* = call "t.f"(v1)
  return v2
}
"#,
        "#0(1)"
    );
}

/// A join point's body uses the object: no reset before the jump.
#[test]
fn no_reset_when_a_join_point_uses_the_object() {
    assert_reuse!(
        r#"
module t

fn "t.f"(v0:pair*, v1:flag!) {
  let v2:a = v0.0 (fields/2)
  join j0(v3:x) {
    let v4:b = v0.1 (fields/2)
    let v5* = #0(v3, v4)
    return v5
  }
  if v1 {
    let v6* = #0(v2, v2)
    jump j0(v6)
  } else {
    jump j0(v2)
  }
}

fn "t.main"() {
  let v0! = 1
  let v1! = 2
  let v2* = #0(v0, v1)
  let v3! = #1
  let v4 = call "t.f"(v2, v3)
  return v4
}
"#,
        "#0(#0(1, 1), 2)"
    );
}

/// The layout of a field read is a lower bound (records of other modules):
/// here the object has 3 fields, so the construct of 2 cannot use its
/// memory and allocates, freeing the token's.
#[test]
fn reuse_checks_the_field_count() {
    assert_reuse!(
        r#"
module t

fn "t.f"(v0:triple*) {
  let v1:a = v0.0 (fields/2)
  let v2:b = v0.1 (fields/2)
  let v3* = #0(v2, v1)
  return v3
}

fn "t.main"() {
  let v0! = 1
  let v1! = 2
  let v2! = 3
  let v3* = #0(v0, v1, v2)
  let v4* = call "t.f"(v3)
  return v4
}
"#,
        "#0(2, 1)"
    );
}

/// A token unused on a path (here the one that panics) is fine, and the
/// object's fields stay valid after the reset because they are dupped.
#[test]
fn fields_outlive_the_reset() {
    assert_reuse!(
        r#"
module t

fn "t.f"(v0:pair*) {
  let v1:a* = v0.0 (fields/2)
  let v2:b* = v0.1 (fields/2)
  let v3* = #0(v2, v1)
  let v4* = #0(v1, v3)
  return v4
}

fn "t.main"() {
  let v0* = "a"
  let v1* = "b"
  let v2* = #0(v0, v1)
  let v3* = call "t.f"(v2)
  return v3
}
"#,
        r#"#0("a", #0("b", "a"))"#
    );
}

/// A record with raw `Float` fields rebuilt with the same layout reuses its
/// memory; the raw fields are read without dups and are not kept by the
/// reset (they are not counted), the word field is.
#[test]
fn raw_fields_reuse_the_same_layout() {
    assert_reuse!(
        r#"
module t

fn "t.step"(v0:p*) {
  let v1:x% = v0.0 (fields/3 raw[0, 2])
  let v2:name* = v0.1 (fields/3 raw[0, 2])
  let v3:mass% = v0.2 (fields/3 raw[0, 2])
  let v4% = 0.5
  let v5% = float_add(v1, v4)
  let v6* = #0 raw[0, 2](v5, v2, v3)
  return v6
}

fn "t.main"() {
  let v0% = 1.0
  let v1* = "p"
  let v2% = 2.0
  let v3* = #0 raw[0, 2](v0, v1, v2)
  let v4* = call "t.step"(v3)
  let v5* = call "t.step"(v4)
  return v5
}
"#,
        r#"#0(2.0, "p", 2.0)"#
    );
}

/// No reuse for a construct of as many fields but other raw fields.
#[test]
fn raw_fields_no_reuse_for_another_layout() {
    assert_reuse!(
        r#"
module t

fn "t.f"(v0:p*) {
  let v1:x% = v0.0 (fields/3 raw[0, 2])
  let v2:name* = v0.1 (fields/3 raw[0, 2])
  let v3:mass% = v0.2 (fields/3 raw[0, 2])
  let v4* = float_box(v3)
  let v5* = #1 raw[0](v1, v2, v4)
  return v5
}

fn "t.main"() {
  let v0% = 1.0
  let v1* = "p"
  let v2% = 2.0
  let v3* = #0 raw[0, 2](v0, v1, v2)
  let v4* = call "t.f"(v3)
  return v4
}
"#,
        r#"#1(1.0, "p", 2.0)"#
    );
}

/// A field used after its object's reset is not lent (the reset of a
/// unique object frees its fields): it is kept by the reset instead.
#[test]
fn field_used_after_a_reset_is_kept() {
    assert_reuse!(
        r#"
module t

fn "t.inc"(v0:pair*) {
  let v1:a = v0.0 (fields/2)
  let v2:b = v0.1 (fields/2)
  let v3! = 1
  let v4 = int_add(v1, v3)
  let v5* = #0(v4, v2)
  return v5
}

fn "t.main"() {
  let v0! = 1
  let v1* = #0(v0)
  let v2* = #0(v0, v1)
  let v3* = call "t.inc"(v2)
  let v4* = #0(v0, v1)
  let v5* = call "t.inc"(v4)
  let v6* = #0(v3, v5, v4)
  return v6
}
"#,
        "#0(#0(2, #0(1)), #0(2, #0(1)), #0(1, #0(1)))"
    );
}
