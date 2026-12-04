pub type Shape {
  Circle(radius: Int)
  Rectangle(width: Int, height: Int)
  Dot
}

pub type Pair(a, b) {
  Pair(first: a, second: b)
}

pub fn area(shape: Shape) -> Int {
  case shape {
    Circle(radius:) -> 3 * radius * radius
    Rectangle(width:, height:) -> width * height
    Dot -> 0
  }
}
