# Type soundness of a Gleam core calculus

This directory models a core calculus for Gleam's typed AST (`TypedExpr` in
`compiler-core/src/ast/typed.rs`) and proves it type sound in Lean 4 (core
library only, no Mathlib). The proofs contain no `sorry`, `admit`, `axiom` or
`native_decide`. Build with:

```
cd verification && lake build GleamVerify.Core
```

The semantics is a definitional interpreter with fuel, following Amin and
Rompf, "Type Soundness Proofs with Definitional Interpreters" (POPL 2017).
`eval P fuel env e` returns an `Outcome`: `value v`, `panic`, `timeout` (fuel
ran out) or `stuck` (a runtime type error). Soundness says a well-typed
expression is never `stuck`, at any fuel, and that any value it produces has
its type.

## Files

| File | Contents |
| --- | --- |
| `Syntax.lean` | `Ty`, `Ty.subst`, `inst`, `Lit`, `BinOp`, `Pat`, `Expr`, `Val`, `TypeDef`, `Sig`, `FnDef`, `Prog`, `Outcome` |
| `Subst.lean` | Type substitution lemmas: composition `Ty.subst_comp`, identity `Ty.subst_id`, instantiation of custom type parameters `Ty.subst_inst` |
| `Match.lean` | `matchPat`, `matchPats`, `matchAlts` (alternatives `p1 \| p2`), `valEq` (`==`), and lemmas about `matchAlts` |
| `Shape.lean` | `ShapeTy`: the values a pattern can distinguish at a type, and `ShapeTy.unsubst` (shapes are closed upward along instantiation) |
| `Exhaustive.lean` | `Exhaustive` (for `case`) and `Irrefutable` (for `let`), the premises to be discharged by the exhaustiveness checker; their stability under substitution |
| `Typing.lean` | Pattern typing `patTy`, operator types `binopSig`, the typing judgment `HasTy`, value typing `ValTy`, `EnvTy`, program typing `ProgOK` |
| `Eval.lean` | The interpreter `eval` and its helpers `evalList`, `evalClauses`, `binopStep`, `arith`, `intDiv`, `intRem`, `floatDiv` |
| `TypingSubst.lean` | `patTy_subst` and the type substitution lemma `HasTy.subst` |
| `ValueLemmas.lean` | `ValTys.get` (environment lookup), `ValTys.append`, `ValTy.shape`, and `matchPat_typed` (matching a typed value binds typed values) |
| `Soundness.lean` | `OK`, the per-construct lemmas, `eval_ok`, `soundness`, `soundness_closed` |
| `Examples.lean` | Programs evaluated by `decide`: recursive list sum, mutual recursion, closures, integer division by zero, short-circuiting, guards, `let assert` failure, structural equality, field access |
| `WellTypedExample.lean` | A program with a generic `length`, a generic `unwrap` over a user-defined `Option(a)` and a monomorphic `sum`, with full typing derivations, exhaustiveness proofs, `ProgOK`, and `main_never_stuck` derived from `soundness` |
| `Axioms.lean` | `#print axioms` for the main theorems |

`GleamVerify/Core.lean` imports all of them.

## Main theorems

```lean
theorem soundness {S : Sig} {P : Prog} (hP : ProgOK S P) {Γ : List Ty} {env : List Val}
    {e : Expr} {τ : Ty} (he : HasTy S Γ e τ) (henv : EnvTy S env Γ) (n : Nat) :
    eval P n env e ≠ .stuck ∧ ∀ v, eval P n env e = .value v → ValTy S v τ

theorem soundness_closed {S : Sig} {P : Prog} (hP : ProgOK S P) {e : Expr} {τ : Ty}
    (he : HasTy S [] e τ) (n : Nat) :
    eval P n [] e ≠ .stuck ∧ ∀ v, eval P n [] e = .value v → ValTy S v τ

theorem eval_ok {P : Prog} (hP : ProgOK S P) :
    ∀ (n : Nat) {Γ : List Ty} {env : List Val} {e : Expr} {τ : Ty},
      HasTy S Γ e τ → EnvTy S env Γ → OK (fun v => ValTy S v τ) (eval P n env e)
```

Supporting lemmas:

