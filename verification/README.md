# Verifying the Gleam compiler in Lean

This directory holds Lean 4 proofs about what the Gleam compiler promises,
and a checker that ties one part of the real Rust compiler to those proofs.
It follows the approach of José Valim's [Lynx](https://github.com/josevalim/lynx):
model the code in Lean, state the property you care about, have Lean's
kernel check the proof, and keep the trusted part small and explicit.
Lynx translates Erlang and Elixir programs into Lean. Here the subject is
the compiler itself.

Proofs use core Lean 4.30 only (no Mathlib). Every theorem below depends only
on Lean's standard axioms (`propext`, `Classical.choice`, `Quot.sound`),
and there is no `sorry`.

## What is proved

### 1. The pattern match compiler (`GleamVerify/Case/`)

`compiler-core/src/exhaustiveness.rs` compiles every `case` and `let` into a
decision tree (Jules Jacobs' algorithm). The same tree decides whether
the compiler reports missing patterns or unreachable clauses. The Lean model
mirrors it function by function:

| Rust | Lean |
| --- | --- |
| `Pattern`, `RuntimeCheck`, `Decision`, `Variable` | `Pattern`, `RCheck`, `Decision`, `Var` |
| `Branch::move_unconditional_patterns` | `moveUnconditional` |
| `Branch::pop_check_on_var`, `Compiler::new_checks` | `popCheck`, `subChecks` |
| `BranchSplitter` and `add_checked_branch`, `add_fallback_branch` | `Splitter`, `addChecked`, `addFallback` |
| `Variable::branch_mode`, `BranchSplitter::from_checks` | `initialChoices` |
| `is_matching_on_unreachable_variant` | `unreachable` |
| `split_and_compile_with_pivot_var`, `splitter_to_switch`, `splitter_to_exhaustive_switch` | `switchOn` |
| `Compiler::compile` | `compile` |
| `find_pivot_check` | `rustPick` |

For well-typed subjects and patterns, and guards that look variables up by
name, these hold for any pivot heuristic:

- `compileCase_complete`: the tree computes exactly Gleam's first-match
  result: the same clause and the same bindings.
- `compileCase_fail_iff`: the tree fails exactly when no clause matches.
- `compileCase_exhaustive`: if the tree has no `Fail` node, so the compiler
  reports no missing patterns, every input matches some clause.
- `compileCase_exhaustive_unguarded`: in that case every input matches a
  clause that has no guard. This is the premise the type system needs.
- `compileCase_reachable`: a clause that some input selects appears in the
  tree, so the compiler never wrongly warns that a pattern is unreachable.

The model covers integers, floats, strings, tuples, lists, custom types
(including external and opaque types with no visible constructors), `as`
patterns, alternatives, guards, multiple subjects, and inferred variants.
Generic custom types are modelled per instantiation, which is what
`ConstructorSpecialiser` produces.

### 2. Type soundness of the core calculus (`GleamVerify/Core/`)

`Core.soundness` says a well-typed program never gets stuck at any fuel, and
any value it produces has the expression's type. Panics and timeouts are
allowed outcomes. The calculus covers closures, multi-argument calls,
generic top-level functions, custom types, tuples, lists, records, every
binary operator, `case` with guards and alternatives, `let assert`, `panic`
and `todo`. `case` and `let` carry an exhaustiveness premise.
`compileCase_exhaustive_unguarded` is that premise for the
pattern-matching model. A formal bridge between the two value
representations is not written yet. `Core/README.md` lists the modelling
decisions: integer division by zero, floats, and equality.

## Checking the real compiler against the model

A proof about a model only says something about the Rust if the Rust does
what the model does. Two pieces connect them, in the spirit of a verified
translation validator:

1. `compiler-core/src/exhaustiveness/export.rs`. With
   `GLEAM_EXPORT_DECISION_TREES=<dir>` set, every `case` the compiler
   compiles is written out as JSON: the types and constructors involved,
   the patterns, the decision tree the Rust built, and whether it reported
   missing patterns. Nothing changes when the variable is unset.
2. `lake exe validate <dir>` reads each case and checks that its patterns are
   well-typed. It then compiles the case with the verified model using the
   Rust pivot heuristic, and requires the Rust tree to be identical, with
   variable ids turned into access paths. It also requires the Rust and the
   model to agree on the missing-patterns report.

`rust_tree_correct` states what a validated tree gets: every guarantee above
holds for the Rust tree itself.

Exporting from `compiler-core`'s own test suite (4,703 tests) gives 895
distinct cases:

| | Cases |
| --- | --- |
| Validated | 723 |
| Failed | 0 |
| Outside the model | 172 |

The cases outside the model use bit array patterns, string prefix patterns,
or have no clauses. The validator rejects trees with a wrong clause, check,
fallback or missing-patterns flag; this was tested by corrupting exported
trees.

### Running it

```sh
cd verification
lake build                      # check every proof
lake build validate

cd ../compiler-core
GLEAM_EXPORT_DECISION_TREES=/tmp/trees cargo test
../verification/.lake/build/bin/validate /tmp/trees
```

`lean-toolchain` pins Lean 4.30.0.

## What is trusted

- Lean's kernel.
- That the Lean definitions say what the Rust says. The model mirrors the
  Rust closely, and the validator checks it on every exported case.
- For validated cases, the exporter: that it writes the patterns and tree
  the compiler actually used.
- For the core calculus, that its typing rules describe what Gleam's type
  checker accepts. Type inference is not modelled: its output is treated as
  a witness of a typing derivation.

## What is not verified

The compiler is about 197,000 lines of Rust. This branch covers its
pattern-matching core and the soundness of the type system it implements.
It does not cover:

- The parser and the formatter.
- Type inference itself (the Hindley-Milner algorithm in `type_/`).
- Erlang and JavaScript code generation, beyond the decision trees they
  share.
- Bit array and string prefix patterns in the case compiler.
- The build tool, package manager, and language server.

## Next: finding bugs

The aim of this work is finding bugs in the compiler's code and in the
language's design. Everything so far is verified, and none of it found a
bug. It covers the most solid part of the compiler. Gleam's issue tracker
puts recent bugs in two places:

- Bit array and string patterns: #5286 reports a reachable pattern as
  unreachable; #6181, #6220, #4993 and #4899 are wrong code for bit array
  patterns.
- Variant inference in the type checker: #3797 accepted a record update on
  the wrong variant; also #4350, #3861 and #4642.

The plan for each area:

1. Write a spec from what Gleam is meant to do: the language tour, docs,
   changelog and maintainers' answers. Do not derive it from the Rust,
   since that would make the Rust's bugs part of the spec. Record every
   question the docs leave open.
2. Write a model of what the Rust actually does, quirks included.
3. Fuzz the compiler: generate random inputs and compare what the compiler
   produces with what the spec says. This checks the compiler only and
   never runs Gleam programs.
4. Prove the model meets the spec. A proof that gets stuck points to a
   bug in the code or the design.

Start with bit array patterns: their spec is concrete, they have open bugs,
and the decision-tree exporter and validator already exist. Variant
inference comes next. It needs a model of the type checker as written; the
rules in `Core/` describe Gleam's intended rules and leave variant
inference out.
