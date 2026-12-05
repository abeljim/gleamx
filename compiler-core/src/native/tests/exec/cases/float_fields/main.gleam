//// Fields declared `Float` hold the double itself (`RAW_FIELDS` objects,
//// see "Float boxing" in docs/native-backend.md): construction, access,
//// record update, patterns and guards, equality, reuse, constants,
//// constructors as functions, closures, externals, other modules' types,
//// and generic fields instantiated at `Float`, which stay boxed.

import bodies.{type Body, type Mixed, Big, Body, Small}
import exec_io.{bool, float, int, list, println}
import wide

/// A record mixing raw and word fields, Float first and last.
pub type Particle {
  Particle(x: Float, name: String, vx: Float, steps: Int, mass: Float)
}

/// Generic: `value` is a word, even when it is a `Float`.
pub type Box(a) {
  Box(value: a, label: String)
}

/// A shared raw field (`r`, index 0 in both variants) and variant-specific
/// ones.
pub type Shape {
  Circle(r: Float, name: String)
  Ring(r: Float, inner: Float)
}

/// A recursive type with a raw field: a list of Floats.
pub type Chain {
  Link(value: Float, next: Chain)
  End
}

const origin = Particle(0.0, "origin", 0.0, 0, 1.0)

const shapes = [Circle(1.0, "unit"), Ring(2.0, 0.5)]

const boxed = Box(2.5, "boxed")

fn show_particle(p: Particle) -> String {
  "Particle("
  <> float(p.x)
  <> ", "
  <> p.name
  <> ", "
  <> float(p.vx)
  <> ", "
  <> int(p.steps)
  <> ", "
  <> float(p.mass)
  <> ")"
}

fn show_body(b: Body) -> String {
  b.name <> "@" <> float(b.x) <> "," <> float(b.y) <> " m" <> float(b.mass)
}

fn show_shape(shape: Shape) -> String {
  case shape {
    Circle(r, name) -> "Circle(" <> float(r) <> ", " <> name <> ")"
    Ring(r, inner) -> "Ring(" <> float(r) <> ", " <> float(inner) <> ")"
  }
}

/// One step of a simulation: a record rebuilt from itself (reused when
/// unique).
fn step(p: Particle, dt: Float) -> Particle {
  Particle(..p, x: p.x +. p.vx *. dt, steps: p.steps + 1)
}

fn run(p: Particle, n: Int) -> Particle {
  case n {
    0 -> p
    _ -> run(step(p, 0.5), n - 1)
  }
}

fn map(values: List(a), f: fn(a) -> b) -> List(b) {
  case values {
    [] -> []
    [first, ..rest] -> [f(first), ..map(rest, f)]
  }
}

fn fold(values: List(a), acc: b, f: fn(b, a) -> b) -> b {
  case values {
    [] -> acc
    [first, ..rest] -> fold(rest, f(acc, first), f)
  }
}

fn classify(p: Particle) -> String {
  case p {
    Particle(x: 0.0, vx: 0.0, ..) -> "at rest at the origin"
    Particle(mass: 1.0, x: x, ..) if x >. 10.0 -> "far, unit mass"
    Particle(name: "fast", vx: vx, ..) if vx >=. 2.0 -> "fast"
    Particle(x: x, vx: vx, ..) if x <. 0.0 || vx <. 0.0 -> "negative"
    _ -> "other"
  }
}

fn chain(values: List(Float)) -> Chain {
  case values {
    [] -> End
    [first, ..rest] -> Link(first, chain(rest))
  }
}

fn chain_sum(chain: Chain, acc: Float) -> Float {
  case chain {
    End -> acc
    Link(value, next) -> chain_sum(next, acc +. value)
  }
}

/// Rebuilds every link with a new value (reusing the links when unique).
fn chain_scale(chain: Chain, by: Float) -> Chain {
  case chain {
    End -> End
    Link(value, next) -> Link(value *. by, chain_scale(next, by))
  }
}

fn generic_equal(a: a, b: a) -> Bool {
  a == b
}

fn first_of(box: Box(a)) -> a {
  box.value
}

/// The radius of any shape: a shared field, read without knowing the
/// variant.
fn radius(shape: Shape) -> Float {
  shape.r
}

fn mixed_id(mixed: Mixed) -> Int {
  mixed.id
}

fn mixed_size(mixed: Mixed) -> Float {
  case mixed {
    Small(..) -> 0.0
    Big(size: size, ..) -> size
  }
}

