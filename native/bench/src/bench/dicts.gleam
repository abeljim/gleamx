//// Dict inserts and lookups.

import gleam/dict
import gleam/int
import gleam/io
import gleam/list

pub fn main() {
  let d =
    range(1, 300_000)
    |> list.fold(dict.new(), fn(d, i) { dict.insert(d, i * 7 % 1_000_003, i) })
  let total =
    range(1, 300_000)
    |> list.fold(0, fn(acc, i) {
      case dict.get(d, i) {
        Ok(v) -> acc + v
        Error(_) -> acc
      }
    })
  io.println(int.to_string(total + dict.size(d)))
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
