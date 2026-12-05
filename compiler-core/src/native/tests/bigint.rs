//! Arbitrary precision `Int`s end to end.
//!
//! `bigints.gleam` (factorials, boundaries of the fixnum range, division
//! signs, comparisons, equality inside data, `case` on big literals,
//! constants, bit array reads and writes of wide `Int`s, `echo` and
//! `string.inspect`) is run in the interpreter and compiled (at `-O0` and
//! `-O2`, with leak checking); `bigints.stderr` is what `echo` writes when it
//! runs with `gleam run --target erlang` (without the colour codes), with
//! `gleam/string.inspect` implemented by `integer_to_list`.
//!
//! A property test evaluates random arithmetic expressions with the
//! interpreter and the compiled runtime, and compares them with `num-bigint`.

use super::inspect::{check_compiled, compile_modules, interpret};
use super::llvm::run as run_clang;
use crate::native::interp::Program;
use crate::native::nir::{
    Expr, External, Function, Linkage, Module, PrimOp, Repr, Stmt, Var, VarInfo, fixnum_value,
};
use crate::native::{rc, validate};
use num_bigint::BigInt;
use num_traits::{One, Zero};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

const PROGRAM: &str = include_str!("bigints.gleam");

const EXPECTED: &str = include_str!("bigints.stderr");

/// `string.inspect`, an intrinsic: its body is never called.
const GLEAM_STRING: &str = "pub fn inspect(term: anything) -> String { todo }";

/// What `echo` writes for `bigints.gleam`, with the colour codes.
fn expected_stderr() -> String {
    EXPECTED
        .lines()
        .map(|line| {
            if line.starts_with("src/bigints.gleam:") {
                format!("\x1b[90m{line}\x1b[39m\n")
            } else {
                format!("{line}\n")
            }
        })
        .collect()
}

fn program_modules() -> Vec<Module> {
    compile_modules(&[("gleam/string", GLEAM_STRING), ("bigints", PROGRAM)])
}

/// Runs `f` on a thread with a large stack: `lower`, `rc` and `validate`
/// recurse once per statement, and `main` is long.
fn with_large_stack(f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(f)
        .expect("spawn a test thread")
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
}

#[test]
fn bigints_like_erlang_interpreted() {
    with_large_stack(|| {
        let modules = program_modules();
        let stderr = interpret(&modules, "bigints").expect("runs");
        pretty_assertions::assert_eq!(stderr, expected_stderr());
    });
}

#[test]
fn bigints_like_erlang_compiled() {
    with_large_stack(|| {
        let modules = program_modules();
        check_compiled("bigints", &modules, "bigints", &expected_stderr());
    });
}

// --- Property test --------------------------------------------------------

#[derive(Debug, Clone)]
enum Tree {
    Literal(BigInt),
    Negate(Box<Tree>),
    Binary(PrimOp, Box<Tree>, Box<Tree>),
}

/// A random `Int`: small, near a power of two around the fixnum and `i64`
/// limits, or large.
fn random_int(rng: &mut StdRng) -> BigInt {
    let value = match rng.random_range(0..4) {
        0 => BigInt::from(rng.random_range(-100i64..=100)),
        1 => {
            let bits = [61u32, 62, 63, 64, 65, 127, 128][rng.random_range(0..7)];
            (BigInt::one() << bits) + rng.random_range(-3i64..=3)
        }
        2 => BigInt::from(rng.random::<i64>()),
        _ => {
            let limbs = rng.random_range(1..6);
            let mut value = BigInt::zero();
            for _ in 0..limbs {
                value = (value << 64) + rng.random::<u64>();
            }
            value >> rng.random_range(0..64)
        }
    };
    if rng.random_bool(0.5) { -value } else { value }
}

fn random_tree(rng: &mut StdRng, depth: u32) -> Tree {
    if depth == 0 || rng.random_range(0..4) == 0 {
        return Tree::Literal(random_int(rng));
    }
    let op = [
        PrimOp::IntAdd,
        PrimOp::IntSub,
        PrimOp::IntMul,
        PrimOp::IntDiv,
        PrimOp::IntRem,
        PrimOp::IntNegate,
    ][rng.random_range(0..6)];
    if op == PrimOp::IntNegate {
        return Tree::Negate(Box::new(random_tree(rng, depth - 1)));
    }
    let left = random_tree(rng, depth - 1);
    let right = random_tree(rng, depth - 1);
    Tree::Binary(op, Box::new(left), Box::new(right))
}

/// The value of a tree, with `num-bigint`: truncating division, and 0 when
/// dividing by zero.
fn evaluate(tree: &Tree) -> BigInt {
    match tree {
        Tree::Literal(value) => value.clone(),
        Tree::Negate(value) => -evaluate(value),
        Tree::Binary(op, left, right) => {
            let (a, b) = (evaluate(left), evaluate(right));
            match op {
                PrimOp::IntAdd => a + b,
                PrimOp::IntSub => a - b,
                PrimOp::IntMul => a * b,
                _ if b.is_zero() => BigInt::zero(),
                PrimOp::IntDiv => a / b,
                _ => a % b,
            }
        }
    }
}

