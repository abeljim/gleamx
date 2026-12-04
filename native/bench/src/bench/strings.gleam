//// String building and splitting.

import gleam/int
import gleam/io
import gleam/list
import gleam/string
import gleam/string_tree

pub fn main() {
  let text =
    range(1, 200_000)
    |> list.fold(string_tree.new(), fn(tree, i) {
      string_tree.append(tree, int.to_string(i) <> ",")
    })
    |> string_tree.to_string
  let total =
    text
    |> string.split(",")
    |> list.fold(0, fn(acc, part) {
      case int.parse(part) {
        Ok(n) -> acc + n
        Error(_) -> acc
      }
    })
  io.println(int.to_string(total + string.length(text)))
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
