import exec_io.{int, ints, println}

fn with_pair(f: fn(Int, String) -> a) -> a {
  f(1, "one")
}

fn try(result: Result(a, e), next: fn(a) -> Result(b, e)) -> Result(b, e) {
  case result {
    Ok(value) -> next(value)
    Error(error) -> Error(error)
  }
}

fn each(list: List(a), f: fn(a) -> Nil) -> Nil {
  case list {
    [] -> Nil
    [first, ..rest] -> {
      f(first)
      each(rest, f)
    }
  }
}

fn defer(cleanup: fn() -> Nil, body: fn() -> a) -> a {
  let result = body()
  cleanup()
  result
}

fn fold(list: List(a), initial: b, f: fn(b, a) -> b) -> b {
  case list {
    [] -> initial
    [first, ..rest] -> fold(rest, f(initial, first), f)
  }
}

fn parse(n: Int) -> Result(Int, String) {
  case n >= 0 {
    True -> Ok(n)
    False -> Error("negative: " <> int(n))
  }
}

fn add_all(a: Int, b: Int, c: Int) -> Result(Int, String) {
  use x <- try(parse(a))
  use y <- try(parse(b))
  use z <- try(parse(c))
  Ok(x + y + z)
}

fn show(result: Result(Int, String)) -> String {
  case result {
    Ok(n) -> "Ok(" <> int(n) <> ")"
    Error(e) -> "Error(" <> e <> ")"
  }
}

pub fn main() -> Nil {
  {
    use n, s <- with_pair
    println(int(n) <> " " <> s)
  }
  {
    use _, s <- with_pair()
    println("discarded the int, kept " <> s)
  }
  println(show(add_all(1, 2, 3)))
  println(show(add_all(1, -2, 3)))
  println(show(add_all(1, 2, -3)))

  let prefix = "item "
  {
    use item <- each([1, 2, 3])
    println(prefix <> int(item))
  }

  let total = {
    use acc, item <- fold([1, 2, 3, 4], 0)
    acc + item * 10
  }
  println(int(total))

  let reversed = {
    use acc, item <- fold(["a", "b", "c"], [])
    [item, ..acc]
  }
  println(exec_io.list(reversed, fn(s) { s }))

  let value = {
    use <- defer(fn() { println("cleanup") })
    println("body")
    ints([1, 2])
  }
  println(value)
}
