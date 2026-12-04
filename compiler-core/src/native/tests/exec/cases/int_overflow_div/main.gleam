import exec_io.{int, println}

fn divide(a: Int, b: Int) -> Int {
  a / b
}

pub fn main() -> Nil {
  let min = -4_611_686_018_427_387_904
  println(int(min % -1))
  println(int(divide(min, 1)))
  println(int(divide(min + 1, -1)))
  println(int(divide(min, -1)))
}
