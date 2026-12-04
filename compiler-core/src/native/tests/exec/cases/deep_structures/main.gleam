//// Structures nested a million deep (not lists): comparing and freeing
//// them must not recurse on the C stack.

import exec_io.{bool, int, println}

pub type Nest {
  Wrap(Nest, Int)
  Pair(Nest, Nest)
  Core
}

fn wrap(n: Int, acc: Nest) -> Nest {
  case n {
    0 -> acc
    _ -> wrap(n - 1, Wrap(acc, n))
  }
}

fn depth(nest: Nest, acc: Int) -> Int {
  case nest {
    Core -> acc
    Wrap(inner, _) -> depth(inner, acc + 1)
    Pair(left, _) -> depth(left, acc + 1)
  }
}

fn tuples(n: Int, acc: #(Int, List(#(Int, String)))) -> #(Int, List(#(Int, String))) {
  case n {
    0 -> acc
    _ -> tuples(n - 1, #(n, [#(acc.0, "x")]))
  }
}

fn nested_lists(n: Int, acc: List(List(Int))) -> List(List(Int)) {
  case n {
    0 -> acc
    _ -> nested_lists(n - 1, [[n], ..acc])
  }
}

pub fn main() -> Nil {
  let a = wrap(1_000_000, Core)
  let b = wrap(1_000_000, Core)
  println(int(depth(a, 0)))
  println(bool(a == b))
  let c = wrap(999_999, Wrap(Core, 0))
  println(bool(a == c))
  // Two deep structures sharing a deep part.
  let shared = Pair(a, Pair(b, a))
  println(int(depth(shared, 0)))
  let t = tuples(100_000, #(0, []))
  println(int(t.0))
  let lists = nested_lists(100_000, [])
  println(bool(lists == nested_lists(100_000, [])))
}
