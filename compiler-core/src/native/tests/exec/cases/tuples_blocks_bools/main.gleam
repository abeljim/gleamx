import exec_io.{bool, float, int, println}

fn traced(label: String, value: Bool) -> Bool {
  println("  evaluated " <> label)
  value
}

fn swap(pair: #(a, b)) -> #(b, a) {
  #(pair.1, pair.0)
}

fn unit() -> #() {
  #()
}

pub fn main() -> Nil {
  let t = #(1, "two", 3.0, #(4, #("five", [6])), Nil, True)
  println(int(t.0) <> t.1 <> float(t.2) <> int({ t.3 }.0) <> { { t.3 }.1 }.0)
  let #(_, _, _, #(_, #(_, six)), nil, yes) = t
  println(exec_io.ints(six) <> bool(nil == Nil) <> bool(yes))
  let s = swap(#("a", 1))
  println(int(s.0) <> s.1)
  let swapped_twice = swap(swap(#([1], 2.5)))
  println(exec_io.ints(swapped_twice.0) <> float(swapped_twice.1))
  println(bool(unit() == #()))

  // Blocks as values, nested.
  let value = {
    let a = 1
    let b = {
      let c = a + 1
      c * 10
    }
    a + b
  }
  println(int(value))
  let tuple_in_block = { #({ 1 + 1 }, { "x" <> "y" }) }
  println(int(tuple_in_block.0) <> tuple_in_block.1)

  // Short-circuiting.
  println("and:")
  println(bool(traced("a", False) && traced("b", True)))
  println(bool(traced("c", True) && traced("d", False)))
  println("or:")
  println(bool(traced("e", True) || traced("f", False)))
  println(bool(traced("g", False) || traced("h", True)))
  println("mixed:")
  println(bool(
    traced("i", False) || traced("j", True) && traced("k", False),
  ))
  println(bool(!traced("l", False) && !{ traced("m", True) || traced("n", True) }))
  let flags = [True, False, True]
  println(bool(all(flags)) <> " " <> bool(any(flags)) <> " " <> bool(all([])))
}

fn all(flags: List(Bool)) -> Bool {
  case flags {
    [] -> True
    [first, ..rest] -> first && all(rest)
  }
}

fn any(flags: List(Bool)) -> Bool {
  case flags {
    [] -> False
    [first, ..rest] -> first || any(rest)
  }
}
