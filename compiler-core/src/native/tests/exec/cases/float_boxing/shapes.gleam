//// Floats across modules: functions taking and returning Floats (called
//// directly, unboxed, and as values, boxed), records of Floats, constants.

pub type Point {
  Point(x: Float, y: Float)
}

pub type Shape {
  Circle(centre: Point, radius: Float)
  Rectangle(corner: Point, width: Float, height: Float)
}

pub const origin = Point(0.0, 0.0)

pub const unit = 1.0

pub const unit_circle = Circle(origin, unit)

pub const shapes = [unit_circle, Rectangle(Point(1.0, 2.0), 3.0, 4.5)]

/// A public and a private function with Float parameters, as values in
/// constants: other modules copy the constants and call them as closures.
pub const scalers = [#("double", double), #("halve", halve)]

pub const scale_by = scale

pub fn double(x: Float) -> Float {
  x *. 2.0
}

fn halve(x: Float) -> Float {
  x /. 2.0
}

pub fn scale(point: Point, factor: Float) -> Point {
  Point(point.x *. factor, point.y *. factor)
}

pub fn area(shape: Shape) -> Float {
  case shape {
    Circle(radius: r, ..) -> 3.0 *. r *. r
    Rectangle(width: w, height: h, ..) -> w *. h
  }
}

pub fn translate(shape: Shape, by: Point) -> Shape {
  case shape {
    Circle(centre, radius) ->
      Circle(Point(centre.x +. by.x, centre.y +. by.y), radius)
    Rectangle(corner: c, ..) ->
      Rectangle(..shape, corner: Point(c.x +. by.x, c.y +. by.y))
  }
}

/// Generic: Floats go through as boxed words.
pub fn twice(f: fn(a) -> a, x: a) -> a {
  f(f(x))
}
