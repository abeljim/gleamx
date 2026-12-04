//// A tight loop of fixnum arithmetic.

import gleam/int
import gleam/io

fn loop(i: Int, n: Int, acc: Int) -> Int {
  case i > n {
    True -> acc
    False -> loop(i + 1, n, { acc + i * 3 } % 1_000_000_007)
  }
}

pub fn main() {
  io.println(int.to_string(loop(1, 50_000_000, 0)))
}
