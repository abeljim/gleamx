import exec_io.{int, ints, println}
import helpers

fn sub(a: Int, b: Int) -> Int {
  a - b
}

fn clamp(value: Int, low low: Int, high high: Int) -> Int {
  case value < low, value > high {
    True, _ -> low
    _, True -> high
    _, _ -> value
  }
}

fn map(list: List(a), f: fn(a) -> b) -> List(b) {
  case list {
    [] -> []
    [first, ..rest] -> [f(first), ..map(rest, f)]
  }
}

fn tag(label: String, value: Int, suffix: String) -> String {
  label <> int(value) <> suffix
}

pub fn main() -> Nil {
  // Captures of local functions, with the hole in each position.
  let minus_from_ten = sub(10, _)
  let minus_ten = sub(_, 10)
  println(int(minus_from_ten(3)) <> " " <> int(minus_ten(3)))

  // Captures whose fixed arguments are computed once, at capture time.
  let label = "<" <> "x"
  let tagged = tag(label, _, ">")
  println(tagged(1) <> tagged(2))

  // Pipes into calls, captures, closures and module functions.
  10
  |> sub(3)
  |> sub(100, _)
  |> fn(x) { x * 2 }
  |> helpers.double
  |> int
  |> println

  [1, 2, 3]
  |> map(sub(_, 1))
  |> map(helpers.add(_, 10))
  |> map(helpers.double)
  |> ints
  |> println

  // Labelled captures.
  let clamp_small = clamp(_, low: 0, high: 10)
  let clamp_low = clamp(-5, low: _, high: 3)
  println(ints(map([-3, 5, 30], clamp_small)) <> " " <> int(clamp_low(-10)))
  println(int(42 |> clamp(high: 20, low: 0)))

  // Module functions as values.
  let functions = [helpers.double, helpers.add(1, _), helpers.negate]
  println(ints(map(functions, fn(f) { f(21) })))

  // A capture of a capture.
  let add3 = helpers.add(3, _)
  let add3_then_double = fn(x) { x |> add3 |> helpers.double }
  println(int(add3_then_double(4)))
}
