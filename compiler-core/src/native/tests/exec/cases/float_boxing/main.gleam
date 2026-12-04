//// Unboxed Floats and where they are boxed: generic functions, records,
//// tuples, lists, closures, function values, constants of other modules,
//// externals, patterns and guards, recursion.

import exec_io.{bool, float, float_exact, list, println}
import shapes.{type Shape, Circle, Point, Rectangle}

pub type Box(a) {
  Box(value: a)
}

pub type Particle {
  Particle(name: String, position: Float, velocity: Float, mass: Float)
}

const local_floats = [0.5, 1.5, 2.5]

const local_pair = #(1.25, "pair")

fn identity(x: a) -> a {
  x
}

fn first(pair: #(a, b)) -> a {
  pair.0
}

fn map(values: List(a), f: fn(a) -> b) -> List(b) {
  case values {
    [] -> []
    [value, ..rest] -> [f(value), ..map(rest, f)]
  }
}

fn fold(values: List(a), acc: b, f: fn(b, a) -> b) -> b {
  case values {
    [] -> acc
    [value, ..rest] -> fold(rest, f(acc, value), f)
  }
}

fn add(a: Float, b: Float) -> Float {
  a +. b
}

/// Tail recursive with Float parameters and result.
fn sum_to(n: Int, step: Float, acc: Float) -> Float {
  case n {
    0 -> acc
    _ -> sum_to(n - 1, step, acc +. step)
  }
}

/// Not tail recursive.
fn power(x: Float, n: Int) -> Float {
  case n {
    0 -> 1.0
    _ -> x *. power(x, n - 1)
  }
}

/// Mutually recursive.
fn even_sum(n: Int, acc: Float) -> Float {
  case n {
    0 -> acc
    _ -> odd_sum(n - 1, acc +. 2.0)
  }
}

fn odd_sum(n: Int, acc: Float) -> Float {
  case n {
    0 -> acc
    _ -> even_sum(n - 1, acc +. 1.0)
  }
}

fn step(particle: Particle, dt: Float) -> Particle {
  Particle(..particle, position: particle.position +. particle.velocity *. dt)
}

fn simulate(particle: Particle, dt: Float, steps: Int) -> Particle {
  case steps {
    0 -> particle
    _ -> simulate(step(particle, dt), dt, steps - 1)
  }
}

fn classify(x: Float) -> String {
  case x {
    0.0 -> "zero"
    1.5 -> "one and a half"
    _ if x <. 0.0 -> "negative"
    _ if x >. 100.0 -> "big"
    _ -> "other"
  }
}

fn describe(shape: Shape) -> String {
  case shape {
    Circle(Point(0.0, 0.0), r) -> "circle at the origin of radius " <> float(r)
    Circle(radius: r, ..) if r >. 1.0 -> "big circle"
    Circle(..) -> "circle"
    Rectangle(width: w, height: h, ..) if w == h -> "square"
    Rectangle(..) -> "rectangle"
  }
}

fn show_point(point: shapes.Point) -> String {
  "(" <> float(point.x) <> ", " <> float(point.y) <> ")"
}

fn show_result(result: Result(Float, Nil)) -> String {
  case result {
    Ok(value) -> "ok " <> float(value *. 2.0)
    Error(_) -> "error"
  }
}

/// Returns a Float from a closure call and a generic call.
fn compose(f: fn(Float) -> Float, g: fn(Float) -> Float) -> fn(Float) -> Float {
  fn(x) { g(f(x)) }
}

