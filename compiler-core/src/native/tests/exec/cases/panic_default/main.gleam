import exec_io.{println}

fn choose(n: Int) -> String {
  case n {
    0 -> "zero"
    1 -> "one"
    _ -> panic
  }
}

pub fn main() -> Nil {
  println(choose(0))
  println(choose(1))
  println(choose(2))
}
