//! `comptime_float`: Zig's compile-time float, an IEEE binary128 value.
//!
//! Rust-only support for `Builder::fp_const_f128` (`fpConst` takes a
//! `comptime val: comptime_float`). Zig stores a `comptime_float` as an
//! `f128`, parses literals into it with `std.fmt.parseFloat(f128, ...)` and
//! coerces it to a float type with `@floatCast`: both round to nearest, ties
//! to even. [`ComptimeFloat`] reproduces both roundings exactly with big
//! integer arithmetic. See `PORTING.md`.

use std::fmt;
use std::str::FromStr;

use num_bigint::BigUint;

/// A `comptime_float`: an IEEE binary128 (`f128`) value, stored as its bits.
///
/// Build one from a Zig float literal ([`ComptimeFloat::parse`], decimal or
/// hexadecimal), from a `(negative, exponent, mantissa)` triple
/// ([`ComptimeFloat::from_parts`]), from `f128` bits or exactly from an
/// `f64`. The `to_*` conversions are Zig's `@floatCast` from `f128`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ComptimeFloat(pub u128);

/// Why [`ComptimeFloat::parse`] rejected a string.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ComptimeFloatParseError;

impl fmt::Display for ComptimeFloatParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid float literal")
    }
}

impl std::error::Error for ComptimeFloatParseError {}

/// An IEEE-style binary floating-point format.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Format {
    /// Significand bits, including the leading (hidden or explicit) bit.
    precision: u32,
    /// Exponent field bits.
    exponent_bits: u32,
    /// Whether the leading significand bit is stored (x87 `f80`).
    explicit_integer_bit: bool,
}

impl Format {
    const F16: Format = Format::ieee(11, 5);
    const F32: Format = Format::ieee(24, 8);
    const F64: Format = Format::ieee(53, 11);
    const F80: Format = Format {
        precision: 64,
        exponent_bits: 15,
        explicit_integer_bit: true,
    };
    const F128: Format = Format::ieee(113, 15);

    const fn ieee(precision: u32, exponent_bits: u32) -> Format {
        Format {
            precision,
            exponent_bits,
            explicit_integer_bit: false,
        }
    }

    fn bias(self) -> i64 {
        (1 << (self.exponent_bits - 1)) - 1
    }

    /// The largest unbiased exponent of a finite value.
    fn emax(self) -> i64 {
        self.bias()
    }

    /// The smallest unbiased exponent of a normal value.
    fn emin(self) -> i64 {
        1 - self.bias()
    }

    /// Stored fraction bits.
    fn fraction_bits(self) -> u32 {
        if self.explicit_integer_bit {
            self.precision
        } else {
            self.precision - 1
        }
    }

    fn sign_shift(self) -> u32 {
        self.fraction_bits() + self.exponent_bits
    }

    fn max_exponent_field(self) -> u128 {
        (1 << self.exponent_bits) - 1
    }

    fn infinity(self, negative: bool) -> u128 {
        let integer_bit = if self.explicit_integer_bit {
            1 << (self.precision - 1)
        } else {
            0
        };
        (negative as u128) << self.sign_shift()
            | self.max_exponent_field() << self.fraction_bits()
            | integer_bit
    }

    /// The quiet bit of a NaN's fraction.
    fn quiet_bit(self) -> u128 {
        1 << (self.precision - 2)
    }

    /// Encodes `significand * 2^exponent` (already rounded: `significand`
    /// has at most `precision` bits, and fewer only for a subnormal, whose
    /// `exponent` is the subnormal exponent).
    fn encode(self, negative: bool, significand: u128, exponent: i64) -> u128 {
        let sign = (negative as u128) << self.sign_shift();
        if significand == 0 {
            return sign;
        }
        let leading = 1u128 << (self.precision - 1);
        let (field, fraction) = if significand & leading != 0 {
            let field = exponent + i64::from(self.precision) - 1 + self.bias();
            let fraction = if self.explicit_integer_bit {
                significand
            } else {
                significand & (leading - 1)
            };
            (field as u128, fraction)
        } else {
            (0, significand)
        };
        sign | field << self.fraction_bits() | fraction
    }
}

