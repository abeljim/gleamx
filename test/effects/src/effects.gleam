// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 The Gleam contributors

@external(erlang, "erlang", "display")
@external(javascript, "./effects_ffi.mjs", "show")
fn show(a: a) -> Nil

pub effect Raise {
  ctl raise(message: String) -> a
}

pub effect Ask(a) {
  fn ask() -> a
}

pub effect Choose {
  ctl flip() -> Bool
}

fn safe_div(a: Int, b: Int) -> Int ! {Raise} {
  case b {
    0 -> raise("division by zero")
    _ -> a / b
  }
}

pub fn catch(action: fn() -> a ! {Raise | e}) -> Result(a, String) ! e {
  handle {
    action()
  } with {
    raise(message) -> Error(message)
    return(value) -> Ok(value)
  }
}

pub fn with_answer(answer: x, action: fn() -> a ! {Ask(x) | e}) -> a ! e {
  handle {
    action()
  } with {
    ask() -> answer
  }
}

fn append(a: List(x), b: List(x)) -> List(x) {
  case a {
    [] -> b
    [first, ..rest] -> [first, ..append(rest, b)]
  }
}

pub fn all_choices(action: fn() -> a ! {Choose | e}) -> List(a) ! e {
  handle {
    [action()]
  } with {
    flip() -> append(resume(True), resume(False))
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
      let b = flip()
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
