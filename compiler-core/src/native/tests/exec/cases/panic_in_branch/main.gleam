import exec_io.{int, ints, println}

fn check(values: List(Int), limit: Int) -> List(Int) {
  // A clause that panics while heap values are alive, in a non-tail case.
  let checked = case values {
    [] -> []
    [first, ..] if first > limit ->
      panic as { "first value " <> int(first) <> " is over " <> int(limit) }
    _ -> values
  }
  [0, ..checked]
}

pub fn main() -> Nil {
  let kept = [100, 200]
  println(ints(check([1, 2], 5)))
  println(ints(check([], 5)))
  let result = check([9, 1], 5)
  println(ints(result) <> ints(kept))
}
