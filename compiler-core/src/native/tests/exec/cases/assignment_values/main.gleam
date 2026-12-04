//// An assignment's value is the assigned value, also when it is the last
//// statement of a function or block; `assert`'s value is Nil.

import exec_io.{int, ints, println}

fn last_let(x: Int) -> Int {
  let y = x + 1
}

fn last_let_assert(r: Result(List(Int), Nil)) -> Result(List(Int), Nil) {
  let assert Ok([_, ..]) = r
}

fn last_destructure(pair: #(Int, List(Int))) -> #(Int, List(Int)) {
  let #(_, _) = pair
}

fn last_assert(x: Int) -> Nil {
  assert x > 0
}

pub fn main() -> Nil {
  println(int(last_let(1)))
  let assert Ok(list) = last_let_assert(Ok([1, 2]))
  println(ints(list))
  let pair = last_destructure(#(3, [4]))
  println(int(pair.0) <> ints(pair.1))
  let nil = last_assert(1)
  case nil {
    Nil -> println("Nil")
  }
  let from_block = {
    let a = [5, 6]
    let assert [_, ..] as c = a
  }
  println(ints(from_block))
}