```lean
theorem HasTy.subst {S : Sig} {Γ : List Ty} {e : Expr} {τ : Ty} (σ : Nat → Ty)
    (h : HasTy S Γ e τ) : HasTy S (Γ.map (Ty.subst σ)) e (τ.subst σ)

theorem patTy_subst (S : Sig) (σ : Nat → Ty) : ∀ (p : Pat) (τ : Ty) (Δ : List Ty),
    patTy S p τ = some Δ → patTy S p (τ.subst σ) = some (Δ.map (Ty.subst σ))

theorem matchPat_typed : ∀ (p : Pat) (τ : Ty) (Δ : List Ty) (v : Val) (bs : List Val),
    patTy S p τ = some Δ → ValTy S v τ → matchPat p v = some bs → ValTys S bs Δ

theorem ValTys.get : ∀ {vs : List Val} {ts : List Ty} {i : Nat} {t : Ty},
    ValTys S vs ts → ts[i]? = some t → ∃ v, vs[i]? = some v ∧ ValTy S v t

theorem ValTy.shape : ∀ (v : Val) (τ : Ty), ValTy S v τ → ShapeTy S v τ

theorem Ty.subst_comp (σ σ' : Nat → Ty) : ∀ t : Ty,
    (t.subst σ).subst σ' = t.subst (fun i => (σ i).subst σ')
```

`#print axioms soundness` reports `[propext, Classical.choice, Quot.sound]`,
and the same for `soundness_closed`, `HasTy.subst`, `matchPat_typed` and
`main_never_stuck`. The grep for forbidden words matches only the
`#print axioms` lines in `Axioms.lean`.

## The exhaustiveness premise

```lean
def Exhaustive (S : Sig) (cs : List Clause) (τ : Ty) : Prop :=
  ∀ v : Val, ShapeTy S v τ → ∃ c ∈ cs, c.2.1 = none ∧ ∃ p ∈ c.1, (matchPat p v).isSome

def Irrefutable (S : Sig) (p : Pat) (τ : Ty) : Prop :=
  ∀ v : Val, ShapeTy S v τ → (matchPat p v).isSome
```

A clause is `(alternatives, guard, body)`. `Exhaustive` asks that every value
of the subject's shape is matched by some alternative of a clause without a
guard. Guarded clauses are not counted, because Gleam's checker assumes any
guard can fail; this is the premise a decision-tree checker discharges when
it treats guards as opaque. It does not need the first matching clause to be
guard-free: the proof walks the clauses in order and only uses the existence
of a guard-free match somewhere in the list.

`ShapeTy` is used instead of `ValTy` for two reasons. `HasTy` mentions
`Exhaustive`, and `ValTy` mentions `HasTy` (closure typing), so stating
exhaustiveness over `ValTy` would be circular. And `ShapeTy` is the structure
patterns can observe: any closure inhabits any function type, and any value
inhabits a type variable. The second rule makes exhaustiveness stable under
instantiation (`Exhaustive.subst`, via `ShapeTy.unsubst`): a `case` on a
subject of type `a` must be covered by catch-all patterns, as in Gleam, where
a type variable is matched only by variables and discards. Since
`ValTy v τ → ShapeTy S v τ`, the premise is at least as strong as needed.

`Exhaustive.lean` imports only `Shape.lean` and `Match.lean`, so it can be
connected to the decision-tree development without the typing judgment.

## Coverage of `TypedExpr`

Modeled:

- `Int`, `Float`, `String`: `Expr.lit`. `Bool` and `Nil` are built-in
  literal types here; in Gleam they are prelude custom types, which does not
  change their runtime behaviour.
- `Var`: `Expr.var i` for locals (de Bruijn indices), `Expr.global f` for
  module functions. `ModuleSelect` of a function is also `Expr.global`.
- `Fn`: `Expr.lam arity body`, a closure capturing the whole environment.
- `Call`: `Expr.call f args`, multi-argument and not curried; the arity is
  checked at the call. Labelled arguments are assumed to be already put in
  positional order, as the type checker does.
- `Block`: nested `Expr.let_`, `Expr.letAssert` and `Expr.assert_`
  (`Statement::Assert`). A bare expression statement `e; rest` is
  `let _ = e; rest`.
- `Pipeline` and `Use`: their typed forms are already assignments and calls,
  so they are covered by `let_` and `call`.
- `List`: `Expr.listNil` and `Expr.listCons`; `[a, b, ..t]` is a chain of
  `listCons`.
- `Tuple`, `TupleIndex`: `Expr.tuple`, `Expr.tupleIndex`.
- Record construction: `Expr.construct n tag args`, saturated. A constructor
  used as a function value (`list.map(xs, Some)`) is its eta expansion.
- `RecordAccess`: `Expr.field e i`, allowed when every variant of the type has
  a field at position `i` with the same type. This covers single-variant
  records and fields shared by all variants.
- `RecordUpdate`: its typed form is a block with a `let`, a construction and
  field accesses, all covered.
