import exec_io.{int, println}

fn parse(n: Int) -> Result(Int, String) {
  case n > 0 {
    True -> Ok(n)
    False -> Error("not positive")
  }
}

pub fn main() -> Nil {
  let assert Ok(a) = parse(1)
  let assert [x, y, ..] = [a, 2, 3]
  println("matched " <> int(x + y))
  let big = [1, 2, 3]
  let assert Ok(b) = parse(-1)
  println("unreachable " <> int(b) <> int(a))
  println(exec_io.ints(big))
}
