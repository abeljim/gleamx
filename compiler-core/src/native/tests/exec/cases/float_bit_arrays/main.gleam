//// Float segments of bit arrays write and read unboxed Floats.

import exec_io.{float, float_exact, int, println}

fn encode(x: Float, y: Float) -> BitArray {
  <<x:float, y:float-32, x:float-16-little, 7>>
}

fn decode(bits: BitArray) -> String {
  case bits {
    <<1.5:float, rest:bits>> -> "starts with 1.5, then " <> decode(rest)
    <<x:float, y:float-32, z:float-16-little, tail>> ->
      float_exact(x) <> " " <> float(y) <> " " <> float(z) <> " " <> int(tail)
    <<y:float-32, z:float-16-little, tail>> ->
      float(y) <> " " <> float(z) <> " " <> int(tail)
    _ -> "no match"
  }
}

fn sum_floats(bits: BitArray, acc: Float) -> Float {
  case bits {
    <<x:float-32, rest:bits>> -> sum_floats(rest, acc +. x)
    _ -> acc
  }
}

fn floats(values: List(Float), acc: BitArray) -> BitArray {
  case values {
    [] -> acc
    [value, ..rest] -> floats(rest, <<acc:bits, value:float-32>>)
  }
}

pub fn main() -> Nil {
  println(decode(encode(0.1, 2.5)))
  println(decode(encode(1.5, -0.75)))
  let size = 64
  let x = 3.25
  let assert <<y:float-size(size)>> = <<x:float-size(size)>>
  println("round trip: " <> float(y))
  let assert <<a:float-little, b:float-big>> = <<
    x:float-little,
    { x *. 2.0 }:float,
  >>
  println("endianness: " <> float(a) <> " " <> float(b))
  let bits = floats([0.5, 1.5, 2.25, -1.0], <<>>)
  println("sum: " <> float(sum_floats(bits, 0.0)))
  // Not finite: no match.
  case <<0x7FF0000000000000:64>> {
    <<x:float>> -> println("matched " <> float(x))
    _ -> println("infinity does not match")
  }
}
