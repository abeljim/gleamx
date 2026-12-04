import exec_io.{int, println}
import limits

pub type Point {
  Point(x: Int, y: Int)
}

const origin = Point(0, 0)

const names = ["zero", "one"]

const threshold = 10

fn classify(n: Int, limit: Int, label: String) -> String {
  case n {
    0 -> "zero"
    _ if n < 0 && n > 0 - limit -> "small negative"
    _ if n < 0 -> "negative"
    x if x == limit -> "at the limit (" <> label <> ")"
    x if x > limit || x == threshold -> "big"
    x if !{ x % 2 == 0 } -> "odd"
    _ -> "even"
  }
}

fn nested(a: Int, b: Result(Int, String), c: List(Int)) -> String {
  case b {
    Ok(x) if x > a ->
      case c {
        [first, ..] if first == x -> "ok, bigger, starts with it"
        [first, ..] if first > a + x -> "ok, bigger, first beyond a + x"
        [_, second, ..] if second == a -> "ok, bigger, second is a"
        _ -> "ok, bigger"
      }
    Ok(x) ->
      case c {
        [] if x == a -> "ok, same, empty"
        _ if x * 2 == a -> "ok, half"
        _ -> "ok, smaller"
      }
    Error(message) if message == "boom" -> "error boom"
    Error(message) ->
      case message {
        m if m == "x" -> "error x"
        _ -> "error " <> message
      }
  }
}

fn point_guard(p: Point, other: Point) -> String {
  case p {
    _ if p == origin -> "origin"
    Point(x:, ..) if x == other.x -> "same column as " <> int(other.x)
    pt if pt.y > other.y -> "above"
    _ -> "elsewhere"
  }
}

fn tuple_guard(t: #(Int, #(String, Float))) -> String {
  case t {
    _ if t.1.1 >. 1.5 -> "float above 1.5"
    #(n, _) if n >= limits.max -> "at or above max"
    #(_, inner) if inner.0 == "name" -> "named"
    _ if t.0 + 1 == limits.max -> "just below max"
    _ -> "plain"
  }
}

fn constant_guard(name: String, list: List(String), n: Float) -> String {
  case name {
    _ if list == names -> "the names"
    _ if list == limits.labels -> "imported labels"
    _ if n == limits.pi -> "pi"
    _ if n >. limits.pi *. 2.0 -> "big float"
    _ if name == limits.greeting -> "greeting"
    _ -> "nothing"
  }
}

fn int_patterns(n: Int) -> String {
  case n {
    -1 -> "minus one"
    1 | 2 | 3 -> "small"
    1_000_000 -> "a million"
    0x10 -> "sixteen"
    _ -> "other"
  }
}

fn float_patterns(x: Float) -> String {
  case x {
    0.0 -> "zero"
    1.5 -> "one and a half"
    -2.25 -> "minus two and a quarter"
    _ -> "other"
  }
}

pub fn main() -> Nil {
  let limit = 5
  [-100, -3, 0, 5, 7, 10, 3, 4, 6]
  |> exec_io.list(fn(n) { classify(n, limit, "five") })
  |> println

  println(nested(1, Ok(2), [2]))
  println(nested(1, Ok(2), [9]))
  println(nested(1, Ok(2), [0, 1]))
  println(nested(1, Ok(2), []))
  println(nested(1, Ok(1), []))
  println(nested(4, Ok(2), [1]))
  println(nested(4, Ok(3), [1]))
  println(nested(4, Error("boom"), []))
  println(nested(4, Error("x"), []))
  println(nested(4, Error("y"), []))

  let other = Point(3, 3)
  println(point_guard(Point(0, 0), other))
  println(point_guard(Point(3, 0), other))
  println(point_guard(Point(1, 5), other))
  println(point_guard(Point(1, 1), other))

  println(tuple_guard(#(1, #("a", 2.0))))
  println(tuple_guard(#(100, #("a", 1.0))))
  println(tuple_guard(#(1, #("name", 1.0))))
  println(tuple_guard(#(99, #("a", 1.0))))
  println(tuple_guard(#(1, #("a", 1.0))))

  println(constant_guard("", ["zero", "one"], 0.0))
  println(constant_guard("", ["a", "b"], 0.0))
  println(constant_guard("", [], 3.14))
  println(constant_guard("", [], 7.0))
  println(constant_guard("hello", [], 0.0))
  println(constant_guard("bye", [], 0.0))

  [-1, 1, 2, 3, 4, 1_000_000, 16]
  |> exec_io.list(int_patterns)
  |> println
  [0.0, 1.5, -2.25, 2.0]
  |> exec_io.list(float_patterns)
  |> println
}