/// A float value decoded from its bits.
enum Decoded {
    Nan {
        negative: bool,
        payload: u128,
    },
    Infinity {
        negative: bool,
    },
    /// `(-1)^negative * significand * 2^exponent`.
    Finite {
        negative: bool,
        significand: u128,
        exponent: i64,
    },
}

fn decode(format: Format, bits: u128) -> Decoded {
    let negative = (bits >> format.sign_shift()) & 1 == 1;
    let field = (bits >> format.fraction_bits()) & format.max_exponent_field();
    let fraction = bits & ((1 << format.fraction_bits()) - 1);
    let mantissa_bits = format.precision - 1;
    if field == format.max_exponent_field() {
        let payload = fraction & ((1 << mantissa_bits) - 1);
        return if payload == 0 {
            Decoded::Infinity { negative }
        } else {
            Decoded::Nan { negative, payload }
        };
    }
    let (significand, field) = match (field, format.explicit_integer_bit) {
        (0, _) => (fraction, 1),
        (_, true) => (fraction, field),
        (_, false) => (fraction | 1 << mantissa_bits, field),
    };
    Decoded::Finite {
        negative,
        significand,
        exponent: field as i64 - format.bias() - i64::from(mantissa_bits),
    }
}

/// Rounds `numerator / denominator * 2^scale` (both positive) to `format`,
/// to nearest with ties to even, giving `(significand, exponent)` for
/// [`Format::encode`] or `None` on overflow.
fn round(
    format: Format,
    numerator: &BigUint,
    denominator: &BigUint,
    scale: i64,
) -> Option<(u128, i64)> {
    let precision = i64::from(format.precision);
    // The exponent `e` of the leading bit: 2^e <= value < 2^(e + 1).
    let mut e = numerator.bits() as i64 - denominator.bits() as i64;
    let below = if e >= 0 {
        numerator < &(denominator << e as u64)
    } else {
        &(numerator << (-e) as u64) < denominator
    };
    if below {
        e -= 1;
    }
    e += scale;
    if e > format.emax() {
        return None;
    }
    // The result's units are 2^quantum.
    let mut quantum = e.max(format.emin()) - (precision - 1);
    // `value / 2^quantum` = numerator * 2^(scale - quantum) / denominator.
    let shift = scale - quantum;
    let (n, d) = if shift >= 0 {
        (numerator << shift as u64, denominator.clone())
    } else {
        (numerator.clone(), denominator << (-shift) as u64)
    };
    let quotient = &n / &d;
    let twice_remainder = (&n - &quotient * &d) << 1u32;
    let mut significand = u128::try_from(&quotient).expect("rounded significand fits");
    if twice_remainder > d || (twice_remainder == d && significand & 1 == 1) {
        significand += 1;
    }
    if significand == 1 << format.precision {
        significand >>= 1;
        quantum += 1;
    }
    let leading_bit = 127 - i64::from(significand.leading_zeros());
    if significand != 0 && quantum + leading_bit > format.emax() {
        return None;
    }
    Some((significand, quantum))
}

/// Rounds `(-1)^negative * numerator / denominator * 2^scale` to `format`'s
/// bits.
fn round_to_bits(
    format: Format,
    negative: bool,
    numerator: &BigUint,
    denominator: &BigUint,
    scale: i64,
) -> u128 {
    if numerator.bits() == 0 {
        return format.encode(negative, 0, 0);
    }
    match round(format, numerator, denominator, scale) {
        Some((significand, exponent)) => format.encode(negative, significand, exponent),
        None => format.infinity(negative),
    }
}

