import exec_io.{println}

fn double(n: Int) -> Int {
  n * 2
}

pub fn main() -> Nil {
  assert double(2) == 4
  assert [1, 2] == [1, 2]
  println("first asserts passed")
  let value = double(3)
  assert value == 7
  println("unreachable")
}
