//// Tail calls between functions of different arities (some passing
//// arguments on the stack), through closures and through function
//// references, a million times each: none of them may grow the stack.

import exec_io.{int, println}
import other

fn one(n: Int) -> Int {
  case n {
    0 -> 0
    _ -> three(n - 1, 1, 2)
  }
}

fn three(n: Int, a: Int, b: Int) -> Int {
  case n {
    0 -> a + b
    _ -> eight(n - 1, a, b, 3, 4, 5, 6, 7)
  }
}

fn eight(n: Int, a: Int, b: Int, c: Int, d: Int, e: Int, f: Int, g: Int) -> Int {
  case n {
    0 -> a + b + c + d + e + f + g
    _ -> twelve(n - 1, a, b, c, d, e, f, g, 8, 9, 10, "eleven")
  }
}

fn twelve(
  n: Int,
  a: Int,
  b: Int,
  c: Int,
  d: Int,
  e: Int,
  f: Int,
  g: Int,
  h: Int,
  i: Int,
  j: Int,
  k: String,
) -> Int {
  case n {
    0 -> a + b + c + d + e + f + g + h + i + j + other.length(k)
    _ -> one(n - 1)
  }
}

fn via_closure(n: Int, step: fn(Int, fn(Int) -> Int) -> Int) -> Int {
  case n {
    0 -> 0
    _ -> step(n - 1, fn(m) { via_closure(m, step) })
  }
}

fn via_reference(n: Int, f: fn(Int, Int, Int, Int, Int, Int, Int, Int) -> Int) -> Int {
  case n {
    0 -> 0
    _ -> f(n - 1, 0, 0, 0, 0, 0, 0, 0)
  }
}

fn many(n: Int, a: Int, b: Int, c: Int, d: Int, e: Int, f: Int, g: Int) -> Int {
  via_reference(n, many)
}

pub fn main() -> Nil {
  println(int(one(1_000_000)))
  println(int(one(5)))
  println(int(one(6)))
  println(int(one(7)))
  println(int(via_closure(1_000_000, fn(m, k) { k(m) })))
  println(int(via_reference(1_000_000, many)))
  println(int(other.bounce(1_000_000, "x")))
}
