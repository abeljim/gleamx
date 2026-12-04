//! Interned strings: `String` and `StrtabString` (Builder.zig 863-937, 3272-3381, 10180-10233).
//!
//! Ported from the Zig compiler's `lib/std/zig/llvm/Builder.zig` (Zig 0.17.1),
//! https://codeberg.org/ziglang/zig, MIT licensed. See `UPSTREAM.md`.

use super::*;

/// `String`: an interned byte string, an index into `Builder.string_indices`
/// offset by `String::EMPTY`. Values below `EMPTY` are anonymous numbers.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(transparent)]
pub struct String(pub u32);

impl String {
    pub const NONE: String = String(0x7fff_ffff);
    pub const EMPTY: String = String(0x8000_0000);
}

crate::impl_extra_word_newtype!(String);
crate::impl_packed_newtype!(String => 32);

/// `StrtabString`: an interned string in the bitcode string table.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(transparent)]
pub struct StrtabString(pub u32);

impl StrtabString {
    pub const NONE: StrtabString = StrtabString(0x7fff_ffff);
    pub const EMPTY: StrtabString = StrtabString(0x8000_0000);
}

crate::impl_extra_word_newtype!(StrtabString);
crate::impl_packed_newtype!(StrtabString => 32);

/// The bytes of interned string `index` given its table's `indices` and
/// `bytes` (the body of `slice` for the three string tables), taking the
/// tables directly so interning code can borrow them next to the map.
fn interned_string_slice<'a>(indices: &[u32], bytes: &'a [u8], index: usize) -> &'a [u8] {
    let start = indices[index] as usize;
    let end = indices[index + 1] as usize;
    &bytes[start..end]
}

/// The hash used by the string tables' adapters (`Wyhash.hash(0, key)`
/// upstream; any deterministic hash works, see `crate::intern`).
fn interned_string_hash(key: &[u8]) -> u32 {
    crate::intern::hash_of(key) as u32
}

impl String {
    // zig: Builder.zig:868 isAnon
    pub fn is_anon(self) -> bool {
        assert!(self != String::NONE);
        self.to_index().is_none()
    }

    // zig: Builder.zig:873 slice
    pub fn slice(self, builder: &Builder) -> Option<&[u8]> {
        let index = self.to_index()?;
        Some(interned_string_slice(
            &builder.string_indices,
            &builder.string_bytes,
            index,
        ))
    }

    // zig: Builder.zig:885 format
    pub(crate) fn format<W: std::fmt::Write + ?Sized>(
        data: StringFormatData<'_>,
        w: &mut W,
    ) -> std::fmt::Result {
        assert!(data.string != String::NONE);
        let Some(string_slice) = data.string.slice(data.builder) else {
            return write_int(w, data.string.0);
        };
        let Some(quote_behavior) = data.quote_behavior else {
            return w.write_str(&std::string::String::from_utf8_lossy(string_slice));
        };
        Builder::print_escaped_string(string_slice, quote_behavior, w)
    }

    // zig: Builder.zig:893 fmt
    pub fn fmt(self, builder: &Builder) -> StringFormatData<'_> {
        StringFormatData {
            string: self,
            builder,
            quote_behavior: Some(QuoteBehavior::QuoteUnlessValidIdentifier),
        }
    }

    // zig: Builder.zig:901 fmtQ
    pub fn fmt_q(self, builder: &Builder) -> StringFormatData<'_> {
        StringFormatData {
            string: self,
            builder,
            quote_behavior: Some(QuoteBehavior::AlwaysQuote),
        }
    }

    // zig: Builder.zig:909 fmtRaw
    pub fn fmt_raw(self, builder: &Builder) -> StringFormatData<'_> {
        StringFormatData {
            string: self,
            builder,
            quote_behavior: None,
        }
    }

    // zig: Builder.zig:917 fromIndex
    pub(crate) fn from_index(index: Option<usize>) -> String {
        let Some(index) = index else {
            return String::NONE;
        };
        String(u32::try_from(index + String::EMPTY.0 as usize).unwrap())
    }

    // zig: Builder.zig:922 toIndex
    pub(crate) fn to_index(self) -> Option<usize> {
        self.0
            .checked_sub(String::EMPTY.0)
            .map(|index| index as usize)
    }
}

/// `String.FormatData`.
#[derive(Clone, Copy, Debug)]
pub struct StringFormatData<'a> {
    pub string: String,
    pub builder: &'a Builder,
    pub quote_behavior: Option<QuoteBehavior>,
}

