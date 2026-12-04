import exec_io.{int, println}

fn power(base: Int, exponent: Int) -> Int {
  case exponent {
    0 -> 1
    _ -> base * power(base, exponent - 1)
  }
}

pub fn main() -> Nil {
  println(int(power(2, 61)))
  println(int(-2 * power(2, 61)))
  println(int(power(-2, 61) * 2))
  println(int(power(2, 61) * 2))
}
