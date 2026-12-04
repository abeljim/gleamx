//! Bit array contents: encoding segments and reading them back, with the
//! Erlang target's semantics. Lowering uses it to build bit arrays known at
//! compile time, the interpreter for everything; the C runtime
//! (`runtime/gleam_rt_bits.c`) implements the same operations.

use super::nir::{Encoding, Endianness};
use num_bigint::BigInt;
use num_traits::{One, ToPrimitive, Zero};

/// Slices of at most this many bits are copied into a new bit array; longer
/// ones share the bytes of the bit array they are taken from. Erlang copies
/// binaries of up to 64 bytes too.
pub const COPY_MAX_BITS: u64 = 512;

/// A sequence of bits: bit `i` is bit `7 - i % 8` of `bytes[i / 8]`. The bits
/// after the last one in the last byte are 0.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Bits {
    bytes: Vec<u8>,
    len: u64,
}

impl Bits {
    pub fn new() -> Bits {
        Bits::default()
    }

    /// The first `len` bits of `bytes`.
    pub fn from_bytes(bytes: &[u8], len: u64) -> Bits {
        let mut bits = Bits::new();
        bits.push_slice(bytes, 0, len);
        bits
    }

    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The bytes, `len.div_ceil(8)` of them.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    /// Bit `index`, which must be in range.
    pub fn bit(&self, index: u64) -> bool {
        bit_at(&self.bytes, index)
    }

    pub fn push_bit(&mut self, bit: bool) {
        if self.len.is_multiple_of(8) {
            self.bytes.push(0);
        }
        if bit {
            let last = self.bytes.last_mut().expect("a byte");
            *last |= 0x80 >> (self.len % 8);
        }
        self.len += 1;
    }

    /// Appends `len` bits of `bytes` starting at bit `offset`.
    pub fn push_slice(&mut self, bytes: &[u8], offset: u64, len: u64) {
        if self.len.is_multiple_of(8) && offset.is_multiple_of(8) {
            let start = (offset / 8) as usize;
            let whole = (len / 8) as usize;
            self.bytes
                .extend_from_slice(bytes.get(start..start + whole).unwrap_or(&[]));
            self.len += whole as u64 * 8;
            for index in offset + whole as u64 * 8..offset + len {
                self.push_bit(bit_at(bytes, index));
            }
            return;
        }
        for index in offset..offset + len {
            self.push_bit(bit_at(bytes, index));
        }
    }

    pub fn push_bits(&mut self, other: &Bits) {
        self.push_slice(&other.bytes, 0, other.len);
    }

    /// `len` bits from bit `offset`.
    pub fn slice(&self, offset: u64, len: u64) -> Bits {
        let mut bits = Bits::new();
        bits.push_slice(&self.bytes, offset, len);
        bits
    }

    /// Appends the `size` low bits of the two's complement `value`, most
    /// significant first, without reordering bytes.
    fn push_low_bits(&mut self, value: &BigInt, size: u64) {
        for index in (0..size).rev() {
            self.push_bit(bigint_bit(value, index));
        }
    }

    /// Appends an `Int` segment: `value` truncated to `size` bits. For
    /// `Little`, the least significant byte comes first and the remaining
    /// `size % 8` most significant bits last, as on Erlang.
    pub fn push_int(&mut self, value: &BigInt, size: u64, endianness: Endianness) {
        match endianness {
            Endianness::Big => self.push_low_bits(value, size),
            Endianness::Little => {
                let whole = size / 8;
                for byte in 0..whole {
                    for index in (0..8).rev() {
                        self.push_bit(bigint_bit(value, byte * 8 + index));
                    }
                }
                for index in (0..size % 8).rev() {
                    self.push_bit(bigint_bit(value, whole * 8 + index));
                }
            }
        }
    }

    /// Appends a `Float` segment. `false` if `size` is not 16, 32 or 64.
    pub fn push_float(&mut self, value: f64, size: u64, endianness: Endianness) -> bool {
        let bits = match size {
            16 => u64::from(f64_to_f16_bits(value)),
            32 => u64::from((value as f32).to_bits()),
            64 => value.to_bits(),
            _ => return false,
        };
        self.push_int(&BigInt::from(bits), size, endianness);
        true
    }

