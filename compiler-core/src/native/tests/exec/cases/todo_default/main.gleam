import exec_io.{println}

fn later(x: Int) -> String {
  case x > 0 {
    True -> "positive"
    False -> todo
  }
}

pub fn main() -> Nil {
  println(later(1))
  println(later(0))
}
