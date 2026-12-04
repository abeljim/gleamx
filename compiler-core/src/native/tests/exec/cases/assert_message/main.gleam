import exec_io.{int, println}

fn is_small(n: Int) -> Bool {
  n < 10
}

fn check(n: Int) -> Nil {
  assert is_small(n) as { "too big: " <> int(n) }
  println("small: " <> int(n))
}

pub fn main() -> Nil {
  check(1)
  check(9)
  check(10)
  check(2)
}