    /// Appends a `String` segment.
    pub fn push_string(&mut self, string: &str, encoding: Encoding, endianness: Endianness) {
        match encoding {
            Encoding::Utf8 => self.push_slice(string.as_bytes(), 0, string.len() as u64 * 8),
            Encoding::Utf16 | Encoding::Utf32 => {
                for char in string.chars() {
                    self.push_codepoint(u32::from(char), encoding, endianness);
                }
            }
        }
    }

    /// Appends a `UtfCodepoint` segment.
    pub fn push_codepoint(&mut self, codepoint: u32, encoding: Encoding, endianness: Endianness) {
        match encoding {
            Encoding::Utf8 => {
                let mut buffer = [0; 4];
                let encoded = char::from_u32(codepoint)
                    .unwrap_or(char::REPLACEMENT_CHARACTER)
                    .encode_utf8(&mut buffer);
                self.push_slice(encoded.as_bytes(), 0, encoded.len() as u64 * 8);
            }
            Encoding::Utf16 => {
                let mut buffer = [0; 2];
                let units = char::from_u32(codepoint)
                    .unwrap_or(char::REPLACEMENT_CHARACTER)
                    .encode_utf16(&mut buffer);
                for unit in units {
                    self.push_int(&BigInt::from(*unit), 16, endianness);
                }
            }
            Encoding::Utf32 => self.push_int(&BigInt::from(codepoint), 32, endianness),
        }
    }

    /// The `size` bits at `offset` as an integer (see [`Bits::push_int`]).
    /// The bits must be in range.
    pub fn read_int(&self, offset: u64, size: u64, endianness: Endianness, signed: bool) -> BigInt {
        let mut value = BigInt::zero();
        // The position of the bit of weight 2^index.
        let position = |index: u64| match endianness {
            Endianness::Big => offset + size - 1 - index,
            Endianness::Little => {
                let whole = size / 8;
                let byte = index / 8;
                if byte < whole {
                    offset + byte * 8 + 7 - index % 8
                } else {
                    offset + whole * 8 + size % 8 - 1 - index % 8
                }
            }
        };
        for index in 0..size {
            if self.bit(position(index)) {
                value.set_bit(index, true);
            }
        }
        if signed && size > 0 && value.bit(size - 1) {
            value -= BigInt::one() << size;
        }
        value
    }

    /// The `size` bits at `offset` as a float, `None` if `size` is not 16,
    /// 32 or 64.
    pub fn read_float(&self, offset: u64, size: u64, endianness: Endianness) -> Option<f64> {
        let bits = self
            .read_int(offset, size, endianness, false)
            .to_u64()
            .unwrap_or(0);
        match size {
            16 => Some(f16_bits_to_f64(bits as u16)),
            32 => Some(f64::from(f32::from_bits(bits as u32))),
            64 => Some(f64::from_bits(bits)),
            _ => None,
        }
    }

    /// The codepoint in `encoding` starting at `offset` and its number of
    /// bits, `None` when no valid one does: Erlang's `utf8`, `utf16` and
    /// `utf32` segments (see `BitArrayOp::CodepointLength`). `offset` must be
    /// in range.
    pub fn read_codepoint(
        &self,
        offset: u64,
        encoding: Encoding,
        endianness: Endianness,
    ) -> Option<(u32, u64)> {
        let remaining = self.len() - offset;
        // Code unit `index` of `size` bits, if it is in the bit array.
        let unit = |index: u64, size: u64| {
            if (index + 1) * size > remaining {
                return None;
            }
            let value = self.read_int(offset + index * size, size, endianness, false);
            Some(value.to_u32().expect("a code unit of at most 32 bits"))
        };
        match encoding {
            Encoding::Utf8 => {
                let bytes = (0..4)
                    .map_while(|index| unit(index, 8).map(|byte| byte as u8))
                    .collect::<Vec<_>>();
                let (codepoint, length) = decode_utf8(&bytes)?;
                Some((codepoint, length as u64 * 8))
            }
            Encoding::Utf16 => match unit(0, 16)? {
                high @ 0xD800..=0xDBFF => match unit(1, 16)? {
                    low @ 0xDC00..=0xDFFF => {
                        Some(((((high & 0x3FF) << 10) | (low & 0x3FF)) + 0x10000, 32))
                    }
                    _ => None,
                },
                0xDC00..=0xDFFF => None,
                codepoint => Some((codepoint, 16)),
            },
            Encoding::Utf32 => {
                let codepoint = unit(0, 32)?;
                char::from_u32(codepoint).map(|_| (codepoint, 32))
            }
        }
    }

