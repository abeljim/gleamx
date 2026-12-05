//! Tests of the NIR interpreter's semantics and memory checks.

use super::nir_text::parse;
use super::rc::{compile, program, run};
use crate::native::interp::{InterpError, MAX_INT, MIN_INT, MemoryFault, Program, Word};
use crate::native::nir;

/// Runs `t.main` of `src` after `rc`.
fn eval(src: &str) -> Result<String, InterpError> {
    run(&compile(src), "t.main")
}

/// `t.main` applying `op` to two `Int`s (literals: fixnums or `BIGINT`s).
fn int_op(
    op: &str,
    a: impl std::fmt::Display,
    b: impl std::fmt::Display,
) -> Result<String, InterpError> {
    eval(&format!(
        r#"
module t
fn "t.main"() {{
  let v0 = {a}
  let v1 = {b}
  let v2 = {op}(v0, v1)
  return v2
}}
"#
    ))
}

/// `t.main` applying `op` to two unboxed `Float`s, boxing a `Float` result.
fn float_op(op: &str, a: f64, b: f64) -> Result<String, InterpError> {
    let returns_float = !op.contains("_l") && !op.contains("_g") && !op.starts_with("eq");
    let result = if returns_float {
        "let v2% = {op}(v0, v1)\n  let v3* = float_box(v2)\n  return v3"
    } else {
        "let v2! = {op}(v0, v1)\n  return v2"
    }
    .replace("{op}", op);
    eval(&format!(
        r#"
module t
fn "t.main"() {{
  let v0% = {a:?}
  let v1% = {b:?}
  {result}
}}
"#
    ))
}

fn ok(text: &str) -> Result<String, InterpError> {
    Ok(text.into())
}

#[test]
fn int_arithmetic() {
    assert_eq!(int_op("int_add", 2, 3), ok("5"));
    assert_eq!(int_op("int_sub", 2, 3), ok("-1"));
    assert_eq!(int_op("int_mul", -4, 3), ok("-12"));
    assert_eq!(int_op("int_add", MAX_INT, 0), Ok(MAX_INT.to_string()));
}

#[test]
fn int_arithmetic_promotes_to_bigints() {
    assert_eq!(int_op("int_add", MAX_INT, 1), ok("4611686018427387904"));
    assert_eq!(int_op("int_sub", MIN_INT, 1), ok("-4611686018427387905"));
    assert_eq!(int_op("int_mul", MAX_INT, 2), ok("9223372036854775806"));
    assert_eq!(
        int_op("int_mul", "18446744073709551616", "18446744073709551616"),
        ok("340282366920938463463374607431768211456")
    );
    // Results in the fixnum range are fixnums again.
    assert_eq!(
        int_op("int_sub", "4611686018427387904", 1),
        ok(&MAX_INT.to_string())
    );
    assert_eq!(
        int_op("int_add", "-18446744073709551616", "18446744073709551617"),
        ok("1")
    );
    assert_eq!(int_op("int_div", MIN_INT, -1), ok("4611686018427387904"));
    assert_eq!(
        int_op(
            "int_div",
            "-340282366920938463463374607431768211456",
            "18446744073709551616"
        ),
        ok("-18446744073709551616")
    );
    assert_eq!(int_op("int_rem", "-18446744073709551617", 10), ok("-7"));
    assert_eq!(int_op("int_div", "18446744073709551617", 0), ok("0"));
    assert_eq!(int_op("int_lt", "-18446744073709551617", MIN_INT), ok("1"));
    assert_eq!(
        int_op("int_eq", "18446744073709551617", "18446744073709551617"),
        ok("1")
    );
    assert_eq!(int_op("int_eq", "18446744073709551617", 1), ok("0"));
}

#[test]
fn bigint_in_fixnum_range_is_malformed() {
    let result = run(
        &nir::Module {
            name: "t".into(),
            functions: vec![nir::Function {
                symbol: "t.main".into(),
                linkage: nir::Linkage::Public,
                params: vec![],
                vars: vec![nir::VarInfo {
                    name: None,
                    repr: nir::Repr::Any,
                }],
                body: nir::Stmt::Let {
                    var: nir::Var(0),
                    expr: nir::Expr::BigInt(5.into()),
                    body: Box::new(nir::Stmt::Return(nir::Var(0))),
                },
                line: 1,
                borrowed: vec![],
                borrowed_return: None,
                lent: vec![],
            }],
            constants: vec![],
            externals: vec![],
            custom_types: vec![],
        },
        "t.main",
    );
    assert!(
        matches!(result, Err(InterpError::Malformed { .. })),
        "{result:?}"
    );
}

#[test]
fn int_division_truncates() {
    assert_eq!(int_op("int_div", 7, 2), ok("3"));
    assert_eq!(int_op("int_div", -7, 2), ok("-3"));
    assert_eq!(int_op("int_rem", -7, 2), ok("-1"));
    assert_eq!(int_op("int_rem", 7, -2), ok("1"));
    assert_eq!(int_op("int_div", 7, 0), ok("0"));
    assert_eq!(int_op("int_rem", 7, 0), ok("0"));
}

