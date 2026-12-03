//! Rust models of Zig `packed struct` layouts and exhaustive `enum(uN)`s.
//!
//! Rust-only helper for the port of the Zig compiler's
//! `lib/std/zig/llvm/Builder.zig` (Zig 0.17.1), https://codeberg.org/ziglang/zig,
//! MIT licensed. See `UPSTREAM.md`.
//!
//! A Zig `packed struct` stores its fields back to back, the first field in the
//! least significant bits of its backing integer. [`packed_struct!`] declares a
//! plain Rust struct plus `to_bits`/`from_bits` implementing exactly that layout
//! (Zig's `@bitCast` between the struct and its backing integer).
//! [`zig_enum!`] declares a fieldless `#[repr(uN)]` enum with `from_raw`
//! (`@enumFromInt`), `name` (`@tagName`), `ALL` (declaration order) and `BITS`
//! (`@bitSizeOf`).

/// A value that can be a field of a Zig `packed struct`: anything with a
/// fixed bit width that converts to and from its backing integer
/// (`@bitSizeOf`, `@bitCast`, `@backingInt`, `@intFromBool`).
///
/// This is also `bitcode_writer.zig`'s `BufType`/`bufValue`: the bit writer
/// takes `u64` values and record fields convert with [`PackedField::to_packed`]
/// (zero-extension to `u64` matches Zig's widening to `BufType`).
// zig: bitcode_writer.zig:406 BufType
// zig: bitcode_writer.zig:423 bufValue
pub trait PackedField: Copy {
    /// `@bitSizeOf(Self)`.
    const BITS: u32;
    /// The backing integer, zero-extended.
    fn to_packed(self) -> u64;
    /// The inverse of [`PackedField::to_packed`]. `bits` has no bits set above
    /// [`PackedField::BITS`].
    fn from_packed(bits: u64) -> Self;
}

impl PackedField for bool {
    const BITS: u32 = 1;
    fn to_packed(self) -> u64 {
        self as u64
    }
    fn from_packed(bits: u64) -> Self {
        bits & 1 != 0
    }
}

macro_rules! packed_field_int {
    ($($t:ty),*) => {$(
        impl PackedField for $t {
            const BITS: u32 = <$t>::BITS;
            fn to_packed(self) -> u64 {
                self as u64
            }
            fn from_packed(bits: u64) -> Self {
                bits as $t
            }
        }
    )*};
}
packed_field_int!(u8, u16, u32, u64);

/// Mask with the low `width` bits set.
pub const fn mask(width: u32) -> u64 {
    if width >= 64 {
        u64::MAX
    } else {
        (1u64 << width) - 1
    }
}

/// Implements [`PackedField`] for `#[repr(transparent)]` index newtypes
/// (`struct Type(pub u32)`), given the Zig backing width.
#[macro_export]
macro_rules! impl_packed_newtype {
    ($($t:ty => $bits:expr),* $(,)?) => {$(
        impl $crate::packed::PackedField for $t {
            const BITS: u32 = $bits;
            fn to_packed(self) -> u64 {
                self.0 as u64
            }
            fn from_packed(bits: u64) -> Self {
                Self(bits as _)
            }
        }
    )*};
}