    /// Whether the `size` bits at `offset` are the first `size` bits of
    /// `expected`.
    pub fn matches(&self, offset: u64, expected: &[u8], size: u64) -> bool {
        (0..size).all(|index| self.bit(offset + index) == bit_at(expected, index))
    }
}

fn bit_at(bytes: &[u8], index: u64) -> bool {
    let byte = bytes.get((index / 8) as usize).copied().unwrap_or(0);
    byte & (0x80 >> (index % 8)) != 0
}

/// Bit `index` of the two's complement representation of `value`.
fn bigint_bit(value: &BigInt, index: u64) -> bool {
    value.bit(index)
}

/// The IEEE 754 half precision bits nearest to `value` (ties to even);
/// infinity when it is out of range.
pub fn f64_to_f16_bits(value: f64) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 48) & 0x8000) as u16;
    let exponent = ((bits >> 52) & 0x7FF) as i64;
    let mantissa = bits & ((1 << 52) - 1);
    if exponent == 0x7FF {
        let nan = if mantissa != 0 { 0x200 } else { 0 };
        return sign | 0x7C00 | nan;
    }
    // The biased half precision exponent.
    let half_exponent = exponent - 1023 + 15;
    if half_exponent >= 31 {
        return sign | 0x7C00;
    }
    let (significand, shift, base) = if half_exponent <= 0 {
        // Subnormal (or zero): no implicit bit in the result.
        if exponent == 0 {
            return sign;
        }
        let shift = 42 + (1 - half_exponent) as u64;
        if shift > 63 {
            return sign;
        }
        (mantissa | (1 << 52), shift, 0u64)
    } else {
        (mantissa, 42, (half_exponent as u64) << 10)
    };
    let mut half = significand >> shift;
    let rest = significand & ((1 << shift) - 1);
    let halfway = 1 << (shift - 1);
    if rest > halfway || (rest == halfway && half & 1 == 1) {
        half += 1;
    }
    // Rounding up can carry into the exponent, up to infinity.
    let result = base + half;
    if result >= 0x7C00 {
        sign | 0x7C00
    } else {
        sign | result as u16
    }
}

pub fn f16_bits_to_f64(bits: u16) -> f64 {
    let sign = if bits & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exponent = i32::from((bits >> 10) & 0x1F);
    let mantissa = f64::from(bits & 0x3FF);
    let magnitude = match exponent {
        0 => mantissa * 2f64.powi(-24),
        31 if mantissa == 0.0 => f64::INFINITY,
        31 => f64::NAN,
        _ => (1024.0 + mantissa) * 2f64.powi(exponent - 25),
    };
    sign * magnitude
}

