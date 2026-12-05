//! Tests of `borrow`: hand-written NIR, through `borrow` and `rc`, the
//! result snapshotted, validated, and run in the interpreter (which checks
//! for leaks and use after free).

use super::nir_text::parse;
use super::rc::run;
use crate::native::validate::{self, Phase};
use crate::native::{borrow, nir, rc};

/// Parses NIR, then runs `borrow` and `rc`, checking each step.
fn compile(src: &str) -> nir::Module {
    let module = parse(src);
    if let Err(errors) = validate::module(&module, Phase::BeforeRc) {
        panic!("invalid input:\n{}\n\n{module}", errors.join("\n"));
    }
    let borrowed = borrow::module(module);
    if let Err(errors) = validate::module(&borrowed, Phase::BeforeRc) {
        panic!("invalid borrow:\n{}\n\n{borrowed}", errors.join("\n"));
    }
    assert_eq!(parse(&borrowed.to_string()), borrowed);
    let counted = rc::module(borrowed);
    if let Err(errors) = validate::module(&counted, Phase::AfterRc) {
        panic!("invalid rc:\n{}\n\n{counted}", errors.join("\n"));
    }
    assert_eq!(parse(&counted.to_string()), counted);
    counted
}

/// Snapshots `borrow` and `rc` of `src`, then runs `t.main` and checks its
/// result.
macro_rules! assert_borrow {
    ($src:expr, $expected:expr $(,)?) => {{
        let counted = compile($src);
        let output = format!(
            "----- BEFORE\n{}\n----- AFTER BORROW AND RC\n{counted}",
            $src.trim()
        );
        insta::assert_snapshot!(insta::internals::AutoName, output, $src);
        assert_eq!(run(&counted, "t.main"), Ok(String::from($expected)));
    }};
}

/// A read-only traversal borrows its list: the worker neither dups nor
/// drops the cells, and its recursion stays a tail call. Its accumulator is
/// consumed, so owned.
#[test]
fn traversal_borrows_its_list() {
    assert_borrow!(
        r#"
module t

fn "t.count"(v0:list, v1:acc) {
  switch tag v0:list {
    1 ->
      let v2:rest = v0.1 (fields/2)
      let v3* = #0(v1)
      let v4 = call "t.count"(v2, v3)
      return v4
    _ ->
      return v1
  }
}

fn "t.main"() {
  let v0! = 1
  let v1 = #0
  let v2 = #1(v0, v1)
  let v3 = #1(v0, v2)
  let v4 = #0
  let v5 = call "t.count"(v3, v4)
  let v6* = #0(v5, v3)
  return v6
}
"#,
        "#0(#0(#0(0)), #1(1, #1(1, 0)))"
    );
}

/// Passing an owned value to a borrowed parameter in a tail call would
/// need a drop after the call: the parameter is owned instead.
#[test]
fn tail_call_with_an_owned_argument_owns_the_parameter() {
    assert_borrow!(
        r#"
module t

external string_length/1 from "ffi.c"

fn "t.length"(v0:s*) {
  let v1 = call_external "string_length"(v0)
  return v1
}

fn "t.f"(v0:a*, v1:b*) {
  let v2* = string_concat(v0, v1)
  let v3 = call "t.length"(v2)
  return v3
}

fn "t.main"() {
  let v0* = "ab"
  let v1* = "c"
  let v2 = call "t.f"(v0, v1)
  let v3* = #0(v2, v0)
  return v3
}
"#,
        r#"#0(3, "ab")"#
    );
}

/// A parameter returned, stored or reset is owned; one only read is
/// borrowed, even when the function is used as a value (through its owned
/// wrapper).
#[test]
fn consumed_parameters_are_owned() {
    assert_borrow!(
        r#"
module t

external string_length/1 from "ffi.c"

fn "t.pick"(v0:a*, v1:b*, v2:flag!) {
  let v3 = call_external "string_length"(v1)
  if v2 {
    return v0
  } else {
    let v4* = #0(v0, v3)
    return v4
  }
}

fn "t.main"() {
  let v0* = "a"
  let v1* = "bc"
  let v2! = #1
  let v3* = call "t.pick"(v0, v1, v2)
  let v4! = #0
  let v5* = call "t.pick"(v0, v1, v4)
  let v6* = fn "t.pick"/3
  let v7* = call_closure v6(v0, v1, v2)
  let v8* = #0(v3, v5, v7)
  return v8
}
"#,
        r#"#0("a", #0("a", 2), "a")"#
    );
}

/// A getter returns a field of its borrowed parameter without a reference:
/// the first call's result is only read (lent from the argument), the
/// second one's is consumed (dupped after the call). The public wrapper
/// dups the result before dropping the argument.
#[test]
fn getter_returns_a_borrowed_field() {
    assert_borrow!(
        r#"
module t

fn "t.first"(v0:pair*) {
  let v1:a = v0.0 (fields/2)
  return v1
}

fn "t.main"() {
  let v0! = 1
  let v1! = 2
  let v2* = #0(v0, v1)
  let v3* = #0(v2, v1)
  let v4* = call "t.first"(v3)
  let v5 = v4.0 (fields/2)
  let v6 = int_add(v5, v5)
  let v7* = call "t.first"(v3)
  let v8* = #0(v6, v7)
  return v8
}
"#,
        "#0(2, #0(1, 2))"
    );
}

/// A recursive search returns a borrowed element (or a static value): its
/// recursion stays a tail call, with nothing to drop or dup.
#[test]
fn search_returns_a_borrowed_element() {
    assert_borrow!(
        r#"
module t

fn "t.last"(v0:list) {
  switch tag v0 {
    1 ->
      let v1:rest = v0.1 (fields/2)
      switch tag v1 {
        1 ->
          let v2 = call "t.last"(v1)
          return v2
        _ ->
          let v3:x = v0.0 (fields/2)
          return v3
      }
    _ ->
      let v4! = 0
      return v4
  }
}

fn "t.main"() {
  let v0! = 1
  let v1! = 2
  let v2* = #0(v0)
  let v3* = #0(v1)
  let v4 = #0
  let v5 = #1(v3, v4)
  let v6 = #1(v2, v5)
  let v7 = call "t.last"(v6)
  let v8 = call "t.last"(v4)
  let v9* = #0(v7, v8, v6)
  return v9
}
"#,
        "#0(#0(2), 0, #1(#0(1), #1(#0(2), 0)))"
    );
}

/// A function returning a field on one path and a new object on another
/// returns owned values.
#[test]
fn mixed_returns_are_owned() {
    assert_borrow!(
        r#"
module t

fn "t.f"(v0:pair*, v1:flag!) {
  if v1 {
    let v2:a = v0.0 (fields/2)
    return v2
  } else {
    let v3! = 3
    let v4* = #0(v3)
    return v4
  }
}

fn "t.main"() {
  let v0! = 1
  let v1* = #0(v0)
  let v2* = #0(v1, v0)
  let v3! = #1
  let v4 = call "t.f"(v2, v3)
  let v5! = #0
  let v6 = call "t.f"(v2, v5)
  let v7* = #0(v4, v6, v2)
  return v7
}
"#,
        "#0(#0(1), #0(3), #0(#0(1), 1))"
    );
}
