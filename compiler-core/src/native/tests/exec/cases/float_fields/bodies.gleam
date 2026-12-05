//// Types with `Float` fields defined in another module: their objects hold
//// the doubles themselves (`RAW_FIELDS`), and other modules read, build,
//// update, match and copy them.

pub type Body {
  Body(name: String, x: Float, y: Float, mass: Float, hits: Int)
}

/// Variants of different layouts: `id` is shared and a word in both; `size`
/// is a raw double in `Big` only.
pub type Mixed {
  Small(id: Int)
  Big(id: Int, size: Float)
}

/// An opaque type: other modules cannot see its fields, but can copy its
/// constants.
pub opaque type Meters {
  Meters(value: Float, unit: String)
}

pub fn meters(value: Float) -> Meters {
  Meters(value, "m")
}

pub fn meters_value(meters: Meters) -> Float {
  meters.value
}

pub const sun = Body("sun", 0.0, 0.0, 39.47, 0)

pub const ten_meters = Meters(10.0, "m")

pub const mixed = [Small(1), Big(2, 2.5)]