/// `@floatCast` of a value of format `from` (given by its bits) to `to`.
/// NaNs are quieted and keep the top bits of their payload, as
/// compiler-rt's conversions do.
fn convert(from: Format, to: Format, bits: u128) -> u128 {
    match decode(from, bits) {
        Decoded::Nan { negative, payload } => {
            let from_bits = from.precision - 1;
            let to_bits = to.precision - 1;
            let payload = if to_bits >= from_bits {
                payload << (to_bits - from_bits)
            } else {
                payload >> (from_bits - to_bits)
            };
            let integer_bit = if to.explicit_integer_bit {
                1 << to_bits
            } else {
                0
            };
            (negative as u128) << to.sign_shift()
                | to.max_exponent_field() << to.fraction_bits()
                | integer_bit
                | to.quiet_bit()
                | payload
        }
        Decoded::Infinity { negative } => to.infinity(negative),
        Decoded::Finite {
            negative,
            significand,
            exponent,
        } => round_to_bits(
            to,
            negative,
            &BigUint::from(significand),
            &BigUint::from(1u32),
            exponent,
        ),
    }
}

impl ComptimeFloat {
    /// The value with these IEEE binary128 bits.
    pub const fn from_bits(bits: u128) -> ComptimeFloat {
        ComptimeFloat(bits)
    }

    /// The IEEE binary128 bits.
    pub const fn to_bits(self) -> u128 {
        self.0
    }

    /// `@as(comptime_float, val)`: exact, since every `f64` is an `f128`.
    pub fn from_f64(val: f64) -> ComptimeFloat {
        ComptimeFloat(convert(
            Format::F64,
            Format::F128,
            u128::from(val.to_bits()),
        ))
    }

    /// `(-1)^negative * mantissa * 2^exponent`, rounded to `f128` (to
    /// nearest, ties to even) when `mantissa` has more than 113 significant
    /// bits or the value is out of `f128`'s range.
    pub fn from_parts(negative: bool, exponent: i64, mantissa: u128) -> ComptimeFloat {
        ComptimeFloat(round_to_bits(
            Format::F128,
            negative,
            &BigUint::from(mantissa),
            &BigUint::from(1u32),
            exponent,
        ))
    }

    /// `std.fmt.parseFloat(f128, text)`, which is how Zig turns a float
    /// literal into a `comptime_float`: correctly rounded (to nearest, ties
    /// to even).
    ///
    /// Accepts an optional `+`/`-`, then a decimal literal (`1.5`, `1e-3`,
    /// `2.5E+10`, `.5`, `5.`) or a hexadecimal one (`0x1.8p3`, `0X1P-1074`,
    /// `0x10`), with `_` allowed between digits, or `inf`, `infinity` or
    /// `nan` in any case.
    pub fn parse(text: &str) -> Result<ComptimeFloat, ComptimeFloatParseError> {
        let (negative, rest) = match text.as_bytes().first() {
            Some(b'-') => (true, &text[1..]),
            Some(b'+') => (false, &text[1..]),
            _ => (false, text),
        };
        let lower = rest.to_ascii_lowercase();
        let sign = (negative as u128) << 127;
        match lower.as_str() {
            "inf" | "infinity" => return Ok(ComptimeFloat(Format::F128.infinity(negative))),
            "nan" => return Ok(ComptimeFloat(sign | 0x7fff_8000 << 96)),
            _ => {}
        }
        let (radix, digits) = match lower.strip_prefix("0x") {
            Some(digits) => (16, digits),
            None => (10, lower.as_str()),
        };
        let exponent_marker = if radix == 16 { 'p' } else { 'e' };
        let (significand_text, exponent_text) = match digits.split_once(exponent_marker) {
            Some((significand, exponent)) => (significand, Some(exponent)),
            None => (digits, None),
        };
        let (integer_text, fraction_text) = match significand_text.split_once('.') {
            Some((integer, fraction)) => (integer, fraction),
            None => (significand_text, ""),
        };
        let integer_digits = digit_string(integer_text, radix)?;
        let fraction_digits = digit_string(fraction_text, radix)?;
        if integer_digits.is_empty() && fraction_digits.is_empty() {
            return Err(ComptimeFloatParseError);
        }
        let exponent = match exponent_text {
            Some(text) => parse_exponent(text)?,
            None => 0,
        };
        let all_digits = [integer_digits.as_bytes(), fraction_digits.as_bytes()].concat();
        let mantissa = BigUint::parse_bytes(&all_digits, radix).ok_or(ComptimeFloatParseError)?;
        if mantissa.bits() == 0 {
            return Ok(ComptimeFloat(sign));
        }
        let fraction_len = fraction_digits.len() as i64;
        let one = BigUint::from(1u32);
        let bits = if radix == 16 {
            // mantissa * 2^(exponent - 4 * fraction_len); far outside
            // `f128`'s range the result is the same as at the clamp.
            let scale = exponent.saturating_sub(4 * fraction_len);
            let scale = scale.clamp(-40_000 - mantissa.bits() as i64, 40_000);
            round_to_bits(Format::F128, negative, &mantissa, &one, scale)
        } else {
            // mantissa * 10^(exponent - fraction_len). 10^5000 exceeds the
            // largest `f128` and 10^-5000 times any mantissa with at most
            // `digits` digits is below half the smallest subnormal once
            // shifted by the digit count, so clamp there.
            let digits = all_digits.len() as i64;
            let power = exponent
                .saturating_sub(fraction_len)
                .clamp(-5_000 - digits, 5_000);
            let ten = BigUint::from(10u32);
            if power >= 0 {
                let numerator = mantissa * ten.pow(power as u32);
                round_to_bits(Format::F128, negative, &numerator, &one, 0)
            } else {
                let denominator = ten.pow((-power) as u32);
                round_to_bits(Format::F128, negative, &mantissa, &denominator, 0)
            }
        };
        Ok(ComptimeFloat(bits))
    }

