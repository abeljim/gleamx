//// Float arithmetic in a loop (unboxed Floats: no allocation).

import gleam/float
import gleam/io

fn loop(i: Int, n: Int, x: Float, acc: Float) -> Float {
  case i > n {
    True -> acc
    False -> {
      let x = x *. 1.000001 +. 0.5
      let acc = acc +. x /. { x +. 1.0 }
      loop(i + 1, n, x -. 0.5, acc)
    }
  }
}

pub fn main() {
  io.println(float.to_string(loop(1, 10_000_000, 1.0, 0.0)))
}
