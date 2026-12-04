//// List building and traversal: map, filter, fold, reverse.

import gleam/int
import gleam/io
import gleam/list

fn round(xs: List(Int), times: Int, acc: Int) -> Int {
  case times {
    0 -> acc
    _ -> {
      let total =
        xs
        |> list.map(fn(x) { x * 2 + 1 })
        |> list.filter(fn(x) { x % 3 != 0 })
        |> list.reverse
        |> list.fold(0, fn(acc, x) { { acc + x } % 1_000_000_007 })
      round(xs, times - 1, { acc + total } % 1_000_000_007)
    }
  }
}

pub fn main() {
  let xs = range(1, 1_000_000)
  io.println(int.to_string(round(xs, 20, 0)))
}

/// `[from, from + 1, ..., to]`.
fn range(from: Int, to: Int) -> List(Int) {
  range_loop(to, from, [])
}

fn range_loop(i: Int, from: Int, acc: List(Int)) -> List(Int) {
  case i < from {
    True -> acc
    False -> range_loop(i - 1, from, [i, ..acc])
  }
}
