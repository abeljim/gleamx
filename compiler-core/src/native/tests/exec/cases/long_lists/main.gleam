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

pub fn main() -> Nil {
  let million = range(1, 1_000_000, [])
  println(int(length(million, 0)))
  println(int(sum(million, 0)))
  let reversed = reverse(million, [])
  println(ints(take(reversed, 5)))
  let doubled = map(million, fn(x) { x * 2 })
  println(int(sum(doubled, 0)))
  let evens = filter(million, fn(x) { x % 2 == 0 }, [])
  println(int(length(evens, 0)))
  let assert Ok(last_even) = last(evens)
  println(int(last_even))
  // A million element list compared with itself and a copy.
  println(bool(million == million) <> " " <> bool(million == reverse(reversed, [])))
  println(bool(million == doubled))
  // Lists of lists.
  let nested = map(take(million, 1000), fn(n) { range(1, n % 10, []) })
  println(int(length(nested, 0)))
  println(ints(map(take(nested, 4), fn(l) { length(l, 0) })))
  // Dropping a long list of boxed values.
  let strings = map(million, fn(_) { "s" <> "!" })
  println(int(length(strings, 0)))
}