/// Declares a Zig `packed struct` as a Rust struct with `to_bits`/`from_bits`.
///
/// Field widths default to `<FieldType as PackedField>::BITS`; odd-width Zig
/// integers (`u5`, `u29`) give their width explicitly with `=> N`:
///
/// ```ignore
/// packed_struct! {
///     pub struct Item: u32 {
///         pub tag: Tag,
///         pub data: u32 => 28,
///     }
/// }
/// ```
///
/// `to_bits` asserts every field fits its width, as Zig's types guarantee.
#[macro_export]
macro_rules! packed_struct {
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident : $backing:ty {
            $(
                $(#[$fmeta:meta])*
                $fvis:vis $field:ident : $fty:ty $(=> $fbits:expr)?
            ),* $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        $vis struct $name {
            $(
                $(#[$fmeta])*
                $fvis $field: $fty,
            )*
        }

        impl $name {
            /// `@bitSizeOf` of this packed struct.
            pub const BITS: u32 = 0 $(+ $crate::packed_struct!(@bits $fty $(, $fbits)?))*;

            /// `@bitCast` to the backing integer: the first field occupies the least
            /// significant bits.
            pub fn to_bits(self) -> $backing {
                let mut bits: u64 = 0;
                let mut offset: u32 = 0;
                $(
                    let width: u32 = $crate::packed_struct!(@bits $fty $(, $fbits)?);
                    let value = $crate::packed::PackedField::to_packed(self.$field);
                    assert!(
                        value & !$crate::packed::mask(width) == 0,
                        concat!("packed field `", stringify!($name), ".", stringify!($field), "` out of range"),
                    );
                    if width > 0 {
                        bits |= value << offset;
                    }
                    offset += width;
                )*
                let _ = offset;
                bits as $backing
            }

            /// `@bitCast` from the backing integer.
            pub fn from_bits(bits: $backing) -> Self {
                let bits = bits as u64;
                let mut offset: u32 = 0;
                $(
                    let width: u32 = $crate::packed_struct!(@bits $fty $(, $fbits)?);
                    let $field = <$fty as $crate::packed::PackedField>::from_packed(
                        if width == 0 { 0 } else { (bits >> offset) & $crate::packed::mask(width) },
                    );
                    offset += width;
                )*
                let _ = offset;
                Self { $($field),* }
            }
        }

        const _: () = assert!($name::BITS <= <$backing>::BITS);

        impl $crate::packed::PackedField for $name {
            const BITS: u32 = $name::BITS;
            fn to_packed(self) -> u64 {
                self.to_bits() as u64
            }
            fn from_packed(bits: u64) -> Self {
                Self::from_bits(bits as $backing)
            }
        }
    };
    (@bits $fty:ty) => { <$fty as $crate::packed::PackedField>::BITS };
    (@bits $fty:ty, $bits:expr) => { $bits };
}

/// Declares an exhaustive Zig `enum(uN)` as a fieldless Rust enum.
///
/// Every variant gives its integer value and its exact Zig tag text:
///
/// ```ignore
/// zig_enum! {
///     pub enum Linkage: u8, bits = 4 {
///         Private = 9 => "private",
///         Internal = 3 => "internal",
///     }
/// }
/// ```
///
/// Generates `BITS`, `ALL` (declaration order), `from_raw` (`@enumFromInt`,
/// panics on a value with no tag), `name` (`@tagName`) and a [`PackedField`]
/// impl.
#[macro_export]
macro_rules! zig_enum {
    (
        $(#[$meta:meta])*
        $vis:vis enum $name:ident : $repr:ty, bits = $bits:literal {
            $(
                $(#[$vmeta:meta])*
                $variant:ident = $value:expr => $zig:literal
            ),* $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
        #[repr($repr)]
        $vis enum $name {
            $(
                $(#[$vmeta])*
                $variant = $value,
            )*
        }

        // Every Zig enum gets the same helpers, like a derive; a crate-private
        // enum need not use all of them.
        #[allow(dead_code)]
        impl $name {
            /// `@bitSizeOf` of the Zig enum.
            pub const BITS: u32 = $bits;

            /// Every tag in declaration order.
            pub const ALL: &'static [Self] = &[$(Self::$variant),*];

            /// `@enumFromInt`.
            pub fn from_raw(raw: $repr) -> Self {
                $(
                    if raw == ($value) {
                        return Self::$variant;
                    }
                )*
                panic!(concat!("invalid ", stringify!($name), " value {}"), raw)
            }

            /// `@tagName`: the exact Zig tag text.
            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $zig,)*
                }
            }
        }

        const _: () = assert!($bits <= <$repr>::BITS);

        impl $crate::packed::PackedField for $name {
            const BITS: u32 = $bits;
            fn to_packed(self) -> u64 {
                self as $repr as u64
            }
            fn from_packed(bits: u64) -> Self {
                Self::from_raw(bits as $repr)
            }
        }
    };
}

#[cfg(test)]
mod tests {

    crate::zig_enum! {
        enum Color: u8, bits = 2 {
            Red = 0 => "red",
            Green = 2 => "green",
            TailCall = 3 => "tail call",
        }
    }

    crate::packed_struct! {
        struct Sample: u16 {
            flag: bool,
            color: Color,
            small: u8 => 5,
            byte: u8,
        }
    }

    #[test]
    fn packed_layout_is_lsb_first() {
        let sample = Sample {
            flag: true,
            color: Color::TailCall,
            small: 0b10101,
            byte: 0x00,
        };
        assert_eq!(Sample::BITS, 16);
        assert_eq!(sample.to_bits(), 0b1010_1111);
        assert_eq!(Sample::from_bits(0b1010_1111), sample);
        let sample = Sample {
            flag: false,
            color: Color::Red,
            small: 0,
            byte: 0xff,
        };
        assert_eq!(sample.to_bits(), 0xff00);
    }

    #[test]
    #[should_panic]
    fn packed_field_out_of_range_panics() {
        let _ = Sample {
            flag: false,
            color: Color::Red,
            small: 0b100000,
            byte: 0,
        }
        .to_bits();
    }

    #[test]
    fn zig_enum_helpers() {
        assert_eq!(Color::ALL, &[Color::Red, Color::Green, Color::TailCall]);
        assert_eq!(Color::from_raw(2), Color::Green);
        assert_eq!(Color::TailCall.name(), "tail call");
        assert_eq!(Color::BITS, 2);
    }

    #[test]
    #[should_panic]
    fn zig_enum_from_raw_rejects_gaps() {
        let _ = Color::from_raw(1);
    }
}
