<!--
  SPDX-License-Identifier: Apache-2.0
  SPDX-FileCopyrightText: 2026 The Gleam contributors
-->

# gleamx: algebraic effects for Gleam

gleamx is a fork of Gleam that adds Koka-style algebraic effects: effect
types tracked as row-polymorphic sets, inferred like any other type, and effect
handlers whose operations can resume zero, one or many times.

The semantics follow Koka. The syntax follows Gleam: no new keywords (`effect`,
`uses` and `handle` are only special where nothing else could appear), handlers
look like `case`, the continuation is an ordinary named argument, and the rest
of an effect row is written with `..` as in list patterns.

Existing Gleam code keeps compiling. A function that performs no effects has the
empty effect row and is printed exactly as it is in Gleam.

## Installing

The compiler is installed as `gleamx`, so it can sit alongside the upstream
`gleam`. It needs a recent stable Rust (1.95 is too old; 1.100 works), plus
Erlang/OTP and Node.js to run programs on each target.

```sh
git clone --branch effects https://github.com/abeljim/gleamx.git
cd gleamx
cargo install --path gleam-bin --locked   # installs ~/.cargo/bin/gleamx
gleamx --version
```

With Nix, the repository is a flake, which also works on NixOS:

```sh
nix profile install github:abeljim/gleamx/effects   # or: nix run github:abeljim/gleamx/effects -- --version
```