- `BinOp`: all 22 operators. `&&` and `||` short-circuit.
- `NegateInt`, `NegateBool`: `Expr.negInt`, `Expr.negBool`.
- `Case`: `Expr.case_ subject clauses`, with alternative patterns and
  optional guards. Several subjects (`case a, b { x, y -> ... }`) are
  encoded as a tuple subject with tuple patterns.
- `Panic`, `Todo`: `Expr.panic_ msg`, `Expr.todo_ msg`; the message, if
  present, is a `String` evaluated before panicking.
- `Echo`: `Expr.echo e`, which returns the value of `e`; printing is not
  modeled.
- Patterns: discard, variable, Int/Float/String/Bool/Nil literal, string
  prefix `"pre" <> rest`, tuple, constructor (positional; a spread `..` is
  discards), empty list, cons, and `as`.
- Polymorphism: generic top-level functions and generic custom types, with
  explicit instantiation in the typing derivation.

Not modeled:

- `BitArray` expressions and bit array patterns, and bit array segments in
  general.
- Module constants (`ModuleSelect` of a constant, constant expressions).
- `@external` functions. Their behaviour is outside Gleam's control, so
  soundness can only assume them.
- `Invalid` expressions and patterns, which never reach code generation.
- The left-side assignment in a string prefix pattern
  (`"pre" as p <> rest`).
- Variant inference: accessing a field that only one variant has after a
  `case` has narrowed the subject.
- Labels, source locations, documentation and other metadata.

## Modeling decisions

- Typing is declarative and Curry style: expressions carry no types. A
  derivation picks lambda parameter types, the instantiation `σ` at each use
  of a generic function (`HasTy.global`), and the type arguments of each
  construction. Hindley-Milner inference is elaboration and is out of scope;
  the type checker's output should be read as a witness of a `HasTy`
  derivation. Only top-level functions are generic, matching
  `compiler-core`, where `generalise` is called only from `analyse.rs` for
  module-level definitions.
- `σ : Nat → Ty` is total, and `inst args` maps out-of-range parameters to
  `Nil`. Type-arity checks on custom types are not part of `HasTy`; they are
  not needed for soundness.
- A program is a list of top-level functions referenced by index, so
  recursion and mutual recursion between them are supported. Anonymous
  functions cannot refer to themselves, as in Gleam.
- Values are untyped at runtime. Constructor values keep only their variant
  tag, closures keep their environment, arity and body. A closure is typed
  through some typing of its captured environment (`ValTy` on `closure`).
- Integers are Lean `Int`, unbounded, as on the Erlang target. On JavaScript,
  Gleam integers are doubles and lose precision above 2^53; that is not
  modeled.
- `/` on Int is truncating division (`Int.tdiv`, Erlang `div`, JavaScript
  `Math.trunc(a / b)`), and `x / 0 = 0`. `%` is the remainder with the sign
  of the dividend (`Int.tmod`, Erlang `rem`), and `x % 0 = 0`. This follows
  `int_div` in `erlang.rs` and `divideInt` / `remainderInt` in
  `templates/prelude.mjs`.
- Floats are Lean `Float` (IEEE 754 binary64). `x /. 0.0 = 0.0`. Erlang
  returns a zero with the sign of the denominator and JavaScript returns `0`;
  the model returns `+0.0`. Erlang raises on overflow and has no NaN or
  infinity, while JavaScript and the model produce them. A raise would be a
  `panic` outcome, which soundness allows anyway.
- Float literal patterns and `==` on floats use IEEE equality, so
  `0.0 == -0.0`. Erlang's `=:=` distinguishes them.
- `==` and `!=` are structural (`valEq`). Closures compare unequal; Gleam's
  targets compare function references, so `f == f` can be `True` there. The
  result is a `Bool` either way, so soundness does not depend on it.
- Strings are Lean `String` (Unicode scalar values). `<>` is `++`, and the
  prefix pattern compares character lists.
- Evaluation order is left to right for call arguments, tuple elements,
  constructor arguments and binary operands.
- Guards are ordinary expressions of type `Bool`. Gleam's guard language is
  smaller (no calls) and cannot panic; the model allows more, which only
  weakens what is assumed.
- A failed `let` match is `stuck` (ruled out by `Irrefutable`); a failed
  `let assert` match, a false `assert`, `panic` and `todo` are `panic`. A
  `case` with no matching clause is `stuck` (ruled out by `Exhaustive`).
  `let assert ... as message` is not modeled; the message would only be
  evaluated on failure, which already panics.
- Fuel bounds evaluation depth; every constructor of `eval` consumes one
  unit. `timeout` is allowed by the theorem, so the theorem says nothing about
  termination.
