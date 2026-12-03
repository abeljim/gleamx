// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 The Gleam contributors

import effects/choose.{effect Choose, flip}

@external(erlang, "erlang", "display")
@external(javascript, "./effects_ffi.mjs", "show")
fn show(a: a) -> Nil

pub effect Raise {
  raise(message: String) -> a
}

pub effect Ask(a) {
  ask() -> a
}

fn safe_div(a: Int, b: Int) -> Int uses {Raise} {
  case b {
    0 -> raise("division by zero")
    _ -> a / b
  }
}

pub fn catch(action: fn() -> a uses {Raise, ..e}) -> Result(a, String) uses e {
  handle action() {
    raise(message, _resume) -> Error(message)
    value -> Ok(value)
  }
}

pub fn with_answer(
  answer: x,
  action: fn() -> a uses {Ask(x), ..e},
) -> a uses e {
  handle action() {
    ask(resume) -> resume(answer)
  }
}

fn append(a: List(x), b: List(x)) -> List(x) {
  case a {
    [] -> b
    [first, ..rest] -> [first, ..append(rest, b)]
  }
}

pub fn all_choices(action: fn() -> a uses {Choose, ..e}) -> List(a) uses e {
  handle [action()] {
    flip(resume) -> append(resume(True), resume(False))
  }
}

fn map(list: List(a), f: fn(a) -> b) -> List(b) {
  case list {
    [] -> []
    [first, ..rest] -> [f(first), ..map(rest, f)]
  }
}

pub fn main() {
  show(catch(fn() { safe_div(10, 2) }))
  show(catch(fn() { safe_div(10, 0) }))
  show(with_answer(42, fn() { ask() + ask() }))
  show(
    all_choices(fn() {
      let a = flip()
      let b = choose.flip()
      #(a, b)
    }),
  )
  show(catch(fn() { map([1, 2, 0, 4], fn(x) { safe_div(100, x) }) }))
  show(catch(fn() { map([1, 2, 5], fn(x) { safe_div(100, x) }) }))
  show(
    with_answer(10, fn() {
      catch(fn() {
        let x = ask()
        case x > 5 {
          True -> raise("too big")
          False -> x
        }
      })
    }),
  )
}
