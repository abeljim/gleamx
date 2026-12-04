//// Generic types and functions: values of every representation through
//// type variables.

import exec_io.{float, int, println}

pub type Option(a) {
  Some(a)
  None
}

pub type Tree(a) {
  Node(left: Tree(a), value: a, right: Tree(a))
  Leaf
}

fn insert(tree: Tree(Int), value: Int) -> Tree(Int) {
  case tree {
    Leaf -> Node(Leaf, value, Leaf)
    Node(left, v, right) if value < v -> Node(insert(left, value), v, right)
    Node(left, v, right) if value > v -> Node(left, v, insert(right, value))
    Node(..) -> tree
  }
}

fn to_list(tree: Tree(a), acc: List(a)) -> List(a) {
  case tree {
    Leaf -> acc
    Node(left, value, right) -> to_list(left, [value, ..to_list(right, acc)])
  }
}

fn map_option(option: Option(a), f: fn(a) -> b) -> Option(b) {
  case option {
    Some(value) -> Some(f(value))
    None -> None
  }
}

fn unwrap(option: Option(a), default: a) -> a {
  case option {
    Some(value) -> value
    None -> default
  }
}

fn fold(list: List(a), acc: b, f: fn(b, a) -> b) -> b {
  case list {
    [] -> acc
    [first, ..rest] -> fold(rest, f(acc, first), f)
  }
}

fn find(list: List(a), predicate: fn(a) -> Bool) -> Option(a) {
  case list {
    [] -> None
    [first, ..rest] ->
      case predicate(first) {
        True -> Some(first)
        False -> find(rest, predicate)
      }
  }
}

fn pair_with(a: a, b: b) -> #(a, b) {
  #(a, b)
}

fn identity(x: a) -> a {
  x
}

pub fn main() -> Nil {
  let tree = fold([5, 3, 8, 1, 4, 7, 9, 3, 5], Leaf, insert)
  println(exec_io.ints(to_list(tree, [])))
  println(int(unwrap(map_option(Some(2), fn(x) { x * 21 }), 0)))
  println(unwrap(map_option(None, fn(x: Int) { int(x) }), "default"))
  println(float(unwrap(Some(1.5), 0.0)))
  println(unwrap(find(["a", "bb", "ccc"], fn(s) { s == "bb" }), "?"))
  println(unwrap(find(["a"], fn(s) { s == "z" }), "not found"))
  let pairs = [pair_with(1, "a"), pair_with(2, "b")]
  println(fold(pairs, "", fn(acc, p) { acc <> int(p.0) <> p.1 }))
  // Values of every representation through one generic function.
  println(
    int(identity(1))
    <> identity("s")
    <> float(identity(2.0))
    <> exec_io.bool(identity(True))
    <> exec_io.ints(identity([1]))
    <> int(identity(#(3, 4)).1)
    <> int(identity(fn(x) { x + 1 })(4))
    <> int(unwrap(identity(Some(6)), 0)),
  )
  let nested = Some(Some(Some([1, 2])))
  case nested {
    Some(Some(Some([a, b]))) -> println(int(a + b))
    _ -> println("no match")
  }
  let options = [Some(1), None, Some(3)]
  println(int(fold(options, 0, fn(acc, o) { acc + unwrap(o, 100) })))
}