#[test]
fn int_negate_and_comparisons() {
    let negate = |n: i64| {
        eval(&format!(
            r#"
module t
fn "t.main"() {{
  let v0 = {n}
  let v1 = int_negate(v0)
  return v1
}}
"#
        ))
    };
    assert_eq!(negate(5), ok("-5"));
    assert_eq!(negate(MIN_INT), ok("4611686018427387904"));
    assert_eq!(negate(-MAX_INT - 2), ok("4611686018427387905"));
    // Bools are the words 1 (False, rendered 0) and 3 (True, rendered 1).
    assert_eq!(int_op("int_lt", 1, 2), ok("1"));
    assert_eq!(int_op("int_lt_eq", 2, 2), ok("1"));
    assert_eq!(int_op("int_gt", 1, 2), ok("0"));
    assert_eq!(int_op("int_gt_eq", 1, 2), ok("0"));
    assert_eq!(int_op("eq_immediate", 4, 4), ok("1"));
}

#[test]
fn float_arithmetic() {
    assert_eq!(float_op("float_add", 1.5, 2.25), ok("3.75"));
    assert_eq!(float_op("float_sub", 1.5, 2.25), ok("-0.75"));
    assert_eq!(float_op("float_mul", 1.5, 2.0), ok("3.0"));
    assert_eq!(float_op("float_div", 1.0, 4.0), ok("0.25"));
    assert_eq!(float_op("float_div", 1.0, 0.0), ok("0.0"));
    assert_eq!(float_op("float_lt", 1.0, 2.0), ok("1"));
    assert_eq!(float_op("float_gt_eq", 1.0, 2.0), ok("0"));
    assert_eq!(float_op("eq_float", 2.0, 2.0), ok("1"));
}

#[test]
fn float_boxing() {
    // `float_box` allocates (`rc` drops it after `float_unbox` borrowed
    // it), and a field read into an unboxed `Float` reads the double of the
    // boxed field. Leaks would fail the run.
    assert_eq!(
        eval(
            r#"
module t
fn "t.main"() {
  let v0% = 1.5
  let v1* = float_box(v0)
  let v2% = float_unbox(v1)
  let v3% = float_add(v2, v0)
  let v4* = float_box(v3)
  let v5* = #0(v4)
  let v6% = v5.0 (fields/1)
  let v7% = float_mul(v6, v6)
  let v8* = float_box(v7)
  return v8
}
"#
        ),
        ok("9.0")
    );
}

