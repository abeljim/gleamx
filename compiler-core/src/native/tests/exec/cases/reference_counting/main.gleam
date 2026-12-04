//// Values used in only some branches, unused values, values shared by
//// several structures: every path must free exactly what it owns.

import exec_io.{identity, int, ints, println}

pub type Pair {
  Pair(left: List(Int), right: List(Int))
}

fn make(n: Int) -> List(Int) {
  case n {
    0 -> []
    _ -> [n, ..make(n - 1)]
  }
}

fn unused_arguments(a: List(Int), b: String, _c: #(Int, Int), n: Int) -> Int {
  n
}

fn used_in_one_branch(list: List(Int), other: String, flag: Bool) -> String {
  case flag {
    True -> ints(list)
    False -> other
  }
}

fn used_in_guard_only(list: List(Int), n: Int) -> String {
  case n {
    _ if list == [1] -> "list is [1]"
    0 -> "zero"
    _ -> "other"
  }
}

fn used_after_case(list: List(Int), n: Int) -> String {
  let label = case n {
    0 -> "zero"
    1 -> ints(list)
    _ -> "many"
  }
  label <> " then " <> ints(list)
}

fn shared(list: List(Int)) -> Pair {
  // The same list in both fields, and in a closure.
  let f = fn() { list }
  Pair(list, f())
}

fn field_outlives_record(n: Int) -> List(Int) {
  let pair = Pair(make(n), make(n + 1))
  // `pair` is dead after this: its field must survive.
  pair.right
}

fn first_or(list: List(String), default: String) -> String {
  case list {
    [first, ..] -> first
    [] -> default
  }
}

fn discard_results() -> Nil {
  let _ = make(100)
  let _unused = Pair(make(3), [])
  make(5)
  "a string" <> " concatenated"
  fn(x) { x + 1 }
  Nil
}

fn repeated_argument(x: List(Int)) -> #(List(Int), List(Int), List(Int)) {
  #(x, x, x)
}

pub fn main() -> Nil {
  println(int(unused_arguments(make(10), "s" <> "t", #(1, 2), 7)))
  println(used_in_one_branch(make(3), "other" <> "!", True))
  println(used_in_one_branch(make(3), "other" <> "!", False))
  println(used_in_guard_only([1], 5) <> " " <> used_in_guard_only([2], 0))
  println(used_after_case(make(2), 0))
  println(used_after_case(make(2), 1))
  println(used_after_case(make(2), 2))
  let pair = shared(make(4))
  println(ints(pair.left) <> ints(pair.right))
  println(ints(field_outlives_record(3)))
  println(first_or(["x" <> "y", "z"], "none") <> first_or([], "none"))
  discard_results()
  let triple = repeated_argument(make(2))
  println(ints(triple.0) <> ints(triple.1) <> ints(triple.2))
  // Values through an external that dups its argument.
  let list = make(3)
  let same = identity(list)
  let boxed = identity(Pair(list, same))
  println(ints(same) <> ints(boxed.left) <> int(identity(5)) <> identity("s"))
  // A closure capturing a value it never uses again after being called once.
  let big = make(1000)
  let summarise = fn() { int(sum(big, 0)) }
  println(summarise())
  println(summarise())
  // A value captured by a closure that is never called.
  let _never = fn() { ints(make(5)) <> ints(big) }
  Nil
}

fn sum(list: List(Int), acc: Int) -> Int {
  case list {
    [] -> acc
    [first, ..rest] -> sum(rest, acc + first)
  }
}