pub fn main() -> Nil {
  // Literals, arithmetic, conversions to words for externals.
  let x = 1.5
  let y = x *. 2.0 +. 0.25
  println(float(y) <> " " <> float_exact(y))

  // Generic functions: Floats are boxed going in, unboxed coming out.
  let z = identity(y) +. identity(1.0)
  println("identity: " <> float(z))
  println("first: " <> float(first(#(2.5, "b")) +. 1.0))
  println("external identity: " <> float(exec_io.identity(4.25) *. 2.0))
  let box = Box(x)
  let Box(unboxed) = box
  println("box: " <> float(box.value +. unboxed))
  let nested = Box(Box(3.5))
  println("nested box: " <> float(nested.value.value))

  // Lists and tuples of Floats.
  let floats = [x, y, z, 0.0, -2.0]
  println("list: " <> list(floats, float))
  let doubled = map(floats, fn(f) { f *. 2.0 })
  println("doubled: " <> list(doubled, float))
  println("sum: " <> float(fold(floats, 0.0, add)))
  println("sum via closure: " <> float(fold(floats, 0.0, fn(a, b) { a +. b })))
  let pair = #(x, #(y, [z]))
  let assert #(a, #(b, [c])) = pair
  println("tuple: " <> float(a +. b +. c) <> " " <> float(pair.1.0))
  println(
    "local constants: " <> list(local_floats, float) <> float(local_pair.0),
  )
  println("equal lists: " <> bool(floats == [1.5, 3.25, z, 0.0, -2.0]))
  println("different lists: " <> bool(floats == [1.5, 3.25, z, 0.0, 2.0]))
  println("equal tuples: " <> bool(pair == #(1.5, #(3.25, [4.25]))))
  println("different tuples: " <> bool(pair == #(1.5, #(3.25, [5.25]))))
  println("equal records: " <> bool(Box(x) == Box(1.5)))

  // Closures capturing Floats, taking and returning Floats.
  let offset = 10.0
  let shift = fn(v: Float) { v +. offset }
  let shifted = map(floats, shift)
  println("shifted: " <> list(shifted, float))
  let both = compose(shift, shapes.double)
  println("composed: " <> float(both(1.0)))
  println("twice: " <> float(shapes.twice(shift, 1.0)))
  println("twice imported: " <> float(shapes.twice(shapes.double, 1.0)))
  let local_add = add
  println("function value: " <> float(local_add(1.0, 2.0)))
  let make_point = Point(_, 7.0)
  println("constructor value: " <> show_point(make_point(6.0)))
  println(
    "constructor mapped: " <> list(map([1.0, 2.0], Point(_, 0.5)), show_point),
  )

  // Records of Floats: construction, access, update, patterns.
  let p = Particle("p", 0.0, 2.0, 1.5)
  let moved = simulate(p, 0.5, 10)
  println(
    "particle: "
    <> moved.name
    <> " "
    <> float(moved.position)
    <> " "
    <> float(moved.velocity)
    <> " "
    <> float(moved.mass),
  )
  let Particle(position: position, mass: mass, ..) = moved
  println("destructured: " <> float(position *. mass))
  let assert Particle(velocity: 2.0, ..) = moved
  println("let assert matched")

  // Patterns and guards on Floats.
  println("classify: " <> list([0.0, 1.5, -3.0, 1000.0, 2.0], classify))
  // Shapes from another module, and its constants.
  println("origin: " <> show_point(shapes.origin))
  println("unit: " <> float(shapes.unit))
  let all = [
    shapes.unit_circle,
    Circle(Point(1.0, 1.0), 2.0),
    Circle(Point(1.0, 1.0), 0.5),
    Rectangle(Point(0.0, 0.0), 2.0, 2.0),
    ..shapes.shapes
  ]
  println("describe: " <> list(all, describe))
  println("areas: " <> list(map(all, shapes.area), float))
  let moved_shapes = map(all, shapes.translate(_, Point(0.5, -0.5)))
  println("translated areas: " <> list(map(moved_shapes, shapes.area), float))
  let assert [Circle(centre, _), ..] = moved_shapes
  println("translated centre: " <> show_point(centre))
  println(
    "scalers: "
    <> list(shapes.scalers, fn(entry) { entry.0 <> "=" <> float(entry.1(3.0)) }),
  )
  println("scale_by: " <> show_point(shapes.scale_by(Point(1.0, 2.0), 3.0)))

  // Results and options of Floats.
  println("results: " <> list([Ok(2.5), Error(Nil)], show_result))

  // Recursion.
  println("sum_to: " <> float_exact(sum_to(1000, 0.1, 0.0)))
  println("power: " <> float(power(1.5, 10)))
  println("even_sum: " <> float(even_sum(11, 0.0)))
}
