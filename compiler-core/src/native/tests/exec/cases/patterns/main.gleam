import exec_io.{int, ints, println}

pub type Tree {
  Leaf(Int)
  Branch(Tree, Tree)
  Empty
}

pub type Event {
  Click(x: Int, y: Int)
  Key(code: Int)
  Scroll(delta: Int)
  Resize(width: Int, height: Int)
}

fn alternatives(event: Event) -> String {
  case event {
    Click(x: n, ..) | Key(code: n) | Scroll(delta: n) if n > 100 ->
      "big " <> int(n)
    Click(x: n, y: 0) | Resize(width: n, height: 0) -> "flat " <> int(n)
    Click(x: a, y: b) | Resize(width: a, height: b) ->
      "area " <> int(a * b)
    Key(code:) | Scroll(delta: code) -> "code " <> int(code)
  }
}

fn lists(list: List(Int)) -> String {
  case list {
    [] -> "empty"
    [x] -> "one: " <> int(x)
    [1, 2] | [2, 1] -> "one and two"
    [a, b] -> "two: " <> int(a + b)
    [a, _, c] -> "three, outer sum " <> int(a + c)
    [first, second, ..rest] as all ->
      "many: "
      <> int(first)
      <> ","
      <> int(second)
      <> " rest "
      <> ints(rest)
      <> " all "
      <> ints(all)
  }
}

fn depth(tree: Tree) -> Int {
  case tree {
    Empty -> 0
    Leaf(_) -> 1
    Branch(Empty, right) | Branch(right, Empty) -> 1 + depth(right)
    Branch(left, right) -> {
      let l = depth(left)
      let r = depth(right)
      case l > r {
        True -> l + 1
        False -> r + 1
      }
    }
  }
}

fn sum_leaves(tree: Tree) -> Int {
  case tree {
    Leaf(n) -> n
    Branch(Leaf(a), Leaf(b)) -> a + b
    Branch(l, r) -> sum_leaves(l) + sum_leaves(r)
    Empty -> 0
  }
}

fn multiple_subjects(a: Int, b: String, c: Bool) -> String {
  case a, b, c {
    0, "", _ -> "zero and empty"
    1, _, True | 2, _, True -> "one or two, true"
    n, "x" as s, False | n, "y" as s, False -> int(n) <> s
    _, _, True -> "true"
    _, s, _ -> "fallback " <> s
  }
}

fn nested_tuples(t: #(#(Int, String), List(#(Bool, Int)))) -> String {
  case t {
    #(#(0, name), []) -> "zero " <> name
    #(#(n, _), [#(True, m), ..]) -> "true first " <> int(n + m)
    #(#(_, name), [_, #(False, m)]) -> "second false " <> name <> int(m)
    #(#(n, _) as inner, rest) ->
      "other " <> int(n) <> inner.1 <> int(count(rest))
  }
}

fn count(list: List(a)) -> Int {
  case list {
    [] -> 0
    [_, ..rest] -> 1 + count(rest)
  }
}

fn bools(a: Bool, b: Bool) -> String {
  case a, b {
    True, True -> "both"
    True, False | False, True -> "one"
    False, False -> "neither"
  }
}

fn results(r: Result(Result(Int, String), Nil)) -> String {
  case r {
    Ok(Ok(n)) if n < 0 -> "negative"
    Ok(Ok(n)) -> "ok " <> int(n)
    Ok(Error(e)) -> "inner error " <> e
    Error(Nil) -> "outer error"
  }
}

fn strings(s: String, t: String) -> String {
  case s, t {
    "a", "b" -> "ab"
    "a", _ -> "a?"
    _, "b" -> "?b"
    "", "" -> "empties"
    x, y if x == y -> "same"
    _, _ -> "different"
  }
}

pub fn main() -> Nil {
  [
    Click(200, 1),
    Key(500),
    Scroll(101),
    Click(5, 0),
    Resize(7, 0),
    Click(3, 4),
    Resize(5, 6),
    Key(1),
    Scroll(-2),
  ]
  |> exec_io.list(alternatives)
  |> println

  [[], [7], [1, 2], [2, 1], [3, 4], [1, 2, 3], [1, 2, 3, 4, 5]]
  |> exec_io.list(lists)
  |> println

  let tree =
    Branch(Branch(Leaf(1), Leaf(2)), Branch(Empty, Branch(Leaf(3), Empty)))
  println(int(depth(tree)) <> " " <> int(sum_leaves(tree)))

  println(multiple_subjects(0, "", False))
  println(multiple_subjects(1, "z", True))
  println(multiple_subjects(2, "z", True))
  println(multiple_subjects(3, "x", False))
  println(multiple_subjects(4, "y", False))
  println(multiple_subjects(5, "z", True))
  println(multiple_subjects(6, "z", False))

  println(nested_tuples(#(#(0, "a"), [])))
  println(nested_tuples(#(#(1, "b"), [#(True, 10)])))
  println(nested_tuples(#(#(1, "c"), [#(False, 1), #(False, 20)])))
  println(nested_tuples(#(#(2, "d"), [#(False, 1), #(True, 20)])))

  println(
    bools(True, True)
    <> bools(True, False)
    <> bools(False, True)
    <> bools(False, False),
  )
  println(results(Ok(Ok(-1))))
  println(results(Ok(Ok(1))))
  println(results(Ok(Error("e"))))
  println(results(Error(Nil)))
  println(
    exec_io.list(
      [#("a", "b"), #("a", "c"), #("c", "b"), #("", ""), #("x", "x"), #("x", "y")],
      fn(p) { strings(p.0, p.1) },
    ),
  )

  // Destructuring lets.
  let #(a, #(b, c)) = #(1, #("two", [3]))
  let assert Click(x:, y:) = Click(10, 20)
  let assert [first, ..rest] as all = [1, 2, 3]
  println(
    int(a) <> b <> ints(c) <> int(x + y) <> int(first) <> ints(rest) <> ints(
      all,
    ),
  )
}
