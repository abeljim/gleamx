import exec_io.{int, println}

fn grow(n: Int, step: Int) -> Int {
  println(int(n))
  grow(n + step, step)
}

pub fn main() -> Nil {
  let max = 4_611_686_018_427_387_903
  println(int(max - 1 + 1))
  let _ = grow(max - 2, 1)
  Nil
}
