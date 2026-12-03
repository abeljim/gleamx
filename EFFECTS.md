<!--
  SPDX-License-Identifier: Apache-2.0
  SPDX-FileCopyrightText: 2026 The Gleam contributors
-->

# gleamx: algebraic effects for Gleam

gleamx is a fork of Gleam that adds Koka-style algebraic effects: effect
types tracked as row-polymorphic sets, inferred like any other type, and effect
handlers whose operations can resume zero, one or many times.

Existing Gleam code keeps compiling. A function that performs no effects has the
empty effect row and is printed exactly as it is in Gleam.

## Language

### Declaring an effect

```gleam
pub effect Raise {
  ctl raise(message: String) -> a
}

pub effect Ask(a) {
  fn ask() -> a
}

pub effect State(s) {
  ctl get() -> s
  ctl put(value: s) -> Nil
}

pub effect Choose {
  ctl flip() -> Bool
}
```

An effect is a named, possibly parameterised, set of operations.

- `fn` operations are tail-resumptive: the handler clause's value is the result
  of the operation, and the computation always continues. This is Koka's `fun`.
  `ask` above is one.
- `ctl` operations get the continuation as `resume`, which the clause may call
  zero times (abort), once, or many times (multi-shot). This is Koka's `ctl`.

Each operation becomes a function value in the module (`raise`, `ask`, `get`,
`put`, `flip`) that can be imported, qualified (`state.get()`), passed around and
called like any function.

### Effect types

A function type carries an effect row after `!`:

```gleam
fn(Int) -> Int                       // effects elided (see below)
fn(Int) -> Int ! {}                  // total: performs no effects
fn(Int) -> Int ! {Raise}             // may raise, nothing else
fn(Int) -> Int ! {Raise, State(Int)} // order does not matter
fn(a) -> b ! e                       // effect-polymorphic
fn(a) -> b ! {Raise | e}             // raise, plus whatever `e` is
```

Function definitions may annotate their effects after the return annotation:

```gleam
pub fn safe_div(a: Int, b: Int) -> Int ! {Raise} {
  case b {
    0 -> raise("division by zero")
    _ -> a / b
  }
}
```

An elided effect means:

| Where                                             | Elided effect means        |
| ------------------------------------------------- | -------------------------- |
| a function definition's own effect                | inferred                   |
| `fn(..) -> ..` inside a Gleam function signature  | a fresh inferred variable  |
| `fn(..) -> ..` in a custom type, alias or external| `{}` (total)               |

So `list.map(xs, fn(x) { raise("no") })` typechecks without changing the stdlib:
`map` is inferred as `fn(List(a), fn(a) -> b ! e) -> List(b) ! e`.

Externals are total, and callbacks passed to externals must be total, because
Erlang/JavaScript code cannot propagate an effect.

Rows use scoped labels (Leijen 2005): a row may contain the same effect twice,
and a handler removes the innermost one.

### Handling an effect

```gleam
pub fn catch(action: fn() -> a ! {Raise | e}) -> Result(a, String) ! e {
  handle {
    action()
  } with {
    raise(message) -> Error(message)   // ctl: resume not called = abort
    return(value) -> Ok(value)
  }
}

pub fn with_answer(action: fn() -> a ! {Ask(Int) | e}) -> a ! e {
  handle { action() } with {
    ask() -> 42                          // fn: the value is the result of ask()
  }
}

pub fn run_state(initial: s, action: fn() -> a ! {State(s) | e}) -> a ! e {
  let run = handle {
    let result = action()
    fn(_state) { result }
  } with {
    get() -> fn(state) { resume(state)(state) }
    put(new) -> fn(_) { resume(Nil)(new) }
  }
  run(initial)
}

pub fn all_choices(action: fn() -> a ! {Choose | e}) -> List(a) ! e {
  handle {
    [action()]
  } with {
    flip() -> list.append(resume(True), resume(False))  // multi-shot
  }
}
```

- `handle { body } with { clauses }` runs `body` with the clauses' effect
  handled. The effect is found from the operations named in the clauses, and
  every operation of the effect must have a clause.
- A clause for an `fn` operation returns the operation's result.
- A clause for a `ctl` operation has `resume: fn(result) -> r ! e` in scope,
  where `r` is the type of the whole `handle` expression and `e` the outer
  effects. Its value becomes the value of the `handle` expression.