pub fn main() {
  // Construction and access.
  let p = Particle(1.5, "p", 2.0, 0, 3.0)
  println(show_particle(p))
  println(float(p.x +. p.vx +. p.mass))

  // Record update: of raw fields, of a word field, of both.
  println(show_particle(Particle(..p, x: 10.0)))
  println(show_particle(Particle(..p, name: "renamed")))
  println(show_particle(Particle(..p, vx: -1.0, steps: 7)))
  println(show_particle(p))

  // Reuse: unique records rebuilt in a loop, and a shared one.
  let moved = run(p, 1000)
  println(show_particle(moved))
  let shared = p
  let stepped = step(shared, 1.0)
  println(show_particle(stepped) <> " from " <> show_particle(shared))
  let particles = [p, Particle(..p, name: "q"), origin]
  let particles = map(particles, fn(p) { step(p, 2.0) })
  println(list(particles, show_particle))

  // Patterns on raw fields, with literals and guards.
  println(classify(origin))
  println(classify(Particle(..p, x: 11.0, mass: 1.0)))
  println(classify(Particle(..p, name: "fast", vx: 2.5)))
  println(classify(Particle(..p, vx: -0.5)))
  println(classify(p))
  let Particle(x: x, name: name, ..) = p
  println(name <> " at " <> float(x))

  // Equality: raw fields compared like Floats.
  println(bool(p == Particle(1.5, "p", 2.0, 0, 3.0)))
  println(bool(p == Particle(1.5, "p", 2.0, 0, 3.5)))
  println(bool(p != Particle(..p, steps: 1)))
  println(bool(generic_equal(p, Particle(1.5, "p", 2.0, 0, 3.0))))
  println(bool(generic_equal(p, Particle(..p, x: 1.25))))
  println(bool(generic_equal([p, origin], [p, origin])))
  println(bool(generic_equal(#(p, 1), #(Particle(..p, mass: 3.0), 1))))
  println(bool(Link(1.0, End) == Link(1.0, End)))
  println(bool(Link(1.0, End) == Link(1.0, Link(2.0, End))))

  // A recursive type with raw fields, rebuilt (reused) and folded.
  let c = chain([1.0, 2.0, 3.5])
  println(float(chain_sum(c, 0.0)))
  println(float(chain_sum(chain_scale(c, 2.0), 0.0)))
  println(float(chain_sum(c, 0.0)))

  // Constructors as functions, in closures and through externals.
  let make = Particle
  let made = make(0.25, "made", 0.5, 2, 4.0)
  println(show_particle(made))
  let moves = map([1.0, 2.0], fn(x) { Particle(..made, x: x) })
  println(list(moves, show_particle))
  let total = fold(moves, 0.0, fn(acc, p) { acc +. p.x })
  println(float(total))
  let same = exec_io.identity(made)
  println(show_particle(same) <> " " <> bool(same == made))
  let capture = fn() { made.mass +. made.x }
  println(float(capture()))

  // Constants with raw fields, here and in another module.
  println(show_particle(origin))
  println(list(shapes, show_shape))
  println(show_body(bodies.sun))
  println(float(bodies.meters_value(bodies.ten_meters)))
  println(list(bodies.mixed, fn(m) { int(mixed_id(m)) }))

  // Shared fields of variants of different layouts.
  println(list(shapes, fn(s) { float(radius(s)) }))
  println(list([Small(3), Big(4, 1.5)], fn(m) { int(mixed_id(m)) }))
  println(list([Small(3), Big(4, 1.5)], fn(m) { float(mixed_size(m)) }))

  // Another module's type: built, read, updated, matched.
  let earth = Body("earth", 1.0, 0.0, 0.0001, 0)
  let earth = Body(..earth, x: earth.x +. 0.5, hits: earth.hits + 1)
  println(show_body(earth))
  let Body(y: y, mass: mass, ..) = earth
  println(float(y +. mass))
  println(float(bodies.meters_value(bodies.meters(3.5))))

  // Generic fields instantiated at Float stay boxed.
  let b = Box(1.5, "b")
  println(float(b.value +. 1.0))
  println(float(first_of(b)))
  println(float(first_of(boxed)))
  let Box(value: v, ..) = Box(..b, value: 4.5)
  println(float(v))
  println(bool(Box(1.5, "b") == b))
  let nested = Box(p, "nested")
  println(show_particle(first_of(nested)))

  // More than 64 fields: only the first 64 can be raw.
  let w = wide.new()
  println(float(wide.float_sum(w)))
  println(int(wide.int_sum(w)))
  println(wide.describe(w))
  let bumped = wide.bump(w, 2.0)
  println(float(wide.float_sum(bumped)))
  println(int(wide.int_sum(bumped)))
  println(wide.describe(bumped))
  println(bool(bumped == wide.bump(wide.new(), 2.0)))
  println(bool(bumped == w))
}
