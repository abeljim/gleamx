import exec_io.{int, println}

const max = 4_611_686_018_427_387_903

const min = -4_611_686_018_427_387_904

fn show(label: String, value: Int) -> Nil {
  println(label <> " = " <> int(value))
}

fn divisions(a: Int, b: Int) -> Nil {
  show(int(a) <> " / " <> int(b), a / b)
  show(int(a) <> " % " <> int(b), a % b)
}

fn identity(x: Int) -> Int {
  x
}

pub fn main() -> Nil {
  show("1 + 2", 1 + 2)
  show("1 - 2", 1 - 2)
  show("-3 * 4", -3 * 4)
  show("-3 * -4", -3 * -4)
  show("0 * -5", 0 * -5)
  show("hex", 0xFF + 0o17 + 0b101)
  show("underscores", 1_000_000)
  show("negate", -identity(5))
  show("double negate", -{ -identity(5) })

  divisions(7, 2)
  divisions(-7, 2)
  divisions(7, -2)
  divisions(-7, -2)
  divisions(6, 3)
  divisions(0, 5)
  divisions(5, 0)
  divisions(-5, 0)
  divisions(0, 0)
  divisions(1, 7)
  divisions(-1, 7)
  divisions(max, 2)
  divisions(min, 2)
  divisions(max, -1)
  divisions(min, 1)
  divisions(max, max)
  divisions(min, max)

  show("max", max)
  show("min", min)
  show("max + min", max + min)
  show("max - max", max - max)
  show("min + 1", min + 1)
  show("max - 1", max - 1)
  show("min / 2 * 2", min / 2 * 2)
  show("2^61 - 1 + 2^61", 2_305_843_009_213_693_952 - 1 + 2_305_843_009_213_693_952)
  show("-2^61 * 2", -2_305_843_009_213_693_952 * 2)
  show("big square", 2_147_483_647 * 2_147_483_647)
  show("precedence", 2 + 3 * 4 - 10 / 3 % 2)
  show("grouping", { 2 + 3 } * { 4 - 10 })

  println(exec_io.bool(1 < 2) <> " " <> exec_io.bool(2 < 1))
  println(exec_io.bool(2 <= 2) <> " " <> exec_io.bool(3 <= 2))
  println(exec_io.bool(3 > 2) <> " " <> exec_io.bool(2 > 3))
  println(exec_io.bool(2 >= 2) <> " " <> exec_io.bool(1 >= 2))
  println(exec_io.bool(min < max) <> " " <> exec_io.bool(-1 < 0))
  println(exec_io.bool(identity(3) == 3) <> " " <> exec_io.bool(3 != 3))
}