impl std::fmt::Display for StringFormatData<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        String::format(*self, f)
    }
}

/// `String.Adapter`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct StringAdapter<'a> {
    pub builder: &'a Builder,
}

impl StringAdapter<'_> {
    // zig: Builder.zig:928 hash
    pub fn hash(&self, key: &[u8]) -> u32 {
        interned_string_hash(key)
    }

    // zig: Builder.zig:931 eql
    pub fn eql(&self, lhs_key: &[u8], _: (), rhs_index: usize) -> bool {
        lhs_key
            == String::from_index(Some(rhs_index))
                .slice(self.builder)
                .unwrap()
    }
}

impl StrtabString {
    // zig: Builder.zig:3277 isAnon
    pub fn is_anon(self) -> bool {
        assert!(self != StrtabString::NONE);
        self.to_index().is_none()
    }

    // zig: Builder.zig:3282 slice
    pub fn slice(self, builder: &Builder) -> Option<&[u8]> {
        let index = self.to_index()?;
        Some(interned_string_slice(
            &builder.strtab_string_indices,
            &builder.strtab_string_bytes,
            index,
        ))
    }

    // zig: Builder.zig:3294 format
    pub(crate) fn format<W: std::fmt::Write + ?Sized>(
        data: StrtabStringFormatData<'_>,
        w: &mut W,
    ) -> std::fmt::Result {
        assert!(data.string != StrtabString::NONE);
        let Some(string_slice) = data.string.slice(data.builder) else {
            return write_int(w, data.string.0);
        };
        let Some(quote_behavior) = data.quote_behavior else {
            return w.write_str(&std::string::String::from_utf8_lossy(string_slice));
        };
        Builder::print_escaped_string(string_slice, quote_behavior, w)
    }

    // zig: Builder.zig:3301 fmt
    pub fn fmt(
        self,
        builder: &Builder,
        quote_behavior: Option<QuoteBehavior>,
    ) -> StrtabStringFormatData<'_> {
        StrtabStringFormatData {
            string: self,
            builder,
            quote_behavior,
        }
    }

    // zig: Builder.zig:3313 fromIndex
    pub(crate) fn from_index(index: Option<usize>) -> StrtabString {
        let Some(index) = index else {
            return StrtabString::NONE;
        };
        StrtabString(u32::try_from(index + StrtabString::EMPTY.0 as usize).unwrap())
    }

    // zig: Builder.zig:3317 toIndex
    pub(crate) fn to_index(self) -> Option<usize> {
        self.0
            .checked_sub(StrtabString::EMPTY.0)
            .map(|index| index as usize)
    }
}

/// `StrtabString.FormatData`.
#[derive(Clone, Copy, Debug)]
pub struct StrtabStringFormatData<'a> {
    pub string: StrtabString,
    pub builder: &'a Builder,
    pub quote_behavior: Option<QuoteBehavior>,
}

impl std::fmt::Display for StrtabStringFormatData<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        StrtabString::format(*self, f)
    }
}

/// `StrtabString.Adapter`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct StrtabStringAdapter<'a> {
    pub builder: &'a Builder,
}

impl StrtabStringAdapter<'_> {
    // zig: Builder.zig:3323 hash
    pub fn hash(&self, key: &[u8]) -> u32 {
        interned_string_hash(key)
    }

    // zig: Builder.zig:3326 eql
    pub fn eql(&self, lhs_key: &[u8], _: (), rhs_index: usize) -> bool {
        lhs_key
            == StrtabString::from_index(Some(rhs_index))
                .slice(self.builder)
                .unwrap()
    }
}

impl Builder {
    // zig: Builder.zig:3332 strtabString
    pub fn strtab_string(&mut self, bytes: &[u8]) -> StrtabString {
        self.strtab_string_bytes.reserve(bytes.len());
        self.strtab_string_indices.reserve(1);
        self.strtab_string_map.ensure_unused_capacity(1);

        let indices = &self.strtab_string_indices;
        let string_bytes = &self.strtab_string_bytes;
        let gop = self
            .strtab_string_map
            .get_or_put_assume_capacity_adapted(interned_string_hash(bytes) as u64, |rhs_index| {
                bytes == interned_string_slice(indices, string_bytes, rhs_index)
            });
        if !gop.found_existing {
            self.strtab_string_bytes.extend_from_slice(bytes);
            self.strtab_string_indices
                .push(u32::try_from(self.strtab_string_bytes.len()).unwrap());
        }
        StrtabString::from_index(Some(gop.index))
    }

