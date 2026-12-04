import exec_io.{bool, int, ints, println}

fn range(from: Int, to: Int, acc: List(Int)) -> List(Int) {
  case to < from {
    True -> acc
    False -> range(from, to - 1, [to, ..acc])
  }
}

fn reverse(list: List(a), acc: List(a)) -> List(a) {
  case list {
    [] -> acc
    [first, ..rest] -> reverse(rest, [first, ..acc])
  }
}

fn length(list: List(a), acc: Int) -> Int {
  case list {
    [] -> acc
    [_, ..rest] -> length(rest, acc + 1)
  }
}

fn sum(list: List(Int), acc: Int) -> Int {
  case list {
    [] -> acc
    [first, ..rest] -> sum(rest, acc + first)
  }
}

fn map(list: List(a), f: fn(a) -> b) -> List(b) {
  map_loop(list, f, [])
}

fn map_loop(list: List(a), f: fn(a) -> b, acc: List(b)) -> List(b) {
  case list {
    [] -> reverse(acc, [])
    [first, ..rest] -> map_loop(rest, f, [f(first), ..acc])
  }
}

fn filter(list: List(a), keep: fn(a) -> Bool, acc: List(a)) -> List(a) {
  case list {
    [] -> reverse(acc, [])
    [first, ..rest] ->
      case keep(first) {
        True -> filter(rest, keep, [first, ..acc])
        False -> filter(rest, keep, acc)
      }
  }
}

fn take(list: List(a), n: Int) -> List(a) {
  case n, list {
    0, _ | _, [] -> []
    _, [first, ..rest] -> [first, ..take(rest, n - 1)]
  }
}

fn last(list: List(a)) -> Result(a, Nil) {
  case list {
    [] -> Error(Nil)
    [x] -> Ok(x)
    [_, ..rest] -> last(rest)
  }
}

// Higher-order functions over long lists (shorter than a million elements:
// the interpreter is slow at calling closures in debug builds).
pub fn main() -> Nil {
  let numbers = range(1, 200_000, [])
  let doubled = map(numbers, fn(x) { x * 2 })
  println(int(sum(doubled, 0)))
  let evens = filter(numbers, fn(x) { x % 2 == 0 }, [])
  println(int(length(evens, 0)))
  let assert Ok(last_even) = last(evens)
  println(int(last_even))
  // Dropping a long list of boxed values.
  let strings = map(numbers, fn(_) { "s" <> "!" })
  println(int(length(strings, 0)))
}
