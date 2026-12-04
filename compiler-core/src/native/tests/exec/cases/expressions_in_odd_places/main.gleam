//// Control flow in non-tail positions: cases, blocks, `let assert` and
//// short-circuit operators as arguments, fields, list elements and
//// operands; record updates of computed records.

import exec_io.{bool, int, ints, println}

pub type Config {
  Config(name: String, size: Int, tags: List(String), enabled: Bool)
}

fn default() -> Config {
  Config("default", 1, ["a"], False)
}

fn describe(config: Config) -> String {
  config.name
  <> ":"
  <> int(config.size)
  <> ":"
  <> exec_io.list(config.tags, fn(t) { t })
  <> ":"
  <> bool(config.enabled)
}

fn sign(n: Int) -> String {
  case n {
    0 -> "zero"
    _ if n < 0 -> "negative"
    _ -> "positive"
  }
}

fn first_two(list: List(Int)) -> #(Int, Int) {
  let assert [a, b, ..] = list
  #(a, b)
}

pub fn main() -> Nil {
  let n = 3
  // A case as an argument, an operand and a list element.
  println(
    sign(case n {
      3 -> -1
      _ -> 1
    }),
  )
  let total =
    case n > 2 {
      True -> 10
      False -> 20
    }
    + case n {
      3 -> 100
      _ -> 200
    }
  println(int(total))
  println(
    ints([
      case n {
        1 -> 1
        _ -> 2
      },
      {
        let x = n * 2
        x + 1
      },
      case [n] {
        [x] -> x
        _ -> 0
      },
    ]),
  )
  // Short-circuit operators as arguments.
  println(bool(n > 1 && n < 5) <> bool(n < 1 || n > 5) <> bool(!{ n == 3 }))
  // `let assert` inside expressions.
  let pair = first_two([n, n + 1, n + 2])
  println(int(pair.0 + pair.1))
  let inner = {
    let assert Ok(value) = Ok([1, 2])
    value
  }
  println(ints(inner))
  // Record updates of computed records.
  println(describe(Config(..default(), size: 5)))
  println(describe(Config(..default(), tags: ["x", "y"], enabled: True)))
  let base = default()
  let changed = Config(..base, name: base.name <> "!")
  println(describe(base) <> " " <> describe(changed))
  // A record whose fields are computed with control flow.
  let config =
    Config(
      name: case n {
        3 -> "three"
        _ -> "other"
      },
      size: { n * n },
      tags: case n > 0 {
        True -> ["positive"]
        False -> []
      },
      enabled: n == 3 && sign(n) == "positive",
    )
  println(describe(config))
  // Cases nested in cases' subjects and guards.
  let nested = case
    case n {
      3 -> Ok(n)
      _ -> Error(Nil)
    }
  {
    Ok(x) if x == n -> "ok, same"
    Ok(_) -> "ok"
    Error(_) -> "error"
  }
  println(nested)
}