    // zig: Builder.zig:3345 strtabStringIfExists
    pub fn strtab_string_if_exists(&self, bytes: &[u8]) -> Option<StrtabString> {
        let adapter = StrtabStringAdapter { builder: self };
        Some(StrtabString::from_index(Some(
            self.strtab_string_map
                .get_index_adapted(adapter.hash(bytes) as u64, |rhs_index| {
                    adapter.eql(bytes, (), rhs_index)
                })?,
        )))
    }

    /// `strtabStringFmt`: `fmt_args` is the `format_args!` of Zig's
    /// `fmt_str`/`fmt_args` pair.
    // zig: Builder.zig:3351 strtabStringFmt
    pub fn strtab_string_fmt(&mut self, fmt_args: std::fmt::Arguments<'_>) -> StrtabString {
        self.strtab_string_map.ensure_unused_capacity(1);
        self.strtab_string_indices.reserve(1);
        self.strtab_string_fmt_assume_capacity(fmt_args)
    }

    // zig: Builder.zig:3358 strtabStringFmtAssumeCapacity
    pub fn strtab_string_fmt_assume_capacity(
        &mut self,
        fmt_args: std::fmt::Arguments<'_>,
    ) -> StrtabString {
        self.strtab_string_bytes
            .extend_from_slice(std::fmt::format(fmt_args).as_bytes());
        self.trailing_strtab_string_assume_capacity()
    }

    // zig: Builder.zig:3363 trailingStrtabString
    pub fn trailing_strtab_string(&mut self) -> StrtabString {
        self.strtab_string_indices.reserve(1);
        self.strtab_string_map.ensure_unused_capacity(1);
        self.trailing_strtab_string_assume_capacity()
    }

    // zig: Builder.zig:3369 trailingStrtabStringAssumeCapacity
    pub fn trailing_strtab_string_assume_capacity(&mut self) -> StrtabString {
        let start = *self.strtab_string_indices.last().unwrap() as usize;
        let indices = &self.strtab_string_indices;
        let string_bytes = &self.strtab_string_bytes;
        let bytes = &string_bytes[start..];
        let gop = self
            .strtab_string_map
            .get_or_put_assume_capacity_adapted(interned_string_hash(bytes) as u64, |rhs_index| {
                bytes == interned_string_slice(indices, string_bytes, rhs_index)
            });
        if gop.found_existing {
            self.strtab_string_bytes.truncate(start);
        } else {
            self.strtab_string_indices
                .push(u32::try_from(self.strtab_string_bytes.len()).unwrap());
        }
        StrtabString::from_index(Some(gop.index))
    }

    // zig: Builder.zig:10180 string
    pub fn string(&mut self, bytes: &[u8]) -> String {
        self.string_bytes.reserve(bytes.len());
        self.string_indices.reserve(1);
        self.string_map.ensure_unused_capacity(1);

        let indices = &self.string_indices;
        let string_bytes = &self.string_bytes;
        let gop = self
            .string_map
            .get_or_put_assume_capacity_adapted(interned_string_hash(bytes) as u64, |rhs_index| {
                bytes == interned_string_slice(indices, string_bytes, rhs_index)
            });
        if !gop.found_existing {
            self.string_bytes.extend_from_slice(bytes);
            self.string_indices
                .push(u32::try_from(self.string_bytes.len()).unwrap());
        }
        String::from_index(Some(gop.index))
    }

    /// `stringNull`: interns `bytes` including its NUL terminator.
    // zig: Builder.zig:10193 stringNull
    pub fn string_null(&mut self, bytes: &std::ffi::CStr) -> String {
        self.string(bytes.to_bytes_with_nul())
    }

    // zig: Builder.zig:10197 stringIfExists
    pub fn string_if_exists(&self, bytes: &[u8]) -> Option<String> {
        let adapter = StringAdapter { builder: self };
        Some(String::from_index(Some(
            self.string_map
                .get_index_adapted(adapter.hash(bytes) as u64, |rhs_index| {
                    adapter.eql(bytes, (), rhs_index)
                })?,
        )))
    }

    /// `fmt`: `fmt_args` is the `format_args!` of Zig's `fmt_str`/`fmt_args`
    /// pair.
    // zig: Builder.zig:10203 fmt
    pub fn fmt(&mut self, fmt_args: std::fmt::Arguments<'_>) -> String {
        self.string_map.ensure_unused_capacity(1);
        self.string_indices.reserve(1);
        self.fmt_assume_capacity(fmt_args)
    }

