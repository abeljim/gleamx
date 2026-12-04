//// `main` returning an unboxed Float: the entry calls its `$boxed` wrapper
//// and drops the boxed result.

import exec_io

fn half(x: Float) -> Float {
  x /. 2.0
}

pub fn main() -> Float {
  exec_io.println("returning a Float")
  half(5.0) +. 0.25
}
