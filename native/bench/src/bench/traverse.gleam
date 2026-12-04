//// Read-only traversals of a shared list: fold, contains, length.
import gleam/int
import gleam/io
import gleam/list

fn round(xs: List(Int), times: Int, acc: Int) -> Int {
  case times {
    0 -> acc
    _ -> {
      let total = list.fold(xs, 0, fn(acc, x) { acc + x })
      let found = case list.contains(xs, times) {
        True -> 1
        False -> 0
      }
      round(xs, times - 1, acc + total % 1000 + found + list.length(xs))
    }
  }
}

pub fn main() {
  io.println(int.to_string(round(range_loop(1_000_000, 1, []), 100, 0)))
}

fn range_loop(i: Int, from: Int, acc: List(Int)) -> List(Int) {
  case i < from {
    True -> acc
    False -> range_loop(i - 1, from, [i, ..acc])
  }
}