#[test]
fn strings() {
    assert_eq!(
        eval(
            r#"
module t
fn "t.main"() {
  let v0* = "ab"
  let v1* = "cd"
  let v2* = string_concat(v0, v1)
  let v3* = "abcd"
  let v4! = eq_string(v2, v3)
  let v5* = #0(v2, v4)
  return v5
}
"#
        ),
        ok(r#"#0("abcd", 1)"#)
    );
}

#[test]
fn structural_equality() {
    let eq = |a: &str, b: &str| {
        eval(&format!(
            r#"
module t
fn "t.main"() {{
  let v0! = 1
  let v1* = "x"
  let v2* = 1.5
  let v3* = {a}
  let v4* = {b}
  let v5! = eq(v3, v4)
  return v5
}}
"#
        ))
    };
    assert_eq!(eq("#0(v0, v1, v2)", "#0(v0, v1, v2)"), ok("1"));
    assert_eq!(eq("#0(v0, v1)", "#1(v0, v1)"), ok("0"));
    assert_eq!(eq("#0(v0, v1)", "#0(v0, v0)"), ok("0"));
    assert_eq!(eq("#0(v0)", "#0(v0, v0)"), ok("0"));
    assert_eq!(eq("#0(v2)", "#0(v2)"), ok("1"));
}

#[test]
fn bool_not_and_if() {
    assert_eq!(
        eval(
            r#"
module t
fn "t.main"() {
  let v0! = #0
  let v1! = bool_not(v0)
  if v1 {
    let v2! = 10
    return v2
  } else {
    let v3! = 20
    return v3
  }
}
"#
        ),
        ok("10")
    );
}

#[test]
fn panic_with_message() {
    assert_eq!(
        eval(
            r#"
module t
fn "t.main"() {
  let v0* = "oh no"
  todo in main line 12 message v0
}
"#
        ),
        Err(InterpError::Panic {
            kind: nir::PanicKind::Todo,
            message: Some("oh no".into()),
            function: "main".into(),
            line: 12,
        })
    );
}

#[test]
fn externals() {
    let module = compile(
        r#"
module t
external string_length/1 from "ffi.c"
external fail/0 from "ffi.c"
external missing/0 from "ffi.c"
fn "t.main"() {
  let v0* = "four"
  let v1! = call_external "string_length"(v0)
  return v1
}
fn "t.fail"() {
  let v0* = call_external "fail"()
  return v0
}
fn "t.missing"() {
  let v0* = call_external "missing"()
  return v0
}
"#,
    );
    let mut program = program(std::slice::from_ref(&module));
    let _ = program.external("fail", |_, _| Err("it failed".into()));
    assert_eq!(program.run("t.main", vec![]), ok("4"));
    assert_eq!(
        program.run("t.fail", vec![]),
        Err(InterpError::External {
            symbol: "fail".into(),
            message: "it failed".into()
        })
    );
    assert_eq!(
        program.run("t.missing", vec![]),
        Err(InterpError::Malformed {
            function: "t.missing".into(),
            message: "external missing is not provided".into()
        })
    );
}

#[test]
fn arguments_from_the_caller() {
    let module = compile(
        r#"
module t
fn "t.pair"(v0:a, v1:b*) {
  let v2* = #0(v1, v0)
  return v2
}
"#,
    );
    let mut program = Program::new(&[module]).expect("program");
    let heap = program.heap();
    let string = heap.string("s");
    let one = Word::int(1).expect("int");
    let boxed = heap.construct(0, vec![one]);
    assert_eq!(
        program.run("t.pair", vec![boxed, string]),
        ok(r#"#0("s", #0(1))"#)
    );
}

#[test]
fn constants_are_static() {
    let module = compile(
        r#"
module t
const "t.list" = #1(1, #1(2, #0))
const "t.f" = 1.5
fn "t.main"() {
  let v0 = const "t.list"
  let v1* = const "t.f"
  let v2* = #0(v0, v1, v0)
  return v2
}
"#,
    );
    let mut program = program(std::slice::from_ref(&module));
    // Twice: the constants are not freed by the first run.
    assert_eq!(
        program.run("t.main", vec![]),
        ok("#0(#1(1, #1(2, 0)), 1.5, #1(1, #1(2, 0)))")
    );
    assert_eq!(
        program.run("t.main", vec![]),
        ok("#0(#1(1, #1(2, 0)), 1.5, #1(1, #1(2, 0)))")
    );
}

#[test]
fn constant_cycle() {
    let module = parse(
        r#"
module t
const "t.a" = const "t.b"
const "t.b" = const "t.a"
"#,
    );
    assert!(matches!(
        Program::new(&[module]),
        Err(InterpError::Malformed { .. })
    ));
}

#[test]
fn programs_of_several_modules() {
    let a = compile(
        r#"
module a
const "a.c" = "from a"
fn "a.f"(v0:x) {
  let v1* = const "a.c"
  let v2* = #0(v0, v1)
  return v2
}
"#,
    );
    let b = compile(
        r#"
module b
const "b.c" = const "a.c"
fn "t.main"() {
  let v0* = const "b.c"
  let v1* = call "a.f"(v0)
  return v1
}
"#,
    );
    let mut program = Program::new(&[a, b]).expect("program");
    assert_eq!(
        program.run("t.main", vec![]),
        ok(r#"#0("from a", "from a")"#)
    );
}

// --- Memory errors on hand-written reference counting -----------------------

fn run_unchecked(src: &str) -> Result<String, InterpError> {
    run(&parse(src), "t.main")
}

#[test]
fn leak() {
    let result = run_unchecked(
        r#"
module t
fn "t.main"() {
  let v0! = 1
  let v1* = #0(v0)
  let v2* = #1(v1)
  return v0
}
"#,
    );
    assert_eq!(
        result,
        Err(InterpError::Leaks(vec![
            "#0(1) (rc 1)".into(),
            "#1(#0(1)) (rc 1)".into()
        ]))
    );
}

#[test]
fn use_after_free() {
    let result = run_unchecked(
        r#"
module t
fn "t.main"() {
  let v0! = 1
  let v1* = #0(v0)
  drop v1
  let v2! = v1.0 (fields/1)
  return v2
}
"#,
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
fn freeing_drops_fields() {
    // `v1` is freed with `v2`, so dropping it again is a double free.
    let result = run_unchecked(
        r#"
module t
fn "t.main"() {
  let v0! = 1
  let v1* = #0(v0)
  let v2* = #0(v1)
  drop v2
  drop v1
  return v0
}
"#,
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
fn dup_and_drop_balance() {
    assert_eq!(
        run_unchecked(
            r#"
module t
fn "t.main"() {
  let v0! = 1
  let v1* = #0(v0)
  dup v1
  dup v1
  let v2* = #0(v1, v1)
  drop v1
  return v2
}
"#,
        ),
        ok("#0(#0(1), #0(1))")
    );
}

#[test]
fn static_objects_ignore_dup_and_drop() {
    assert_eq!(
        run_unchecked(
            r#"
module t
fn "t.main"() {
  let v0* = "static"
  drop v0
  drop v0
  dup v0
  return v0
}
"#,
        ),
        ok(r#""static""#)
    );
}

#[test]
fn repr_is_checked() {
    let result = run_unchecked(
        r#"
module t
fn "t.main"() {
  let v0* = 1
  return v0
}
"#,
    );
    assert_eq!(
        result,
        Err(InterpError::Malformed {
            function: "t.main".into(),
            message: "boxed v0 bound to an immediate".into()
        })
    );
}
