import exec_io.{int, println}

fn describe(name name: String, age age: Int, city city: String) -> String {
  name <> " (" <> int(age) <> ") from " <> city
}

fn range(from start: Int, to end: Int, step step: Int) -> List(Int) {
  case start > end {
    True -> []
    False -> [start, ..range(from: start + step, to: end, step: step)]
  }
}

fn traced(label: String, value: Int) -> Int {
  println("evaluating " <> label)
  value
}

fn subtract(from a: Int, take b: Int) -> Int {
  a - b
}

pub fn main() -> Nil {
  println(describe(name: "Ann", age: 30, city: "Oslo"))
  println(describe(city: "Lima", name: "Bob", age: 40))
  println(describe("Cy", city: "Rome", age: 50))
  let name = "Di"
  let age = 60
  let city = "Kyiv"
  println(describe(city:, age:, name:))
  println(exec_io.ints(range(step: 3, to: 10, from: 1)))
  println(int(subtract(take: 1, from: 10)))
  // Labelled arguments are evaluated in parameter order on Erlang.
  println(int(subtract(take: traced("take", 1), from: traced("from", 10))))
  let from_ten = subtract(from: 10, take: _)
  let take_ten = subtract(take: 10, from: _)
  println(int(from_ten(3)) <> " " <> int(take_ten(3)))
}
