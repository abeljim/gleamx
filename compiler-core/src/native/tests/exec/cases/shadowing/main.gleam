import exec_io.{int, ints, println}

fn shadow_param(x: Int) -> Int {
  let x = x + 1
  let x = x * 2
  x
}

pub fn main() -> Nil {
  let x = 1
  let x = x + 1
  println(int(x))
  let x = {
    let x = x * 10
    x + 1
  }
  println(int(x))
  // A block's bindings do not leak out of it.
  let y = 5
  let z = {
    let y = 100
    y + 1
  }
  println(int(y) <> " " <> int(z))
  // Shadowing in case clauses.
  let list = [1, 2, 3]
  let list = case list {
    [x, ..list] -> [x * 100, ..list]
    [] -> []
  }
  println(ints(list) <> " " <> int(x))
  // Closures see the binding at their creation.
  let n = 1
  let f = fn() { n }
  let n = 2
  let g = fn(n) { n * 3 }
  let h = fn() { n }
  println(int(f()) <> " " <> int(g(10)) <> " " <> int(h()))
  // A closure shadowing a captured name.
  let s = "outer"
  let k = fn() {
    let before = s
    let s = s <> "!"
    before <> " " <> s
  }
  println(k() <> " " <> s)
  println(int(shadow_param(3)))
  // Shadowing a heap value with a value of another type.
  let v = [1, 2, 3]
  let v = ints(v)
  let v = v <> v
  println(v)
}
