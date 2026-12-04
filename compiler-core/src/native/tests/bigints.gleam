import gleam/string

const big = 123_456_789_012_345_678_901_234_567_890

const negative_big = -98_765_432_109_876_543_210

const pair = #(big, [negative_big, 1])

type Wrapper {
  Wrapper(value: Int, label: String)
}

pub fn main() {
  echo factorial(100)
  echo fibonacci(300, 0, 1)
  echo pow(2, 200)
  echo pow(2, 200) - pow(2, 200) + 1
  echo pow(3, 100) / pow(3, 98)
  echo boundaries(pow(2, 62))
  echo boundaries(pow(2, 63))
  echo boundaries(pow(2, 64))
  echo boundaries(0 - pow(2, 62))
  echo boundaries(0 - pow(2, 63))
  echo boundaries(0 - pow(2, 64))
  echo divisions([7, -7, pow(10, 30) + 7, 0 - pow(10, 30) - 7], [2, -2, pow(10, 20), 0 - pow(10, 20), 0])
  echo comparisons([0, pow(2, 62) - 1, pow(2, 62), pow(10, 40), 0 - pow(2, 62), 0 - pow(2, 62) - 1, 0 - pow(10, 40)])
  echo #(big, [big]) == #(pow(10, 29) + 23_456_789_012_345_678_901_234_567_890, [id(big)])
  echo Ok(pow(2, 70)) == Ok(pow(2, 70)) && Wrapper(pow(2, 80), "x") == Wrapper(pow(2, 80), "x")
  echo Wrapper(pow(2, 80), "x") != Wrapper(pow(2, 80) + 1, "x")
  echo pair == #(big, [negative_big, 1])
  echo pair
  echo Wrapper(negative_big, "neg")
  echo [classify(pow(10, 20)), classify(0 - pow(10, 20)), classify(1), classify(pow(10, 20) + 1), classify(pow(10, 30)), classify(-5)]
  echo show(pow(10, 25))
  echo string.inspect(0 - pow(2, 100))
  echo [pow(2, 62), 65, 66]
  echo bits(pow(2, 64) + 255, 72)
  echo <<{ 0 - pow(2, 64) }:size(72)>>
  echo <<{ pow(2, 64) + 258 }:size(72)-little>>
  echo <<{ pow(2, 70) + 1 }:8, { 0 - pow(2, 70) - 1 }:8>>
  echo <<123_456_789_012_345_678_901_234_567_890:128>>
  echo <<-1:100>>
  echo reads(<<255, 255, 255, 255, 255, 255, 255, 255, 255, 1>>)
  echo read_71(<<250, 72, 223, 189, 41, 97, 165, 0, 0, 0, 0, 177>>)
  echo read_wide(<<123_456_789_012_345_678_901_234_567_890:128>>)
  echo match_big(<<123_456_789_012_345_678_901_234_567_890:128>>)
  echo match_big(<<1:128>>)
  echo sum_to(1_000_000, 0)
  echo { pow(2, 64) } * { 0 - pow(2, 64) } / { pow(2, 64) }
  echo negate(pow(2, 62))
  echo negate(0 - pow(2, 62))
  Nil
}

fn id(x: a) -> a {
  x
}

fn factorial(n: Int) -> Int {
  case n {
    0 -> 1
    _ -> n * factorial(n - 1)
  }
}

fn fibonacci(n: Int, a: Int, b: Int) -> Int {
  case n {
    0 -> a
    _ -> fibonacci(n - 1, b, a + b)
  }
}

fn pow(base: Int, exponent: Int) -> Int {
  case exponent {
    0 -> 1
    _ -> base * pow(base, exponent - 1)
  }
}

fn negate(x: Int) -> Int {
  -x
}

fn boundaries(x: Int) -> List(Int) {
  [x - 1, x, x + 1, x * x, x / 3, x % 7, x * -1, -x, x - x, x + -x, x / x]
}

fn divisions(xs: List(Int), ys: List(Int)) -> List(#(Int, Int)) {
  case xs {
    [] -> []
    [x, ..rest] -> append(divide_by(x, ys), divisions(rest, ys))
  }
}

fn divide_by(x: Int, ys: List(Int)) -> List(#(Int, Int)) {
  case ys {
    [] -> []
    [y, ..rest] -> [#(x / y, x % y), ..divide_by(x, rest)]
  }
}

fn append(a: List(a), b: List(a)) -> List(a) {
  case a {
    [] -> b
    [x, ..rest] -> [x, ..append(rest, b)]
  }
}

fn comparisons(xs: List(Int)) -> List(List(Int)) {
  map(xs, fn(x) {
    map(xs, fn(y) {
      case x < y, x <= y, x > y, x >= y, x == y {
        True, True, False, False, False -> -1
        False, True, False, True, True -> 0
        False, False, True, True, False -> 1
        _, _, _, _, _ -> 99
      }
    })
  })
}

fn map(xs: List(a), f: fn(a) -> b) -> List(b) {
  case xs {
    [] -> []
    [x, ..rest] -> [f(x), ..map(rest, f)]
  }
}

fn classify(n: Int) -> String {
  case n {
    100_000_000_000_000_000_000 -> "10^20"
    -100_000_000_000_000_000_000 -> "-10^20"
    1 -> "one"
    n if n > 100_000_000_000_000_000_000 -> "more"
    _ -> "other"
  }
}

fn show(x: a) -> a {
  echo x
}

fn bits(value: Int, size: Int) -> BitArray {
  <<value:size(size)>>
}

fn reads(bits: BitArray) -> List(Int) {
  let assert <<a:64, _:bits>> = bits
  let assert <<b:64-signed, _:bits>> = bits
  let assert <<_:8, c:72-little>> = bits
  let assert <<d:80-signed-little>> = bits
  let assert <<e:63, _:bits>> = bits
  let assert <<f:62-signed, _:bits>> = bits
  let assert <<_:1, g:79>> = bits
  [a, b, c, d, e, f, g]
}

fn read_71(bits: BitArray) -> #(Int, Int) {
  let assert <<_:14, a:71-big-signed, _:bits>> = bits
  let assert <<_:14, b:71-little-signed, _:bits>> = bits
  #(a, b)
}

fn read_wide(bits: BitArray) -> #(Int, Int) {
  let assert <<a:128>> = bits
  let assert <<b:128-signed-little>> = bits
  #(a, b)
}

fn match_big(bits: BitArray) -> String {
  case bits {
    <<123_456_789_012_345_678_901_234_567_890:128>> -> "matched"
    _ -> "no match"
  }
}

fn sum_to(n: Int, acc: Int) -> Int {
  case n {
    0 -> acc
    _ -> sum_to(n - 1, acc + n * 1_000_000_000_000)
  }
}
