//// Perceus reuse: objects whose last reference dies give their memory to
//// a new object of the same size, on unique and shared data alike.
import exec_io
import shapes.{type Shape, Circle, Point, Square}

type Tree {
  Leaf
  Node(left: Tree, key: Int, right: Tree)
}

fn map(list: List(a), f: fn(a) -> b) -> List(b) {
  case list {
    [] -> []
    [first, ..rest] -> [f(first), ..map(rest, f)]
  }
}

fn reverse(list: List(a), acc: List(a)) -> List(a) {
  case list {
    [] -> acc
    [first, ..rest] -> reverse(rest, [first, ..acc])
  }
}

fn filter(list: List(Int), keep: fn(Int) -> Bool, acc: List(Int)) -> List(Int) {
  case list {
    [] -> reverse(acc, [])
    [first, ..rest] ->
      case keep(first) {
        True -> filter(rest, keep, [first, ..acc])
        False -> filter(rest, keep, acc)
      }
  }
}

fn insert(tree: Tree, key: Int) -> Tree {
  case tree {
    Leaf -> Node(Leaf, key, Leaf)
    Node(left, k, right) if key < k -> Node(insert(left, key), k, right)
    Node(left, k, right) if key > k -> Node(left, k, insert(right, key))
    Node(..) -> tree
  }
}

fn keys(tree: Tree, acc: List(Int)) -> List(Int) {
  case tree {
    Leaf -> acc
    Node(left, key, right) -> keys(left, [key, ..keys(right, acc)])
  }
}

/// Records of another module: the sizes of their constructors differ.
fn grow(shape: Shape) -> Shape {
  case shape {
    Circle(x, y, radius) -> Square(x, y, radius * 2)
    Square(x, y, side) -> Point(x + side, y + side)
    Point(x, y) -> Circle(x, y, 1)
  }
}

fn describe(shape: Shape) -> String {
  case shape {
    Circle(x, y, r) -> "circle " <> exec_io.ints([x, y, r])
    Square(x, y, s) -> "square " <> exec_io.ints([x, y, s])
    Point(x, y) -> "point " <> exec_io.ints([x, y])
  }
}

fn range(from: Int, to: Int, acc: List(Int)) -> List(Int) {
  case to < from {
    True -> acc
    False -> range(from, to - 1, [to, ..acc])
  }
}

pub fn main() {
  // Unique lists: map, filter and reverse write over their input's cells.
  let xs = range(1, 10, [])
  exec_io.println(exec_io.ints(map(xs, fn(x) { x * 10 })))
  let ys = range(1, 10, [])
  exec_io.println(
    exec_io.ints(filter(map(ys, fn(x) { x + 1 }), fn(x) { x % 2 == 0 }, [])),
  )

  // A shared list is left intact.
  let shared = range(1, 5, [])
  let doubled = map(shared, fn(x) { x * 2 })
  let reversed = reverse(shared, [])
  exec_io.println(exec_io.ints(shared))
  exec_io.println(exec_io.ints(doubled))
  exec_io.println(exec_io.ints(reversed))

  // A persistent tree: a unique one is updated in place, a shared one is
  // copied along the path.
  let tree = insert(insert(insert(insert(Leaf, 5), 2), 8), 1)
  let bigger = insert(tree, 7)
  let unique = insert(insert(Leaf, 3), 4)
  exec_io.println(exec_io.ints(keys(tree, [])))
  exec_io.println(exec_io.ints(keys(bigger, [])))
  exec_io.println(exec_io.ints(keys(insert(unique, 9), [])))

  // Constructors of different sizes, of a record defined elsewhere.
  let shape = shapes.circle(3)
  let grown = grow(shape)
  exec_io.println(describe(grown))
  exec_io.println(describe(grow(grown)))
  exec_io.println(describe(grow(grow(grow(grown)))))
  exec_io.println(describe(shape))

  // Long lists, so a missing reuse or a leak would show.
  let long = range(1, 20_000, [])
  let total =
    map(long, fn(x) { x * 3 })
    |> filter(fn(x) { x % 2 == 0 }, [])
    |> reverse([])
    |> sum(0)
  exec_io.println(exec_io.int(total))
}

fn sum(list: List(Int), acc: Int) -> Int {
  case list {
    [] -> acc
    [first, ..rest] -> sum(rest, acc + first)
  }
}
