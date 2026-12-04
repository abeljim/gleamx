import exec_io.{int, println}

fn fail(reason: String, code: Int) -> Int {
  panic as { "failed: " <> reason <> " (" <> int(code) <> ")" }
}

pub fn main() -> Nil {
  let list = [1, 2, 3]
  println("before")
  // The panic is in a non-tail position, inside an expression.
  let total = 1 + fail("boom", 42)
  println(int(total) <> exec_io.ints(list))
}
