pub type Person {
  Person(name: String, age: Int, tags: List(String))
}

/// Several variants sharing some labels at different positions.
pub type Animal {
  Dog(name: String, age: Int, good: Bool)
  Cat(lives: Int, name: String, age: Int)
  Fish
}

pub type Big {
  Big(
    a: Int,
    b: String,
    c: Float,
    d: List(Int),
    e: Bool,
    f: #(Int, Int),
    g: Int,
    h: String,
    i: Int,
    j: Int,
  )
}

pub fn new_big() -> Big {
  Big(1, "two", 3.0, [4], True, #(6, 6), 7, "eight", 9, 10)
}