/// Builds the statements computing a tree, innermost first.
struct Builder {
    vars: Vec<VarInfo>,
    lets: Vec<(Var, Expr)>,
}

impl Builder {
    fn let_(&mut self, repr: Repr, expr: Expr) -> Var {
        self.vars.push(VarInfo { name: None, repr });
        let var = Var(self.vars.len() as u32 - 1);
        self.lets.push((var, expr));
        var
    }

    fn tree(&mut self, tree: &Tree) -> Var {
        match tree {
            Tree::Literal(value) => match fixnum_value(value) {
                Some(n) => self.let_(Repr::Immediate, Expr::Int(n)),
                None => self.let_(Repr::Any, Expr::BigInt(value.clone())),
            },
            Tree::Negate(value) => {
                let value = self.tree(value);
                self.let_(
                    Repr::Any,
                    Expr::Prim {
                        op: PrimOp::IntNegate,
                        args: vec![value],
                    },
                )
            }
            Tree::Binary(op, left, right) => {
                let left = self.tree(left);
                let right = self.tree(right);
                self.let_(
                    Repr::Any,
                    Expr::Prim {
                        op: *op,
                        args: vec![left, right],
                    },
                )
            }
        }
    }

    fn finish(self, symbol: String, last: Stmt) -> Function {
        let body = self
            .lets
            .into_iter()
            .rev()
            .fold(last, |body, (var, expr)| Stmt::Let {
                var,
                expr,
                body: Box::new(body),
            });
        Function {
            symbol: symbol.into(),
            linkage: Linkage::Public,
            params: vec![],
            vars: self.vars,
            body,
            line: 1,
            borrowed: vec![],
            borrowed_return: None,
            lent: vec![],
        }
    }
}

/// `"prop.e<i>"` returns the value of tree `i`; `"prop.main"` prints them
/// all with the `test_print_int` external of `llvm_ffi.c`.
fn property_module(trees: &[Tree]) -> Module {
    let mut functions = vec![];
    for (index, tree) in trees.iter().enumerate() {
        let mut builder = Builder {
            vars: vec![],
            lets: vec![],
        };
        let result = builder.tree(tree);
        functions.push(builder.finish(format!("prop.e{index}"), Stmt::Return(result)));
    }
    let mut main = Builder {
        vars: vec![],
        lets: vec![],
    };
    for index in 0..trees.len() {
        let value = main.let_(
            Repr::Any,
            Expr::Call {
                symbol: format!("prop.e{index}").into(),
                args: vec![],
            },
        );
        let _ = main.let_(
            Repr::Immediate,
            Expr::CallExternal {
                symbol: "test_print_int".into(),
                args: vec![value],
            },
        );
    }
    let nil = main.let_(Repr::Immediate, Expr::Nullary { tag: 0 });
    functions.push(main.finish("prop.main".into(), Stmt::Return(nil)));
    let module = Module {
        name: "prop".into(),
        functions,
        constants: vec![],
        externals: vec![External {
            symbol: "test_print_int".into(),
            arity: 1,
            file: "ffi.c".into(),
        }],
        custom_types: vec![],
    };
    if let Err(errors) = validate::module(&module, validate::Phase::BeforeRc) {
        panic!("invalid NIR:\n{}", errors.join("\n"));
    }
    let module = rc::module(module);
    if let Err(errors) = validate::module(&module, validate::Phase::AfterRc) {
        panic!("invalid rc:\n{}", errors.join("\n"));
    }
    module
}

#[test]
fn random_arithmetic_matches_num_bigint() {
    with_large_stack(random_arithmetic);
}

fn random_arithmetic() {
    let mut rng = StdRng::seed_from_u64(0x1b16_1475);
    let trees: Vec<Tree> = (0..400).map(|_| random_tree(&mut rng, 5)).collect();
    let expected: Vec<String> = trees
        .iter()
        .map(|tree| evaluate(tree).to_string())
        .collect();
    let module = property_module(&trees);

    for (index, expected) in expected.iter().enumerate() {
        // A program per expression, so `run` checks each leaves nothing alive.
        let mut program = Program::new(std::slice::from_ref(&module)).expect("program");
        let actual = program
            .run(&format!("prop.e{index}"), vec![])
            .unwrap_or_else(|error| panic!("{:?}: {error}", trees[index]));
        assert_eq!(&actual, expected, "{:?}", trees[index]);
    }

    let Some(runs) = run_clang("bigint_prop", &[module]) else {
        return;
    };
    let stdout: String = expected.iter().map(|line| format!("{line}\n")).collect();
    for (run, opt_level) in runs.iter().zip(["-O0", "-O2"]) {
        assert_eq!(run.status, 0, "{opt_level}: {}", run.stderr);
        if run.stdout != stdout {
            let mismatch = run
                .stdout
                .lines()
                .zip(&expected)
                .position(|(actual, expected)| actual != expected);
            panic!(
                "{opt_level}: first mismatch at {mismatch:?}: {:?}",
                mismatch.map(|index| &trees[index])
            );
        }
    }
}
