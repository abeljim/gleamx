import exec_io.{bool, float, int, ints, println}
import people.{type Animal, Big, Cat, Dog, Fish, Person}

pub type Shape {
  Circle(x: Int, y: Int, radius: Int)
  Square(x: Int, y: Int, side: Int)
  Line(from: #(Int, Int), to: #(Int, Int))
}

pub type Node {
  Node(value: Int, children: List(Node), label: String)
}

fn show_shape(shape: Shape) -> String {
  case shape {
    Circle(x:, y:, radius:) ->
      "Circle(" <> int(x) <> ", " <> int(y) <> ", r=" <> int(radius) <> ")"
    Square(x:, y:, side:) ->
      "Square(" <> int(x) <> ", " <> int(y) <> ", s=" <> int(side) <> ")"
    Line(from:, to:) ->
      "Line("
      <> int(from.0)
      <> ","
      <> int(from.1)
      <> " -> "
      <> int(to.0)
      <> ","
      <> int(to.1)
      <> ")"
  }
}

fn move(shape: Shape, by: Int) -> Shape {
  case shape {
    Circle(..) as c -> Circle(..c, x: c.x + by, y: c.y + by)
    Square(..) as s -> Square(..s, x: s.x + by)
    Line(from:, to:) as l ->
      Line(..l, from: #(from.0 + by, from.1), to: #(to.0, to.1 + by))
  }
}

fn show_animal(animal: Animal) -> String {
  case animal {
    Dog(..) as dog ->
      "Dog " <> dog.name <> " " <> int(dog.age) <> " " <> bool(dog.good)
    Cat(..) as cat ->
      "Cat " <> cat.name <> " " <> int(cat.age) <> " " <> int(cat.lives)
    Fish -> "Fish"
  }
}

fn birthday(animal: Animal) -> Animal {
  case animal {
    Dog(..) as dog -> Dog(..dog, age: dog.age + 1)
    Cat(..) as cat -> Cat(..cat, age: cat.age + 1, lives: cat.lives - 1)
    Fish -> Fish
  }
}

fn sum_tree(node: Node) -> Int {
  node.value + sum_children(node.children)
}

fn sum_children(children: List(Node)) -> Int {
  case children {
    [] -> 0
    [first, ..rest] -> sum_tree(first) + sum_children(rest)
  }
}

pub fn main() -> Nil {
  // Labelled arguments out of order.
  let c = Circle(radius: 5, y: 2, x: 1)
  let s = Square(1, side: 3, y: 4)
  let l = Line(to: #(3, 4), from: #(1, 2))
  println(show_shape(c) <> " " <> show_shape(s) <> " " <> show_shape(l))
  println(show_shape(move(c, 10)) <> " " <> show_shape(move(s, 10)))
  println(show_shape(move(l, 10)))
  // The original is unchanged after an update.
  let moved = Circle(..c, radius: 50)
  println(int(c.radius) <> " " <> int(moved.radius) <> " " <> int(moved.x))

  // Imported records: access and update.
  let alice = Person(name: "Alice", age: 30, tags: ["a", "b"])
  let older = Person(..alice, age: alice.age + 1)
  println(alice.name <> " " <> int(alice.age) <> " " <> int(older.age))
  println(exec_io.list(older.tags, fn(t) { t }))
  let renamed = people.Person(..older, name: "Al")
  println(renamed.name <> " " <> int(renamed.age))

  // Imported multi-variant records.
  let animals = [Dog("Rex", 3, True), Cat(9, "Tom", 5), Fish]
  println(exec_io.list(animals, show_animal))
  println(
    exec_io.list(animals, fn(a) { show_animal(birthday(birthday(a))) }),
  )
  let assert [Dog(..) as rex, ..] = animals
  println(rex.name <> " " <> int(rex.age))

  // A big imported record.
  let big = people.new_big()
  println(
    int(big.a)
    <> big.b
    <> float(big.c)
    <> ints(big.d)
    <> bool(big.e)
    <> int(big.f.1)
    <> int(big.g)
    <> big.h
    <> int(big.i)
    <> int(big.j),
  )
  let big2 = Big(..big, j: 100, b: "TWO", d: [])
  println(int(big2.j) <> big2.b <> ints(big2.d) <> int(big2.a) <> big2.h)

  // Nested records.
  let tree =
    Node(1, [Node(2, [], "leaf"), Node(3, [Node(4, [], "deep")], "mid")], "root")
  println(int(sum_tree(tree)))
  let assert [_, mid] = tree.children
  let assert [deep] = mid.children
  println(mid.label <> " " <> deep.label <> " " <> int(deep.value))
}