Use it exactly like `gleam`: `gleamx new`, `gleamx run`, `gleamx test`,
`gleamx format`. To use the ported standard library and packages, depend on
them by path; [gleamx_playground](https://github.com/abeljim/gleamx_playground)
shows the layout.

## Language

### Declaring an effect

```gleam
pub effect Raise {
  raise(message: String) -> a
}

pub effect Ask(a) {
  ask() -> a
}

pub effect State(s) {
  get() -> s
  put(value: s) -> Nil
}
```

An effect is a named, possibly parameterised, set of operations. Each operation
becomes a function in the module (`raise`, `ask`, `get`, `put`) that can be
imported, qualified (`state.get()`), passed around and called like any other.

### Effect types

A function type lists the effects it may perform after `uses`:

```gleam
fn(Int) -> Int                          // effects elided (see below)
fn(Int) -> Int uses {}                  // total: performs no effects
fn(Int) -> Int uses {Raise}             // may raise, nothing else
fn(Int) -> Int uses {Raise, State(Int)} // order does not matter
fn(a) -> b uses e                       // effect-polymorphic
fn(a) -> b uses {Raise, ..e}            // raise, plus whatever `e` is
```

Function definitions may list their effects after the return annotation:

```gleam
pub fn safe_div(a: Int, b: Int) -> Int uses {Raise} {
  case b {
    0 -> raise("division by zero")
    _ -> a / b
  }
}
```

An elided effect means:

| Where                                              | Elided effect means       |
| -------------------------------------------------- | ------------------------- |
| a function definition's own effects                | inferred                  |
| `fn(..) -> ..` inside a Gleam function signature   | a fresh inferred variable |
| `fn(..) -> ..` in a custom type, alias or external | `{}` (total)              |

So `list.map(xs, fn(x) { raise("no") })` typechecks without changing the
standard library: `map` is inferred as
`fn(List(a), fn(a) -> b uses e) -> List(b) uses e`.

Erlang and JavaScript code can't propagate an effect, so a function that is
only implemented externally is total, and so are the callbacks it takes. A
function that has an external implementation *and* a Gleam body has its effects
inferred from the body: callers whose callbacks are total use the external, and
callers whose callbacks perform effects use the Gleam body (see "Two copies").
This is how the standard library's `dict.fold` keeps using `maps:fold` while
also accepting effectful callbacks.

Rows use scoped labels (Leijen 2005): a row may contain the same effect twice,
and a handler removes the innermost one.

### Importing an effect

```gleam
import my/exn.{effect Raise, raise}

fn f() -> Int uses {Raise} { raise("no") }
fn g() -> Int uses {exn.Raise} { exn.raise("no") }
```

### Handling an effect

`handle` looks like `case`: a subject expression, then clauses.

```gleam
pub fn catch(action: fn() -> a uses {Raise, ..e}) -> Result(a, String) uses e {
  handle action() {
    raise(message, _resume) -> Error(message)
    value -> Ok(value)
  }
}

pub fn with_answer(answer: x, action: fn() -> a uses {Ask(x), ..e}) -> a uses e {
  handle action() {
    ask(resume) -> resume(answer)
  }
}

pub fn run_state(initial: s, action: fn() -> a uses {State(s), ..e}) -> a uses e {
  let run = handle action() {
    get(resume) -> fn(state) { resume(state)(state) }
    put(new, resume) -> fn(_) { resume(Nil)(new) }
    result -> fn(_state) { result }
  }
  run(initial)
}

pub fn all_choices(action: fn() -> a uses {Choose, ..e}) -> List(a) uses e {
  handle [action()] {
    flip(resume) -> list.append(resume(True), resume(False))
  }
}
```

- `handle subject { clauses }` evaluates `subject` with the clauses' effect
  handled. A block works as a subject: `handle { .. } { .. }`. The effect is
  found from the operations named by the clauses, and every operation of the
  effect must have a clause.
- An operation clause binds the operation's arguments followed by the
  continuation, conventionally named `resume`. It has the type
  `fn(result) -> r uses e`, where `r` is the type of the whole `handle`
  expression and `e` the effects outside it. Calling it zero times aborts, once
  resumes, and more than once explores several outcomes. An unused
  continuation gets the usual unused variable warning, so write `_resume`.
- The clause's value becomes the value of the `handle` expression.
- A clause with no parentheses, such as `value -> Ok(value)`, receives the
  subject's final value, like a catch-all clause in `case`. Without one, the
  value is returned as it is.
- Handlers are deep: `resume` runs the rest of the subject under the same
  handler.
- Clause names may be qualified: `state.get(resume) -> ..`.
- `handle` is only special when followed on the same line by the start of an
  expression other than `(`, so it can still be used as a name.

`use` composes with handlers written as functions: `use <- catch`.

### Ambient effects

An effect whose operations all have default implementations, given with
`@external`, is *ambient*. Printing is the standard example:

```gleam
// gleam/io
pub effect Console {
  @external(erlang, "gleam_stdlib", "print")
  @external(javascript, "../gleam_stdlib.mjs", "print")
  print(string: String) -> Nil
}

pub fn println(string: String) -> Nil {
  print(string <> "\n")
}
```

- Ambient effects are tracked like any other: `println` is inferred as
  `fn(String) -> Nil uses {io.Console}`.
- They never need handling. An operation performed with no handler active runs
  its default, so `main`, `process.spawn` callbacks, tests and other code
  called from Erlang or JavaScript can print without a handler.
- A function that performs only ambient effects is accepted wherever a total
  function is expected: a row that can't be extended silently drops ambient
  effects instead of failing to unify.
- They can still be handled, to redirect or silence output:

  ```gleam
  handle greet("world") {
    io.print(text, resume) -> {
      io.print(">> " <> text)
      resume(Nil)
    }
  }
  ```

  Because ambient code may have been accepted as total, ambient operations
  never yield. The innermost handler's clause runs where the operation is
  performed, with that handler removed so the clause can perform the same
  effect. Each clause must therefore call its continuation exactly once, as the
  last thing it does, and may perform only ambient effects itself.

Handlers for ambient effects are kept on a stack per effect: in the process
dictionary on Erlang and in a module-level map on JavaScript. If the subject
of an ambient handler yields another effect, its continuation reinstalls the
handler when resumed.

### Typing rules (informal)

Let the ambient effect `ε` be the effect row of the enclosing function.

- Calling `f : fn(A..) -> B uses ρ` requires `ρ = ε` after opening `ρ` (a closed
  row `{l..}` is opened to `{l.., ..fresh}`, so calling a total function is
  allowed anywhere). Functions referenced without being called are opened the
  same way.
- A lambda's body is checked with a fresh ambient row, which becomes the
  lambda's effect.
- `handle subject { .. }` for effect `L` checks `subject` with ambient
  `{L, ..ε}` and every clause with ambient `ε`.
- When a top-level function is generalised, an effect tail variable that occurs
  nowhere else in its type is closed. `fn add(a, b) { a + b }` is therefore
  `fn(Int, Int) -> Int uses {}` and prints as `fn(Int, Int) -> Int`.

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
- A handler runs its subject. A value goes to the value clause. A yield whose
  label it handles runs the clause with the continuation `x -> handle(k(x))`.
  Any other yield is passed on with `k` wrapped by the handler.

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
4. A handler's subject and clauses become functions.

Back ends implement only `EffectBind`, `Perform` and `Handle`, plus the runtime
helpers (inlined per module on Erlang like `echo`, in the prelude on JS).

### Two copies

A function whose effects are just a variable, such as
`list.fold : fn(List(a), b, fn(b, a) -> b uses e) -> b uses e`, is
effect-polymorphic: it performs effects only when its caller passes a callback
that does. Such functions are compiled twice:

- `fold`, the direct copy, is lowered as if `e` were `{}`. It is exactly the
  code upstream Gleam produces, including JavaScript's self tail-call loop.
- `fold$effects`, the effectful copy, is lowered as usual.

The function's value constructor records `effectful_copy: true`. Each
reference to it, whether a call or a value, picks `fold` when its effects are
total where it is used and `fold$effects` otherwise. Inside the direct copy the
function's own effect variable counts as total, so its calls to other
polymorphic functions use their direct copies too. On JavaScript, unqualified
imports of a function whose effectful copy is used also import that copy.

Existing higher-order Gleam code therefore runs exactly as before; only code
that actually passes effectful callbacks pays for effects.

If the function has an external implementation, the direct copy is that
external and the effectful copy is compiled from its Gleam body.

Functions that call each other are typed together and share their type
variables. An effect variable is closed at generalisation only if no function
in the group mentions it outside its own effect row; otherwise a total helper
in the group could make the whole group look total.

## Status

Working on both targets (see `test/effects`, run with `test/effects/run.sh`):
effect declarations, inferred and annotated effect rows, `handle` with value
clauses, multi-shot continuations, handlers nested for different effects,
effects imported from other modules, and effectful callbacks passed through
ordinary higher-order Gleam functions.

### Known limitations

- **Compiled code is larger.** Every effect-polymorphic function has two
  copies, and every module using effects carries the Erlang runtime helpers.
- **No tail-resumptive fast path.** A clause such as `ask(resume) ->
  resume(42)` still goes through the general yield and resume machinery.
  Detecting clauses that end by calling the continuation would let them run
  without capturing it.
- **Externals without a Gleam body are total**, as are the callbacks they
  take. Give such a function a Gleam body to let it accept effectful
  callbacks. A body used for effectful callbacks must not mutate shared state,
  since a continuation may be resumed more than once.
- **Functions stored in custom types are total** unless the type has an effect
  parameter, so `gleam/dynamic/decode` decoders can't perform effects.
- **No `mask`, `finally`, `initially`, or named handlers** yet.
- **Ambient handlers aren't removed if their subject crashes on Erlang**, as the
  code generator can't emit `try ... after` yet. This only matters if the
  process carries on after catching the crash.
- **Effect annotations on anonymous functions** (`fn(x) -> a uses {E} { .. }`)
  are not supported yet; their effects are always inferred.
- **Deep recursion through effectful code** uses stack on JavaScript, as each
  call after a yielding call continues inside a closure.
- **Docs and the language server** show operations as functions but don't yet
  render effect declarations themselves.
