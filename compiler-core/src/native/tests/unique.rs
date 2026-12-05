//! Tests of `unique`: hand-written NIR, through `reuse`, `borrow`, `rc` and
//! `unique`, the result snapshotted, validated, and run in the interpreter
//! (which fails when a reset marked unique is of a shared object).

use super::nir_text::parse;
use super::rc::run;
use crate::native::validate::{self, Phase};
use crate::native::{borrow, nir, rc, reuse, unique};

/// Parses NIR, then runs the passes, checking each step.
fn compile(src: &str) -> nir::Module {
    let module = parse(src);
    if let Err(errors) = validate::module(&module, Phase::BeforeRc) {
        panic!("invalid input:\n{}\n\n{module}", errors.join("\n"));
    }
    let module = rc::module(borrow::module(reuse::module(module)));
    if let Err(errors) = validate::module(&module, Phase::AfterRc) {
        panic!("invalid rc:\n{}\n\n{module}", errors.join("\n"));
    }
    let module = unique::module(module);
    if let Err(errors) = validate::module(&module, Phase::AfterRc) {
        panic!("invalid unique:\n{}\n\n{module}", errors.join("\n"));
    }
    assert_eq!(parse(&module.to_string()), module);
    module
}

/// Snapshots the passes' result on `src`, then runs `t.main` and checks its
/// result.
macro_rules! assert_unique {
    ($src:expr, $expected:expr $(,)?) => {{
        let module = compile($src);
        let output = format!(
            "----- BEFORE\n{}\n----- AFTER UNIQUE\n{module}",
            $src.trim()
        );
        insta::assert_snapshot!(insta::internals::AutoName, output, $src);
        assert_eq!(run(&module, "t.main"), Ok(String::from($expected)));
    }};
}

/// A loop rebuilding its state: the state it passes itself is new, so
/// unique, and it calls its variant for a unique state, which resets the
/// state unchecked. A shared state (the first call) is not reset unchecked.
#[test]
fn state_loop() {
    assert_unique!(
        r#"
module t

fn "t.loop"(v0:state*, v1:n!) {
  let v2! = 0
  let v3! = int_eq(v1, v2)
  if v3 {
    return v0
  } else {
    let v4:count = v0.0 (fields/2)
    let v5:label = v0.1 (fields/2)
    let v6! = 1
    let v7 = int_add(v4, v6)
    let v8* = #0(v7, v5)
    let v9! = int_sub(v1, v6)
    let v10* = call "t.loop"(v8, v9)
    return v10
  }
}

fn "t.main"() {
  let v0! = 0
  let v1* = "x"
  let v2* = #0(v0, v1)
  let v3! = 3
  let v4* = call "t.loop"(v2, v3)
  let v5* = #0(v0, v1)
  let v6* = call "t.loop"(v5, v3)
  let v7* = #0(v4, v6, v2)
  return v7
}
"#,
        r#"#0(#0(3, "x"), #0(3, "x"), #0(0, "x"))"#
    );
}

/// A value stops being unique once dupped, or passed to a borrowed
/// parameter (which may keep it): the resets after are checked.
#[test]
fn sharing_ends_uniqueness() {
    assert_unique!(
        r#"
module t

fn "t.keep"(v0:pair*) {
  let v1:a = v0.0 (fields/2)
  let v2* = #0(v0, v1)
  return v2
}

fn "t.peek"(v0:pair*) {
  let v1:a = v0.0 (fields/2)
  let v2 = int_add(v1, v1)
  return v2
}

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
  let v1* = #0(v0, v0)
  let v2* = call "t.inc"(v1)
  let v3* = #0(v0, v0)
  let v4 = call "t.peek"(v3)
  let v5* = call "t.inc"(v3)
  let v6* = #0(v0, v0)
  let v7* = call "t.keep"(v6)
  let v8* = call "t.inc"(v6)
  let v9* = #0(v2, v4, v5, v7, v8)
  return v9
}
"#,
        "#0(#0(2, 1), 2, #0(2, 1), #0(#0(1, 1), 1), #0(2, 1))"
    );
}
