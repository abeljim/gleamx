import exec_io.{bool, int, println}

// Not a tail call: the stack grows with `n`.
fn sum_to(n: Int) -> Int {
  case n {
    0 -> 0
    _ -> n + sum_to(n - 1)
  }
}

fn build(n: Int) -> List(Int) {
  case n {
    0 -> []
    _ -> [n, ..build(n - 1)]
  }
}

fn count(n: Int, acc: Int) -> Int {
  case n {
    0 -> acc
    _ -> count(n - 1, acc + 1)
  }
}

// Mutual tail recursion.
fn is_even(n: Int) -> Bool {
  case n {
    0 -> True
    _ -> is_odd(n - 1)
  }
}

fn is_odd(n: Int) -> Bool {
  case n {
    0 -> False
    _ -> is_even(n - 1)
  }
}

// A tail call in a guarded clause, in a nested case and after `&&`.
fn loop(n: Int, acc: Int) -> Int {
  case n {
    _ if n <= 0 -> acc
    _ ->
      case n % 3 {
        0 -> loop(n - 1, acc + 3)
        _ -> loop(n - 1, acc + 1)
      }
  }
}

fn all_positive(list: List(Int)) -> Bool {
  case list {
    [] -> True
    [first, ..rest] -> first > 0 && all_positive(rest)
  }
}

fn any_negative(list: List(Int)) -> Bool {
  case list {
    [] -> False
    [first, ..rest] -> first < 0 || any_negative(rest)
  }
}

// Tail calls through closures.
fn apply_n(f: fn(Int) -> Int, n: Int, x: Int) -> Int {
  case n {
    0 -> x
    _ -> apply_n(f, n - 1, f(x))
  }
}

fn countdown(n: Int, k: fn(Int) -> Int) -> Int {
  case n {
    0 -> k(0)
    _ -> countdown(n - 1, k)
  }
}

pub fn main() -> Nil {
  println(int(sum_to(10_000)))
  let list = build(10_000)
  println(int(count(0, 0)) <> " " <> int(count(1_000_000, 0)))
  println(bool(is_even(1_000_000)) <> " " <> bool(is_odd(777_777)))
  println(int(loop(1_000_000, 0)))
  println(bool(all_positive(list)) <> " " <> bool(any_negative(list)))
  println(int(apply_n(fn(x) { x + 2 }, 100_000, 0)))
  println(int(countdown(100_000, fn(x) { x + 1 })))
}
