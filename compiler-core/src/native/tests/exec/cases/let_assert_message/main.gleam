import exec_io.{println}

pub type Shape {
  Square(Int)
  Circle(Int)
}

fn describe(shape: Shape, prefix: String) -> String {
  let assert Square(n) = shape as "unreachable"
  let assert [first, ..] = [prefix, "unused"]
    as { "no first element in " <> prefix }
  first <> exec_io.int(n)
}

fn check(list: List(Int), name: String) -> Nil {
  let assert [_, _] = list as { "expected two elements in " <> name }
  println(name <> " has two elements")
}

pub fn main() -> Nil {
  println(describe(Square(2), "s"))
  check([1, 2], "first")
  check([1, 2, 3], "second")
  println("unreachable")
}