    /// `@as(f16, val)`, as IEEE binary16 bits.
    pub fn to_f16_bits(self) -> u16 {
        convert(Format::F128, Format::F16, self.0) as u16
    }

    /// `@as(f32, val)`.
    pub fn to_f32(self) -> f32 {
        f32::from_bits(convert(Format::F128, Format::F32, self.0) as u32)
    }

    /// `@as(f64, val)`.
    pub fn to_f64(self) -> f64 {
        f64::from_bits(convert(Format::F128, Format::F64, self.0) as u64)
    }

    /// `@as(f80, val)`, as x87 extended-precision bits (the low 80 bits,
    /// with the explicit integer bit).
    pub fn to_f80_bits(self) -> u128 {
        convert(Format::F128, Format::F80, self.0)
    }
}

impl FromStr for ComptimeFloat {
    type Err = ComptimeFloatParseError;

    fn from_str(text: &str) -> Result<ComptimeFloat, ComptimeFloatParseError> {
        ComptimeFloat::parse(text)
    }
}

impl From<f64> for ComptimeFloat {
    fn from(val: f64) -> ComptimeFloat {
        ComptimeFloat::from_f64(val)
    }
}

/// The digits of `text` with `_` separators removed; `_` must sit between
/// two digits.
fn digit_string(text: &str, radix: u32) -> Result<String, ComptimeFloatParseError> {
    let bytes = text.as_bytes();
    let mut digits = String::with_capacity(bytes.len());
    for (index, &byte) in bytes.iter().enumerate() {
        if byte == b'_' {
            let between = index > 0
                && index + 1 < bytes.len()
                && (bytes[index - 1] as char).is_digit(radix)
                && (bytes[index + 1] as char).is_digit(radix);
            if !between {
                return Err(ComptimeFloatParseError);
            }
        } else if (byte as char).is_digit(radix) {
            digits.push(byte as char);
        } else {
            return Err(ComptimeFloatParseError);
        }
    }
    Ok(digits)
}

