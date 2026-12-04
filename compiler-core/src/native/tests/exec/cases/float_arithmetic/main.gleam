import exec_io.{bool, float, float_exact, println}

fn show(label: String, value: Float) -> Nil {
  println(label <> " = " <> float(value) <> " " <> float_exact(value))
}

fn compare(a: Float, b: Float) -> Nil {
  println(
    float(a)
    <> " vs "
    <> float(b)
    <> ": < "
    <> bool(a <. b)
    <> " <= "
    <> bool(a <=. b)
    <> " > "
    <> bool(a >. b)
    <> " >= "
    <> bool(a >=. b)
    <> " == "
    <> bool(a == b)
    <> " != "
    <> bool(a != b),
  )
}

fn halve(x: Float, times: Int) -> Float {
  case times {
    0 -> x
    _ -> halve(x /. 2.0, times - 1)
  }
}

fn sum(x: Float, step: Float, times: Int) -> Float {
  case times {
    0 -> x
    _ -> sum(x +. step, step, times - 1)
  }
}

pub fn main() -> Nil {
  show("0.1 +. 0.2", 0.1 +. 0.2)
  show("1.5 -. 2.25", 1.5 -. 2.25)
  show("1.5 *. -2.0", 1.5 *. -2.0)
  show("1.0 /. 3.0", 1.0 /. 3.0)
  show("1.0 /. 0.0", 1.0 /. 0.0)
  show("-1.0 /. 0.0", -1.0 /. 0.0)
  show("0.0 /. 0.0", 0.0 /. 0.0)
  show("literal", 123.456)
  show("negative literal", -0.5)
  show("exponent", 1.5e10)
  show("small exponent", 2.5e-5)
  show("underscores", 1_000.000_1)
  show("halved", halve(1.0, 30))
  show("sum of tenths", sum(0.0, 0.1, 1000))
  show("big", 1.0e15 *. 1.0e5)
  show("precedence", 1.0 +. 2.0 *. 3.0 -. 4.0 /. 8.0)

  compare(1.0, 2.0)
  compare(2.0, 1.0)
  compare(1.5, 1.5)
  compare(-1.5, 1.5)
  compare(0.1 +. 0.2, 0.3)
  compare(1.0e-300, 0.0)
}