    // zig: Builder.zig:10210 fmtAssumeCapacity
    pub fn fmt_assume_capacity(&mut self, fmt_args: std::fmt::Arguments<'_>) -> String {
        self.string_bytes
            .extend_from_slice(std::fmt::format(fmt_args).as_bytes());
        self.trailing_string_assume_capacity()
    }

    // zig: Builder.zig:10215 trailingString
    pub fn trailing_string(&mut self) -> String {
        self.string_indices.reserve(1);
        self.string_map.ensure_unused_capacity(1);
        self.trailing_string_assume_capacity()
    }

    // zig: Builder.zig:10221 trailingStringAssumeCapacity
    pub fn trailing_string_assume_capacity(&mut self) -> String {
        let start = *self.string_indices.last().unwrap() as usize;
        let indices = &self.string_indices;
        let string_bytes = &self.string_bytes;
        let bytes = &string_bytes[start..];
        let gop = self
            .string_map
            .get_or_put_assume_capacity_adapted(interned_string_hash(bytes) as u64, |rhs_index| {
                bytes == interned_string_slice(indices, string_bytes, rhs_index)
            });
        if gop.found_existing {
            self.string_bytes.truncate(start);
        } else {
            self.string_indices
                .push(u32::try_from(self.string_bytes.len()).unwrap());
        }
        String::from_index(Some(gop.index))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn builder() -> Builder {
        let target = Target::x86_64_linux_gnu();
        Builder::init(Options {
            strip: true,
            name: b"",
            ..Options::new(&target)
        })
    }

    #[test]
    fn string_interning_dedups() {
        let mut b = builder();
        assert_eq!(b.string(b""), String::EMPTY);
        let foo = b.string(b"foo");
        let bar = b.string(b"bar");
        assert_ne!(foo, bar);
        assert_eq!(b.string(b"foo"), foo);
        assert_eq!(foo.slice(&b), Some(&b"foo"[..]));
        assert_eq!(b.string_if_exists(b"bar"), Some(bar));
        assert_eq!(b.string_if_exists(b"baz"), None);
        assert!(!foo.is_anon());
        assert!(String(3).is_anon());
        assert_eq!(String(3).slice(&b), None);
        assert_eq!(String::from_index(None), String::NONE);
        assert_eq!(String::EMPTY.to_index(), Some(0));
        assert_eq!(String::NONE.to_index(), None);
        let nul = b.string_null(c"foo");
        assert_eq!(nul.slice(&b), Some(&b"foo\0"[..]));
        assert_ne!(nul, foo);
    }

    #[test]
    fn string_fmt_and_trailing() {
        let mut b = builder();
        let foo = b.string(b"foo1");
        let len = b.string_bytes.len();
        assert_eq!(b.fmt(format_args!("foo{}", 1)), foo);
        assert_eq!(b.string_bytes.len(), len);
        let new = b.fmt(format_args!("x{}", 2));
        assert_eq!(new.slice(&b), Some(&b"x2"[..]));
        b.string_bytes.extend_from_slice(b"x2");
        assert_eq!(b.trailing_string(), new);
        assert_eq!(b.string_bytes.len(), len + 2);
    }

    #[test]
    fn strtab_string_interning_dedups() {
        let mut b = builder();
        assert_eq!(b.strtab_string(b""), StrtabString::EMPTY);
        let foo = b.strtab_string(b"foo");
        assert_eq!(b.strtab_string(b"foo"), foo);
        assert_eq!(foo.slice(&b), Some(&b"foo"[..]));
        assert_eq!(b.strtab_string_if_exists(b"foo"), Some(foo));
        assert_eq!(b.strtab_string_if_exists(b"nope"), None);
        assert_eq!(b.strtab_string_fmt(format_args!("fo{}", 'o')), foo);
        let other = b.strtab_string_fmt(format_args!("{}", 42));
        assert_eq!(other.slice(&b), Some(&b"42"[..]));
        assert!(StrtabString(0).is_anon());
        assert_eq!(StrtabString::from_index(Some(1)), StrtabString(0x8000_0001));
    }

    #[test]
    fn string_formatting() {
        let mut b = builder();
        let foo = b.string(b"foo");
        assert_eq!(foo.fmt_raw(&b).to_string(), "foo");
        assert_eq!(String(7).fmt(&b).to_string(), "7");
        let s = b.strtab_string(b"bar");
        assert_eq!(s.fmt(&b, None).to_string(), "bar");
    }
}
