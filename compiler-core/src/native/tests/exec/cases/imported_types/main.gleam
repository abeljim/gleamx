import colours.{
  type Brush, type Colour, type Paint, Blue, Brush, Green, Mix, NoBrush, Red,
  Solid,
}
import exec_io.{bool, int, println}

fn opposite(colour: Colour) -> Colour {
  case colour {
    Red -> Green
    Green -> Blue
    Blue -> Red
  }
}

fn swap_mix(paint: Paint) -> Paint {
  case paint {
    Mix(a, b, ratio:) -> Mix(b, a, ratio: 1.0 -. ratio)
    Solid(_) -> paint
  }
}

fn upgrade(brush: Brush) -> Brush {
  case brush {
    NoBrush -> Brush(1, Solid(Red))
    Brush(..) as b -> Brush(..b, size: b.size * 2)
  }
}

fn map(list: List(a), f: fn(a) -> b) -> List(b) {
  case list {
    [] -> []
    [first, ..rest] -> [f(first), ..map(rest, f)]
  }
}

pub fn main() -> Nil {
  let all = colours.colours()
  println(exec_io.list(map(all, opposite), colours.name))
  println(exec_io.list([Blue, ..all], colours.name))
  println(bool(colours.same_colour(Red, opposite(Blue))) <> bool(Red == Green))
  println(bool(all == [Red, Green, Blue]) <> bool(all == [Red]))

  let mix = Mix(Solid(Red), Mix(Solid(Green), Solid(Blue), 0.25), ratio: 0.75)
  println(colours.describe(mix))
  println(colours.describe(swap_mix(mix)))
  println(bool(swap_mix(swap_mix(mix)) == mix))
  let assert Mix(_, Mix(..) as inner, ..) = mix
  println(colours.describe(inner) <> " " <> exec_io.float(inner.ratio))

  let brushes = [NoBrush, upgrade(NoBrush), upgrade(upgrade(NoBrush))]
  println(exec_io.ints(map(brushes, colours.brush_size)))
  println(exec_io.ints(map(map(brushes, upgrade), colours.brush_size)))
  let assert [_, Brush(paint:, ..), ..] = brushes
  println(colours.describe(paint))

  let phantom: colours.Phantom(Int) = colours.Phantom
  println(bool(phantom == colours.Phantom))
  // Imported enums inside tuples and results, through generic code.
  let pairs = [#(Red, 1), #(Blue, 2)]
  println(exec_io.list(pairs, fn(p) { colours.name(p.0) <> int(p.1) }))
  let result: Result(Colour, Colour) = Error(Green)
  case result {
    Ok(c) -> println("ok " <> colours.name(c))
    Error(c) -> println("error " <> colours.name(c))
  }
}
