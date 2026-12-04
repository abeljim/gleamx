import exec_io.{int, ints, println}
import shapes.{type Shape, Circle, Pair, Rectangle}

pub type Wrapper(a) {
  Wrap(a)
  Labelled(label: String, value: a)
  Empty
}

fn map(list: List(a), f: fn(a) -> b) -> List(b) {
  case list {
    [] -> []
    [first, ..rest] -> [f(first), ..map(rest, f)]
  }
}

fn zip_with(a: List(a), b: List(b), f: fn(a, b) -> c) -> List(c) {
  case a, b {
    [x, ..xs], [y, ..ys] -> [f(x, y), ..zip_with(xs, ys, f)]
    _, _ -> []
  }
}

fn unwrap(wrapper: Wrapper(Int)) -> Int {
  case wrapper {
    Wrap(value) -> value
    Labelled(value:, ..) -> value
    Empty -> -1
  }
}

fn apply(f: fn(a) -> b, x: a) -> b {
  f(x)
}

pub fn main() -> Nil {
  // Local constructors as functions.
  println(ints(map(map([1, 2, 3], Wrap), unwrap)))
  let labelled = Labelled("n", _)
  println(ints(map(map([4, 5], labelled), unwrap)))
  let make = Labelled
  println(int(unwrap(make("m", 6))))
  let empty = Empty
  println(int(unwrap(empty)) <> " " <> int(unwrap(apply(Wrap, 7))))

  // Imported constructors, qualified and unqualified.
  let circles = map([1, 2, 3], Circle)
  println(ints(map(circles, shapes.area)))
  let rectangles = zip_with([1, 2, 3], [4, 5, 6], shapes.Rectangle)
  println(ints(map(rectangles, shapes.area)))
  let squares = map([2, 3], fn(n) { Rectangle(n, n) })
  println(ints(map(squares, shapes.area)))
  let dot: Shape = shapes.Dot
  println(int(shapes.area(dot)))
  let pairs = zip_with(["a", "b"], [1, 2], Pair)
  println(exec_io.list(pairs, fn(p) { p.first <> int(p.second) }))
  let make_pair = shapes.Pair
  let p = make_pair(Circle(1), [Wrap(1)])
  println(int(shapes.area(p.first)) <> " " <> ints(map(p.second, unwrap)))

  // Built-in constructors as values.
  let oks = map([1, 2], Ok)
  println(
    exec_io.list(oks, fn(r) {
      case r {
        Ok(n) -> "Ok(" <> int(n) <> ")"
        Error(_) -> "Error"
      }
    }),
  )
  let errors: List(Result(Int, String)) = map(["x"], Error)
  println(
    exec_io.list(errors, fn(r) {
      case r {
        Ok(_) -> "Ok"
        Error(e) -> "Error(" <> e <> ")"
      }
    }),
  )
}