- `return(x) -> ..` transforms the body's final value. It defaults to `x -> x`.
- Handlers are deep: `resume` runs the rest of the body under the same handler.
- Clause names may be qualified: `state.get() -> ..`.

`use` composes with handlers written as functions: `use <- catch`.

### Typing rules (informal)

Let the ambient effect `ε` be the effect row of the enclosing function.

- Calling `f : fn(A..) -> B ! ρ` requires `ρ = ε` after opening `ρ` (a closed
  row `{l..}` is opened to `{l.. | fresh}` when a variable is referenced, so
  calling a total function is allowed anywhere).
- A lambda's body is checked with a fresh ambient row, which becomes the
  lambda's effect.
- `handle { body } with { .. }` for effect `L` checks `body` with ambient
  `{L | ε}` and every clause with ambient `ε`.
- When a top-level function is generalised, an effect tail variable that occurs
  nowhere else in its type is closed. `fn add(a, b) { a + b }` is therefore
  `fn(Int, Int) -> Int ! {}` and prints as `fn(Int, Int) -> Int`.

## Implementation

### Types (`compiler-core/src/type_.rs`)

- `Type::Fn` gains `effects: Arc<Type>`.
- New `Type::EffectRow { labels: Vec<EffectLabel>, tail: Option<Arc<Type>> }`,
  where `tail` is a type variable bound to another row or unbound.
- `EffectLabel { package, module, name, arguments }` identifies an effect.
- Rows are unified with the scoped-label algorithm. Fresh tail variables needed
  during unification come from a dedicated id range because `unify` has no
  access to the environment.

### Runtime representation

Effectful code is compiled in direct style with a tagged yield on the slow path
("bubbling", as in Koka's JavaScript/C backends and Xie & Leijen's generalized
evidence passing):

- A pure return is the plain value.
- Performing an operation returns `Yield(label, op, args, k)`, a reserved value
  that no Gleam program can construct (`{'$gleamx_yield', ...}` on BEAM, an
  instance of a prelude class on JS).
- After every call that may yield, the caller checks for a yield and, if one is
  found, extends `k` with the rest of its own computation and returns it.
- A handler runs its body. A value goes to the `return` clause. A yield whose
  label it handles runs the clause with `resume = x -> handle(k(x))`. Any other
  yield is re-raised with `k` wrapped by the handler.

Total code is untouched: it never sees a yield, and functions compiled for
effects can be called from total code at no cost.

### Lowering (`compiler-core/src/effects.rs`)

A typed-AST to typed-AST pass shared by both targets. It runs on every function
or lambda whose effect row is not the closed empty row:

1. Subexpressions are put into A-normal form in evaluation order, but only up to
   the last subexpression that may yield.
2. Each call that may yield becomes `EffectBind { value, continuation }`, where
   `continuation` is a lambda holding the rest of the block.
3. `&&` and `||` that may yield become `case` so short-circuiting is kept.
4. Operation references become `Perform`, handler expressions `Handle`.

Back ends implement only `EffectBind`, `Perform` and `Handle`, plus the runtime
helpers (inlined per module on Erlang like `echo`, in the prelude on JS).

## Status

Working on both targets (see `test/effects`, run with `test/effects/run.sh`):
effect declarations, `fn` and `ctl` operations, inferred and annotated effect
rows, `handle ... with` including `return` clauses, multi-shot `resume`,
handlers nested for different effects, and effectful callbacks passed through
ordinary higher-order Gleam functions.

### Known limitations

- **Effect-polymorphic code is slower.** Any function that calls a callback
  of unknown effect, such as `list.map`, is compiled in effect-aware form even
  when every caller passes a total function. Existing higher-order code pays a
  closure allocation per callback call. The planned fix is to compile such
  functions twice and call the direct-style copy when the effect is known to
  be total.
- **Externals are total.** Callbacks passed to external functions must be
  total, so an effectful callback can't be given to, for example,
  `dict.fold`, whose Erlang implementation is external.
- **No `mask`, `finally`, `initially`, or named handlers** yet.
- **Effect annotations on anonymous functions** (`fn(x) -> a ! {E} { .. }`)
  are not supported yet; their effects are always inferred.
- **Unqualified imports of effects** (`import m.{type Raise}`) are not
  supported; refer to imported effects as `m.Raise`.
- **Deep recursion through effectful code** uses stack on JavaScript, as each
  call after a yielding call continues inside a closure.
- **Docs and the language server** show operations as functions but don't yet
  render effect declarations themselves.
