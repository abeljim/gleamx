//// A record of 70 fields: only fields of index below 64 can hold raw
//// doubles, so `f60` to `f63` are raw and `f64` to `f69` boxed `Float`s.
//// A field is a `Float` when its index is a multiple of 3 or at least 60,
//// else an `Int`.

pub type Wide {
  Wide(
    f0: Float,
    f1: Int,
    f2: Int,
    f3: Float,
    f4: Int,
    f5: Int,
    f6: Float,
    f7: Int,
    f8: Int,
    f9: Float,
    f10: Int,
    f11: Int,
    f12: Float,
    f13: Int,
    f14: Int,
    f15: Float,
    f16: Int,
    f17: Int,
    f18: Float,
    f19: Int,
    f20: Int,
    f21: Float,
    f22: Int,
    f23: Int,
    f24: Float,
    f25: Int,
    f26: Int,
    f27: Float,
    f28: Int,
    f29: Int,
    f30: Float,
    f31: Int,
    f32: Int,
    f33: Float,
    f34: Int,
    f35: Int,
    f36: Float,
    f37: Int,
    f38: Int,
    f39: Float,
    f40: Int,
    f41: Int,
    f42: Float,
    f43: Int,
    f44: Int,
    f45: Float,
    f46: Int,
    f47: Int,
    f48: Float,
    f49: Int,
    f50: Int,
    f51: Float,
    f52: Int,
    f53: Int,
    f54: Float,
    f55: Int,
    f56: Int,
    f57: Float,
    f58: Int,
    f59: Int,
    f60: Float,
    f61: Float,
    f62: Float,
    f63: Float,
    f64: Float,
    f65: Float,
    f66: Float,
    f67: Float,
    f68: Float,
    f69: Float,
  )
}

pub fn new() -> Wide {
  Wide(
    0.5,
    1,
    2,
    3.5,
    4,
    5,
    6.5,
    7,
    8,
    9.5,
    10,
    11,
    12.5,
    13,
    14,
    15.5,
    16,
    17,
    18.5,
    19,
    20,
    21.5,
    22,
    23,
    24.5,
    25,
    26,
    27.5,
    28,
    29,
    30.5,
    31,
    32,
    33.5,
    34,
    35,
    36.5,
    37,
    38,
    39.5,
    40,
    41,
    42.5,
    43,
    44,
    45.5,
    46,
    47,
    48.5,
    49,
    50,
    51.5,
    52,
    53,
    54.5,
    55,
    56,
    57.5,
    58,
    59,
    60.5,
    61.5,
    62.5,
    63.5,
    64.5,
    65.5,
    66.5,
    67.5,
    68.5,
    69.5,
  )
}

pub fn float_sum(wide: Wide) -> Float {
  wide.f0
  +. wide.f3
  +. wide.f6
  +. wide.f9
  +. wide.f12
  +. wide.f15
  +. wide.f18
  +. wide.f21
  +. wide.f24
  +. wide.f27
  +. wide.f30
  +. wide.f33
  +. wide.f36
  +. wide.f39
  +. wide.f42
  +. wide.f45
  +. wide.f48
  +. wide.f51
  +. wide.f54
  +. wide.f57
  +. wide.f60
  +. wide.f61
  +. wide.f62
  +. wide.f63
  +. wide.f64
  +. wide.f65
  +. wide.f66
  +. wide.f67
  +. wide.f68
  +. wide.f69
}

pub fn int_sum(wide: Wide) -> Int {
  wide.f1
  + wide.f2
  + wide.f4
  + wide.f5
  + wide.f7
  + wide.f8
  + wide.f10
  + wide.f11
  + wide.f13
  + wide.f14
  + wide.f16
  + wide.f17
  + wide.f19
  + wide.f20
  + wide.f22
  + wide.f23
  + wide.f25
  + wide.f26
  + wide.f28
  + wide.f29
  + wide.f31
  + wide.f32
  + wide.f34
  + wide.f35
  + wide.f37
  + wide.f38
  + wide.f40
  + wide.f41
  + wide.f43
  + wide.f44
  + wide.f46
  + wide.f47
  + wide.f49
  + wide.f50
  + wide.f52
  + wide.f53
  + wide.f55
  + wide.f56
  + wide.f58
  + wide.f59
}

/// Updates a raw field, a boxed `Float` field and an `Int` field.
pub fn bump(wide: Wide, by: Float) -> Wide {
  Wide(..wide, f63: wide.f63 +. by, f66: wide.f66 *. by, f1: wide.f1 + 1)
}

pub fn describe(wide: Wide) -> String {
  case wide {
    Wide(f63: 63.5, f66: 66.5, ..) -> "fresh"
    Wide(f0: 0.5, f64: x, ..) if x >. 64.0 -> "bumped"
    _ -> "other"
  }
}
