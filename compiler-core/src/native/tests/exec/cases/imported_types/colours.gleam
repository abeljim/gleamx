//// Types whose representation differs between this module (where their
//// constructors are known) and the modules importing them.

/// Only constructors without fields: immediates.
pub type Colour {
  Red
  Green
  Blue
}

/// Only constructors with fields: always pointers.
pub type Paint {
  Solid(Colour)
  Mix(Paint, Paint, ratio: Float)
}

/// Both.
pub type Brush {
  NoBrush
  Brush(size: Int, paint: Paint)
}

pub type Phantom(a) {
  Phantom
}

pub fn colours() -> List(Colour) {
  [Red, Green, Blue]
}

pub fn name(colour: Colour) -> String {
  case colour {
    Red -> "red"
    Green -> "green"
    Blue -> "blue"
  }
}

pub fn describe(paint: Paint) -> String {
  case paint {
    Solid(colour) -> name(colour)
    Mix(a, b, ratio:) if ratio >. 0.5 -> "mostly " <> describe(a) <> "+" <> describe(b)
    Mix(a, b, ..) -> describe(a) <> "+mostly " <> describe(b)
  }
}

pub fn same_colour(a: Colour, b: Colour) -> Bool {
  a == b
}

pub fn brush_size(brush: Brush) -> Int {
  case brush {
    NoBrush -> 0
    Brush(size:, ..) -> size
  }
}
