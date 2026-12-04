import exec_io.{int, println}

fn each(list: List(a), f: fn(a) -> Nil) -> Nil {
  case list {
    [] -> Nil
    [first, ..rest] -> {
      f(first)
      each(rest, f)
    }
  }
}

pub fn main() -> Nil {
  let limit = 3
  let seen = ["kept", "alive"]
  each([1, 2, 3, 4, 5], fn(n) {
    case n > limit {
      True -> panic as { "over the limit: " <> int(n) <> " " <> exec_io.list(seen, fn(s) { s }) }
      False -> println(int(n))
    }
  })
}
