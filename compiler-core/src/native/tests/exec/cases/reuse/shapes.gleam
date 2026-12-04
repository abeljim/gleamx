pub type Shape {
  Circle(x: Int, y: Int, radius: Int)
  Square(x: Int, y: Int, side: Int)
  Point(x: Int, y: Int)
}

pub fn circle(radius: Int) -> Shape {
  Circle(0, 0, radius)
}