/// A signed decimal exponent, saturating far outside any float's range.
fn parse_exponent(text: &str) -> Result<i64, ComptimeFloatParseError> {
    let (negative, digits) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let digits = digit_string(digits, 10)?;
    if digits.is_empty() {
        return Err(ComptimeFloatParseError);
    }
    let mut value: i64 = 0;
    for digit in digits.bytes() {
        value = value
            .saturating_mul(10)
            .saturating_add(i64::from(digit - b'0'));
    }
    Ok(if negative { -value } else { value })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> ComptimeFloat {
        ComptimeFloat::parse(text).unwrap()
    }

    #[test]
    fn exact_values_round_trip() {
        for val in [
            0.0,
            -0.0,
            1.0,
            -2.5,
            0.1,
            f64::MAX,
            f64::MIN_POSITIVE,
            5e-324,
        ] {
            let float = ComptimeFloat::from_f64(val);
            assert_eq!(float.to_f64().to_bits(), val.to_bits());
            assert_eq!(float.to_f32(), val as f32);
        }
        assert_eq!(parse("1").to_bits(), 0x3fff << 112);
        assert_eq!(parse("-0x1p-16494").to_bits(), 1 << 127 | 1);
        assert_eq!(ComptimeFloat::from_parts(false, -2, 3).to_f64(), 0.75);
    }

    #[test]
    fn special_values() {
        assert_eq!(parse("inf").to_f16_bits(), 0x7c00);
        assert_eq!(parse("-Infinity").to_f80_bits(), 0xffff_8000_0000_0000_0000);
        assert_eq!(parse("nan").to_f16_bits(), 0x7e00);
        assert_eq!(parse("NaN").to_f80_bits(), 0x7fff_c000_0000_0000_0000);
        assert!(parse("nan").to_f64().is_nan());
        assert_eq!(
            ComptimeFloat::from_f64(f64::NAN).to_bits(),
            parse("nan").to_bits()
        );
        assert_eq!(parse("1e5000").to_f80_bits(), 0x7fff_8000_0000_0000_0000);
        assert_eq!(parse("1e-5000").to_bits(), 0);
        assert_eq!(parse("-1e-5000").to_bits(), 1 << 127);
        assert_eq!(parse("1e999999999999999999999").to_f64(), f64::INFINITY);
        assert_eq!(parse("0e999999999999999999999").to_bits(), 0);
    }

    #[test]
    fn rejects_malformed_literals() {
        for text in [
            "", "-", ".", "e5", "1e", "1e+", "0x", "0xp1", "1_", "_1", "1__0", "1._5", "1.5.0",
            "0x1.g", "1p3", "infin",
        ] {
            assert_eq!(
                ComptimeFloat::parse(text),
                Err(ComptimeFloatParseError),
                "{text}"
            );
        }
        assert_eq!(parse("1_000.000_1"), parse("1000.0001"));
        assert_eq!(parse("0x1_0p0"), parse("16"));
        assert_eq!(parse(".5"), parse("0.5"));
        assert_eq!(parse("0x.8"), parse("0.5"));
        assert_eq!(parse("0x1e"), parse("30"));
        assert_eq!(parse("5."), parse("5"));
        assert_eq!("2.5".parse::<ComptimeFloat>(), Ok(parse("0x1.4p1")));
    }

    #[test]
    fn rounds_ties_to_even_once() {
        // Halfway between 1 and the next f64: ties to even (1.0).
        assert_eq!(parse("0x1.00000000000008p0").to_f64(), 1.0);
        // Just above halfway, by less than an f64 ulp: rounds up, which
        // rounding through f64 first would miss.
        assert_eq!(
            parse("0x1.000000000000080000000000001p0").to_f64(),
            f64::from_bits(0x3ff0_0000_0000_0001)
        );
        // f16: 65520 is halfway between the largest finite value and 2^16.
        assert_eq!(parse("65520").to_f16_bits(), 0x7c00);
        assert_eq!(parse("65519.99").to_f16_bits(), 0x7bff);
        // f16 subnormals: 2^-25 ties to zero, a little more rounds up.
        assert_eq!(parse("0x1p-25").to_f16_bits(), 0);
        assert_eq!(
            parse("0x1.0000000000000000000000000001p-25").to_f16_bits(),
            1
        );
        // f80: the largest f128 overflows its 64-bit significand.
        assert_eq!(
            parse("0x1.ffffffffffffffffffffffffffffp16383").to_f80_bits(),
            0x7fff_8000_0000_0000_0000
        );
        assert_eq!(parse("0x1p-16445").to_f80_bits(), 1);
        assert_eq!(parse("0x1p-16446").to_f80_bits(), 0);
        assert_eq!(parse("0x1.8p-16446").to_f80_bits(), 1);
    }
}
