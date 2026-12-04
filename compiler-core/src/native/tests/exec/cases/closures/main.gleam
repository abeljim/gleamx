import exec_io.{int, ints, println}

fn compose(f: fn(b) -> c, g: fn(a) -> b) -> fn(a) -> c {
  fn(x) { f(g(x)) }
}

fn adder(n: Int) -> fn(Int) -> Int {
  fn(x) { x + n }
}

fn curry3(f: fn(a, b, c) -> d) -> fn(a) -> fn(b) -> fn(c) -> d {
  fn(a) { fn(b) { fn(c) { f(a, b, c) } } }
}

fn twice(f: fn(a) -> a) -> fn(a) -> a {
  fn(x) { f(f(x)) }
}

fn map(list: List(a), f: fn(a) -> b) -> List(b) {
  case list {
    [] -> []
    [first, ..rest] -> [f(first), ..map(rest, f)]
  }
}

fn apply_all(fs: List(fn(Int) -> Int), x: Int) -> List(Int) {
  map(fs, fn(f) { f(x) })
}

pub type Counter {
  Counter(increment: fn(Int) -> Counter, value: Int)
}

fn counter(value: Int) -> Counter {
  Counter(increment: fn(by) { counter(value + by) }, value: value)
}

pub fn main() -> Nil {
  let add1 = adder(1)
  let add10 = adder(10)
  println(int(add1(1)) <> " " <> int(add10(1)))
  let add11 = compose(add1, add10)
  println(int(add11(0)))
  // Closures capturing closures capturing closures.
  let add22 = compose(add11, add11)
  let add44 = twice(add22)
  println(int(add44(0)))
  println(int(twice(twice(twice(add1)))(0)))

  // Three levels of capture: the innermost function uses variables of
  // both enclosing functions and of `main`.
  let base = 100
  let label = "sum: "
  let f = fn(a) {
    let doubled = a * 2
    fn(b) {
      let tripled = b * 3
      fn(c) { label <> int(base + doubled + tripled + c + a) }
    }
  }
  println(f(1)(2)(3))
  let g = f(10)
  println(g(1)(1) <> " " <> g(2)(2))

  let join3 = curry3(fn(a, b, c) { a <> b <> c })
  let with_a = join3("a")
  println(with_a("b")("c") <> " " <> with_a("x")("y"))

  // A list of closures, some capturing heap values.
  let words = ["one", "two"]
  let fs = [
    add1,
    add10,
    fn(x) { x * x },
    fn(x) { x - list_length(words) },
    compose(add1, fn(x) { x * 100 }),
  ]
  println(ints(apply_all(fs, 7)))
  println(ints(apply_all(fs, -1)))

  // A closure stored in a record, calling itself through the record.
  let c = counter(0)
  let c = c.increment(5)
  let c = c.increment(10)
  println(int(c.value))

  // Shadowed captured variable: the closure keeps the old value.
  let x = 1
  let get_x = fn() { x }
  let x = x + 41
  println(int(get_x()) <> " " <> int(x))

  // Immediately called anonymous functions.
  println(int({ fn(a, b) { a - b } }(10, 3)))
  println(int(fn(n) { n * 3 }(5)))
}

fn list_length(list: List(a)) -> Int {
  case list {
    [] -> 0
    [_, ..rest] -> 1 + list_length(rest)
  }
}