/// Decodes the UTF-8 code point at the start of `bytes`: its value and
/// length, `None` when it is not valid UTF-8 (overlong, a surrogate, above
/// U+10FFFF or truncated).
pub fn decode_utf8(bytes: &[u8]) -> Option<(u32, usize)> {
    let first = *bytes.first()?;
    let length = match first {
        0x00..=0x7F => 1,
        0xC2..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF4 => 4,
        _ => return None,
    };
    let text = std::str::from_utf8(bytes.get(..length)?).ok()?;
    let char = text.chars().next()?;
    Some((u32::from(char), length))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f16_round_trips() {
        for (value, bits) in [
            (0.0, 0x0000),
            (1.0, 0x3C00),
            (-1.0, 0xBC00),
            (1.234375, 0x3CF0),
            (-65_504.0, 0xFBFF),
            (65_520.0, 0x7C00),
            (100_000.0, 0x7C00),
            (1.5, 0x3E00),
            (1.0e-8, 0x0000),
            (5.960464477539063e-8, 0x0001),
        ] {
            assert_eq!(f64_to_f16_bits(value), bits, "{value}");
        }
        assert_eq!(f64_to_f16_bits(0.1), 0x2E66);
        assert_eq!(f16_bits_to_f64(0x0001), 5.960464477539063e-8);
        assert_eq!(f16_bits_to_f64(0x3CF0), 1.234375);
        assert!(f16_bits_to_f64(0x7C00).is_infinite());
    }

    /// Checked against `erl`. The C runtime's `decode_codepoint` was checked
    /// against Erlang on all 1 to 4 byte inputs made of edge case bytes,
    /// byte aligned and not.
    #[test]
    fn codepoints() {
        use Encoding::{Utf8, Utf16, Utf32};
        use Endianness::{Big, Little};
        let cases: &[(Encoding, Endianness, &[u8], Option<(u32, u64)>)] = &[
            (Utf8, Big, &[0x41, 0x00], Some((0x41, 8))),
            (Utf8, Big, &[0xC2, 0x80], Some((0x80, 16))),
            (Utf8, Big, &[0xC0, 0x80], None),
            (Utf8, Big, &[0xC1, 0xBF], None),
            (Utf8, Big, &[0xE0, 0x80, 0x80], None),
            (Utf8, Big, &[0xE0, 0xA0, 0x80], Some((0x800, 24))),
            (Utf8, Big, &[0xED, 0x9F, 0xBF], Some((0xD7FF, 24))),
            (Utf8, Big, &[0xED, 0xA0, 0x80], None),
            (Utf8, Big, &[0xF0, 0x80, 0x80, 0x80], None),
            (Utf8, Big, &[0xF0, 0x90, 0x80, 0x80], Some((0x10000, 32))),
            (Utf8, Big, &[0xF4, 0x8F, 0xBF, 0xBF], Some((0x10FFFF, 32))),
            (Utf8, Big, &[0xF4, 0x90, 0x80, 0x80], None),
            (Utf8, Big, &[0xF5, 0x80, 0x80, 0x80], None),
            (Utf8, Big, &[0xE2, 0x82], None),
            (Utf8, Big, &[0x80], None),
            (
                Utf16,
                Little,
                &[0x3C, 0xD8, 0x0D, 0xDF],
                Some((127_757, 32)),
            ),
            (Utf16, Big, &[0xD8, 0x3C, 0xDF, 0x0D], Some((127_757, 32))),
            (Utf16, Little, &[0x3C, 0xD8], None),
            (Utf16, Little, &[0x0D, 0xDF], None),
            (Utf16, Little, &[0x3C, 0xD8, 0x41, 0x00], None),
            (Utf16, Little, &[0x41, 0x00], Some((0x41, 16))),
            (Utf16, Big, &[0xFF, 0xFF], Some((0xFFFF, 16))),
            (Utf32, Big, &[0x00, 0x10, 0xFF, 0xFF], Some((0x10FFFF, 32))),
            (Utf32, Big, &[0x00, 0x11, 0x00, 0x00], None),
            (Utf32, Big, &[0x00, 0x00, 0xD8, 0x00], None),
            (Utf32, Little, &[0x00, 0xE0, 0x00, 0x00], Some((0xE000, 32))),
            (Utf32, Big, &[0x00, 0x00, 0x01], None),
        ];
        for (encoding, endianness, bytes, expected) in cases {
            let bits = Bits::from_bytes(bytes, bytes.len() as u64 * 8);
            assert_eq!(
                bits.read_codepoint(0, *encoding, *endianness),
                *expected,
                "{encoding:?} {endianness:?} {bytes:x?}"
            );
            // Unaligned, followed by a few bits.
            let mut shifted = Bits::new();
            shifted.push_int(&BigInt::from(5), 3, Big);
            shifted.push_bits(&bits);
            shifted.push_int(&BigInt::from(0), 5, Big);
            assert_eq!(
                shifted.read_codepoint(3, *encoding, *endianness),
                *expected,
                "{encoding:?} {endianness:?} {bytes:x?} at 3"
            );
        }
    }

    #[test]
    fn ints() {
        let mut bits = Bits::new();
        bits.push_int(&BigInt::from(0x123), 12, Endianness::Little);
        assert_eq!(bits, Bits::from_bytes(&[0x23, 0x10], 12));
        assert_eq!(
            bits.read_int(0, 12, Endianness::Little, false),
            BigInt::from(0x123)
        );
        let mut bits = Bits::new();
        bits.push_int(&BigInt::from(-1), 100, Endianness::Big);
        assert_eq!(
            bits.read_int(0, 100, Endianness::Big, true),
            BigInt::from(-1)
        );
        assert_eq!(
            Bits::from_bytes(&[0xB6, 0xE3], 16).read_int(0, 12, Endianness::Little, false),
            BigInt::from(0xEB6)
        );
    }
}
