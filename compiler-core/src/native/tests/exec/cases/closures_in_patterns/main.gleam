//// Closures created in case clauses, guards and joins, capturing pattern
//// variables, join parameters and other closures.

import exec_io.{int, ints, println}

pub type Op {
  Add(Int)
  Mul(Int)
  Compose(Op, Op)
  Const(String)
}

fn to_function(op: Op) -> fn(Int) -> Int {
  case op {
    Add(n) | Mul(n) if n == 0 -> fn(x) { x }
    Add(n) -> fn(x) { x + n }
    Mul(n) -> fn(x) { x * n }
    Compose(first, second) -> {
      let f = to_function(first)
      let g = to_function(second)
      fn(x) { g(f(x)) }
    }
    Const(label) -> fn(_) { string_length(label, 0) }
  }
}

fn string_length(s: String, acc: Int) -> Int {
  case s {
    "" -> acc
    _ -> acc + 1
  }
}

fn map(list: List(a), f: fn(a) -> b) -> List(b) {
  case list {
    [] -> []
    [first, ..rest] -> [f(first), ..map(rest, f)]
  }
}

fn filter_with_guard(list: List(Int), limit: Int) -> List(Int) {
  let keep = fn(x) {
    // The guard uses a captured variable.
    case x {
      _ if x > limit -> True
      _ if x == limit -> True
      _ -> False
    }
  }
  filter(list, keep)
}

fn filter(list: List(a), keep: fn(a) -> Bool) -> List(a) {
  case list {
    [] -> []
    [first, ..rest] ->
      case keep(first) {
        True -> [first, ..filter(rest, keep)]
        False -> filter(rest, keep)
      }
  }
}

fn make_counter_pair(start: Int) -> #(fn() -> Int, fn(Int) -> Int) {
  let get = fn() { start }
  let add = fn(n) { get() + n }
  #(get, add)
}

fn joined(flag: Bool, n: Int) -> fn(Int) -> List(Int) {
  // `base` is a join parameter: the closure is created after the join.
  let base = case flag {
    True -> [n, n]
    False -> [n]
  }
  let extra = case n {
    0 -> 100
    _ -> n * 10
  }
  fn(x) { [x, extra, ..base] }
}

fn call_twice(f: fn(Int) -> Int, x: Int) -> Int {
  f(f(x))
}

pub fn main() -> Nil {
  let ops = [
    Add(0),
    Add(5),
    Mul(3),
    Mul(0),
    Compose(Add(1), Mul(10)),
    Compose(Compose(Add(1), Add(2)), Compose(Mul(2), Const("x"))),
    Const(""),
  ]
  let functions = map(ops, to_function)
  println(ints(map(functions, fn(f) { f(7) })))
  println(ints(map(functions, fn(f) { call_twice(f, 2) })))
  println(ints(filter_with_guard([1, 5, 3, 9, 4], 4)))
  let #(get, add) = make_counter_pair(40)
  println(int(get()) <> " " <> int(add(2)))
  println(ints(joined(True, 1)(9)) <> ints(joined(False, 0)(8)))
  // A closure capturing a closure capturing a list, called after the list
  // went out of scope everywhere else.
  let f = {
    let list = [1, 2, 3]
    let g = fn() { list }
    fn(x) { [x, ..g()] }
  }
  println(ints(f(0)) <> ints(f(-1)))
  // Anonymous functions with discarded and shadowing parameters.
  let x = 5
  let h = fn(x, _) { fn(x) { x * 2 }(x + 1) }
  println(int(h(x, "ignored")) <> " " <> int(x))
}
