import exec_io.{int, println}

fn negate(n: Int) -> Int {
  -n
}

pub fn main() -> Nil {
  let min = -4_611_686_018_427_387_904
  println(int(negate(min + 1)))
  println(int(0 - { min + 1 }))
  println(int(negate(min)))
}
