//// Negative zero: `0.0` and `-0.0` are different values, as on Erlang
//// (OTP 27 and later), in `==`, in patterns and inside other values, but
//// compare as equal numbers with `<.` and friends. Dividing by a zero gives
//// that zero.
import exec_io.{bool, float, println}

pub type Point {
  Point(x: Float, y: Float)
}

pub type Labelled {
  Labelled(label: String, value: Float)
}

fn zero() -> Float {
  exec_io.identity(0.0)
}

fn negative_zero() -> Float {
  exec_io.identity(-0.0)
}

fn same(a: value, b: value) -> Bool {
  a == b
}

fn which(x: Float) -> String {
  case x {
    0.0 -> "zero"
    -0.0 -> "negative zero"
    _ -> "other"
  }
}

fn guarded(x: Float) -> String {
  case x {
    _ if x == -0.0 -> "negative zero"
    _ if x == 0.0 -> "zero"
    _ -> "other"
  }
}

fn bits(x: Float) -> String {
  case <<x:float>> {
    <<0.0:float>> -> "zero"
    <<-0.0:float>> -> "negative zero"
    _ -> "other"
  }
}

pub fn main() {
  let z = zero()
  let n = negative_zero()
  println("literals: " <> bool(0.0 == -0.0) <> " " <> bool(0.0 != -0.0))
  println("values: " <> bool(z == n) <> " " <> bool(z != n))
  println("same: " <> bool(z == z) <> " " <> bool(n == n))
  println("negated: " <> bool(n == -1.0 *. z) <> " " <> float(-1.0 *. z))
  println("generic: " <> bool(same(z, n)) <> " " <> bool(same(n, -0.0)))
  println("tuples: " <> bool(#(z, 1) == #(n, 1)))
  println("lists: " <> bool([1.0, z] == [1.0, n]))
  println("records: " <> bool(Point(z, 1.0) == Point(n, 1.0)))
  println("boxed fields: " <> bool(Labelled("a", z) == Labelled("a", n)))
  println(
    "ordering: "
    <> bool(n <. z)
    <> " "
    <> bool(n >. z)
    <> " "
    <> bool(n <=. z)
    <> " "
    <> bool(n >=. z),
  )
  println("patterns: " <> which(z) <> ", " <> which(n) <> ", " <> which(1.0))
  println("guards: " <> guarded(z) <> ", " <> guarded(n))
  println("bit arrays: " <> bits(z) <> ", " <> bits(n))
  println("1.0 /. 0.0 = " <> float(1.0 /. z))
  println("1.0 /. -0.0 = " <> float(1.0 /. n))
  println("-1.0 /. -0.0 = " <> float(-1.0 /. n))
  println("0.0 *. -1.0 = " <> float(z *. -1.0))
  println("-0.0 +. 0.0 = " <> float(n +. z))
  println("-0.0 -. 0.0 = " <> float(n -. z))
}
