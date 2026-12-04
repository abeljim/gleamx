//! LLVM bitstream writer: bits, VBRs, blocks, abbreviations and records.
//!
//! Ported from the Zig compiler's `lib/std/zig/llvm/bitcode_writer.zig` (Zig 0.17.1),
//! https://codeberg.org/ziglang/zig, MIT licensed. See `UPSTREAM.md`.
//!
//! Zig's writer is comptime-generic; the Rust design maps it as follows:
//!
//! - `BitcodeWriter(types)`: [`BitcodeWriter`], whose `fixed_runtime` widths
//!   are looked up in a table keyed by [`WidthType`] (upstream instantiates
//!   the writer with `&.{ Type, FunctionAttributes }`).
//! - A block type (`id` + `abbrevs`): a type implementing [`Block`]; its
//!   abbreviations implement [`BlockAbbrev`] for that block, which carries the
//!   abbreviation id (`abbrevId` = position + 4) as a constant, so writing an
//!   abbreviation that is not in the block is a compile error, as in Zig.
//! - An abbreviation record struct (`ops` + fields): a type implementing
//!   [`Abbrev`], which exposes its fields in declaration order as
//!   [`AbbrevField`]s. Fields are matched to the non-literal ops in order.
//! - The `adapter` passed to `writeAbbrevAdapted`, whose `get(param)` maps
//!   builder index types to the integers written: an [`Adapter`]. Each field
//!   type knows which adapter method applies to it ([`AbbrevValue`]); the
//!   default adapter methods are the identity (`@backingInt`/`@bitCast`), which
//!   is what `writeAbbrev` uses.

use std::marker::PhantomData;

use crate::builder::{
    Constant, FunctionAttributes, Metadata, MetadataOptional, MetadataString,
    MetadataStringOptional, Type, Value,
};

/// The types whose width is only known at runtime, keying
/// [`BitcodeWriter::widths`]. Upstream's `toBitcode` instantiates
/// `BitcodeWriter(&.{ Type, FunctionAttributes })`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WidthType {
    /// `Builder.Type`.
    Type,
    /// `Builder.FunctionAttributes`.
    FunctionAttributes,
}

/// A value of a [`WidthType`], which [`BitcodeWriter::ids`] can renumber
/// (Zig's `id` compares `@TypeOf(value)` with each of `types`).
pub trait WidthValue: Copy {
    const WIDTH_TYPE: WidthType;
    fn from_backing_int(value: u32) -> Self;
    fn backing_int(self) -> u32;
}

impl WidthValue for Type {
    const WIDTH_TYPE: WidthType = WidthType::Type;
    fn from_backing_int(value: u32) -> Self {
        Type(value)
    }
    fn backing_int(self) -> u32 {
        self.0
    }
}

impl WidthValue for FunctionAttributes {
    const WIDTH_TYPE: WidthType = WidthType::FunctionAttributes;
    fn from_backing_int(value: u32) -> Self {
        FunctionAttributes(value)
    }
    fn backing_int(self) -> u32 {
        self.0
    }
}

impl WidthType {
    /// Number of runtime width types (`types.len`).
    pub const COUNT: usize = 2;

    /// Position in the type list (`std.mem.findScalar(type, types, Type)`).
    pub const fn index(self) -> usize {
        match self {
            WidthType::Type => 0,
            WidthType::FunctionAttributes => 1,
        }
    }
}

/// One operand of an abbreviation definition. The comments give the LLVM
/// encoding (`3, 1` is an array whose element op is `1`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
// zig: bitcode_writer.zig:3 AbbrevOp
pub enum AbbrevOp {
    /// 0
    Literal(u32),
    /// 1
    Fixed(u16),
    /// 1
    FixedRuntime(WidthType),
    /// 2
    Vbr(u16),
    /// 4
    Char6,
    /// 5
    Blob,
    /// 3, 1
    ArrayFixed(u16),
    /// 3, 1
    ArrayFixedRuntime(WidthType),
    /// 3, 2
    ArrayVbr(u16),
    /// 3, 4
    ArrayChar6,
}

/// `Error = error{OutOfMemory}`. The port is infallible on allocation, so this
/// type is uninhabited and kept only for parity with upstream.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
// zig: bitcode_writer.zig:16 Error
pub enum Error {}

/// `BitcodeWriter(types)`: accumulates a bitstream as little-endian 32-bit
/// words.
#[derive(Clone, PartialEq, Eq, Debug)]
// zig: bitcode_writer.zig:18 BitcodeWriter
pub struct BitcodeWriter {
    pub buffer: Vec<u32>,
    pub bit_buffer: u32,
    /// `u5`.
    pub bit_count: u8,
    pub widths: [u16; WidthType::COUNT],
    /// gleamx fix: `ids[i]`, unless empty, renumbers the values of
    /// `types[i]`: abbreviated records write `v` as `ids[i][@backingInt(v)]`
    /// (see `id`). `Builder.toBitcode` renumbers its types so that the
    /// TYPE block can define each type before its first use.
    // zig: reference/bitcode_writer.zig:55 BitcodeWriter (gleamx fix)
    pub ids: [Vec<u32>; WidthType::COUNT],
}

impl BitcodeWriter {
    /// gleamx fix: `value` as it is written: renumbered by `ids` if it is
    /// one of `types` (see `ids`), unchanged otherwise. Only [`WidthValue`]s
    /// can be renumbered, so other values need no call.
    // zig: reference/bitcode_writer.zig:59 id (gleamx fix)
    pub fn id<T: WidthValue>(&self, value: T) -> T {
        let ids = &self.ids[T::WIDTH_TYPE.index()];
        if ids.is_empty() {
            return value;
        }
        T::from_backing_int(ids[value.backing_int() as usize])
    }

    /// `getTypeWidth`.
    // zig: bitcode_writer.zig:28 getTypeWidth
    pub fn get_type_width(&self, ty: WidthType) -> u16 {
        self.widths[ty.index()]
    }

    /// `init`.
    // zig: bitcode_writer.zig:32 init
    pub fn init(widths: [u16; WidthType::COUNT]) -> Self {
        Self {
            buffer: Vec::new(),
            bit_buffer: 0,
            bit_count: 0,
            widths,
            // gleamx fix: Zig default `@splat(&.{})`.
            ids: Default::default(),
        }
    }

    /// `deinit`.
    // zig: bitcode_writer.zig:39 deinit
    pub fn deinit(self) {}

    /// `toOwnedSlice`. The words are already little-endian values
    /// (`std.mem.nativeToLittle` is applied when bytes are produced).
    // zig: bitcode_writer.zig:43 toOwnedSlice
    pub fn to_owned_slice(&mut self) -> Vec<u32> {
        assert!(self.bit_count == 0);
        std::mem::take(&mut self.buffer)
    }

    /// `length`: the number of complete words written.
    // zig: bitcode_writer.zig:48 length
    pub fn length(&self) -> usize {
        assert!(self.bit_count == 0);
        self.buffer.len()
    }

    /// `writeBits`: appends the low `bits` bits of `value`.
    ///
    /// Like upstream, bits of `value` above `bits` are not masked off; they
    /// spill into the bit buffer. Callers never pass such values.
    // zig: bitcode_writer.zig:53 writeBits
    #[inline]
    pub fn write_bits(&mut self, value: u64, bits: u16) {
        if bits == 0 {
            return;
        }
        // Fast path: the bits fit in the bit buffer without completing a
        // word. This is what upstream's body does in that case (with an
        // empty buffer, `bit_buffer` is 0, so `|=` is its assignment).
        if (self.bit_count as u16) + bits < 32 {
            self.bit_buffer |= (value as u32) << self.bit_count;
            self.bit_count += bits as u8;
            return;
        }
        self.write_bits_slow(value, bits);
    }

    /// The rest of `writeBits`, for writes that complete at least one word.
    #[inline(never)]
    fn write_bits_slow(&mut self, value: u64, bits: u16) {
        let mut in_buffer = value;
        let mut in_bits = bits;

        // Store input bits in buffer if they fit otherwise store as many as possible and flush
        if self.bit_count > 0 {
            let bits_remaining = 31 - self.bit_count as u16 + 1;
            let n = bits_remaining.min(in_bits) as u8;
            let v = (in_buffer as u32) << self.bit_count;
            self.bit_buffer |= v;
            in_buffer >>= n;

            self.bit_count = (self.bit_count + n) & 31;
            in_bits -= n as u16;

            if self.bit_count != 0 {
                return;
            }
            self.append(self.bit_buffer);
            self.bit_buffer = 0;
        }

        // Write 32-bit chunks of input bits
        while in_bits >= 32 {
            self.append(in_buffer as u32);

            in_buffer >>= 31;
            in_buffer >>= 1;
            in_bits -= 32;
        }

        // Store remaining input bits in buffer
        if in_bits > 0 {
            self.bit_count = in_bits as u8;
            self.bit_buffer = in_buffer as u32;
        }
    }

    /// `writeVbr`: variable bit rate encoding in chunks of `vbr_bits` bits,
    /// the top bit of each chunk flagging a continuation.
    // zig: bitcode_writer.zig:91 writeVbr
    #[inline]
    pub fn write_vbr(&mut self, value: u64, vbr_bits: u16) {
        assert!(vbr_bits > 1);

        let mut in_buffer = value;

        let continue_bit = 1u64 << (vbr_bits - 1);
        let mask = continue_bit - 1;

        // If input is larger than one VBR block can store
        // then store vbr_bits - 1 bits and a continue bit
        while in_buffer > mask {
            self.write_bits((in_buffer & mask) | continue_bit, vbr_bits);
            in_buffer >>= vbr_bits - 1;
        }

        // Store remaining bits
        self.write_bits(in_buffer, vbr_bits);
    }

    /// `bitsVbr`: the number of bits [`BitcodeWriter::write_vbr`] writes for
    /// `value`.
    // zig: bitcode_writer.zig:113 bitsVbr
    pub fn bits_vbr(value: u64, vbr_bits: u16) -> u16 {
        assert!(vbr_bits > 1);

        let mut bits: u16 = 0;

        let mut in_buffer = value;

        let continue_bit = 1u64 << (vbr_bits - 1);
        let mask = continue_bit - 1;

        // If input is larger than one VBR block can store
        // then store vbr_bits - 1 bits and a continue bit
        while in_buffer > mask {
            bits += vbr_bits;
            in_buffer >>= vbr_bits - 1;
        }

        // Store remaining bits
        bits += vbr_bits;
        bits
    }

    /// `write6BitChar`.
    // zig: bitcode_writer.zig:138 write6BitChar
    pub fn write_6bit_char(&mut self, c: u8) {
        self.write_bits(char_to_6bit(c) as u64, 6);
    }

    /// `writeBlob`: aligns to 32 bits, then writes the bytes padded with zeros
    /// to a whole number of words.
    // zig: bitcode_writer.zig:142 writeBlob
    pub fn write_blob(&mut self, blob: &[u8]) {
        let blob_word_size = blob.len().next_multiple_of(4);
        self.ensure_unused_capacity(blob_word_size + 1);
        self.align_to_32();

        for chunk in blob.chunks(4) {
            let mut word = [0u8; 4];
            word[..chunk.len()].copy_from_slice(chunk);
            self.buffer.push(u32::from_le_bytes(word));
        }
    }

    /// `alignTo32`: flushes a partial word, padding with zero bits.
    // zig: bitcode_writer.zig:153 alignTo32
    pub fn align_to_32(&mut self) {
        if self.bit_count == 0 {
            return;
        }

        self.append(self.bit_buffer);
        self.bit_buffer = 0;
        self.bit_count = 0;
    }

    /// `buffer.append(word)`.
    fn append(&mut self, word: u32) {
        self.ensure_unused_capacity(1);
        self.buffer.push(word);
    }

    /// `buffer.ensureUnusedCapacity(additional)` with `std.ArrayList`'s
    /// growth (`growCapacity`: add half the capacity plus a cache line of
    /// items until it fits) instead of `Vec`'s doubling, so the buffer's
    /// capacity, and the peak memory, follow upstream's.
    fn ensure_unused_capacity(&mut self, additional: usize) {
        /// `init_capacity`: `@max(1, std.atomic.cache_line / @sizeOf(u32))`.
        const INIT_CAPACITY: usize = 64 / std::mem::size_of::<u32>();
        let minimum = self.buffer.len() + additional;
        let mut capacity = self.buffer.capacity();
        if capacity >= minimum {
            return;
        }
        while capacity < minimum {
            capacity = capacity.saturating_add(capacity / 2 + INIT_CAPACITY);
        }
        self.buffer.reserve_exact(capacity - self.buffer.len());
    }

    /// `enterTopBlock`.
    // zig: bitcode_writer.zig:161 enterTopBlock
    pub fn enter_top_block<SubBlock: Block>(&mut self) -> BlockWriter<'_, SubBlock> {
        BlockWriter::init(self, 2, true)
    }

    /// The words as little-endian bytes (what the Zig caller gets by viewing the
    /// `[]u32` produced on a little-endian host as bytes).
    pub fn to_le_bytes(words: &[u32]) -> Vec<u8> {
        words.iter().flat_map(|word| word.to_le_bytes()).collect()
    }
}

/// A block type: `pub const id` plus `pub const abbrevs`. Use [`crate::block!`]
/// to implement it together with [`BlockAbbrev`] for each abbreviation.
pub trait Block {
    /// `Block.id` as its backing integer.
    const ID: u32;
    /// `Block.abbrevs`, as each abbreviation's `ops`. Empty when the Zig block
    /// declares no `abbrevs`.
    const ABBREVS: &'static [&'static [AbbrevOp]];
}

/// `std.math.log2_int_ceil(u6, x)` for `x >= 1`.
pub const fn log2_int_ceil(x: usize) -> u8 {
    assert!(x >= 1);
    if x == 1 {
        0
    } else {
        (usize::BITS - (x - 1).leading_zeros()) as u8
    }
}

/// `abbrev_len`: the minimum abbrev id width for a block with `num_abbrevs`
/// abbreviations (ids 0-3 are reserved).
pub const fn abbrev_len(num_abbrevs: usize) -> u8 {
    log2_int_ceil(4 + num_abbrevs)
}

/// An abbreviation record: its `ops` and its fields in declaration order.
/// Use [`crate::abbrev!`] to declare one.
pub trait Abbrev {
    /// `Abbrev.ops`.
    const OPS: &'static [AbbrevOp];
    /// The number of fields (`field_names.len`).
    const FIELD_COUNT: usize;
    /// Zig's `inline for` over the fields: calls `visitor` with each field in
    /// declaration order.
    fn visit_fields<V: AbbrevFieldVisitor>(&self, visitor: &mut V);
}

/// The body of an `inline for` over an abbreviation's fields (see
/// [`Abbrev::visit_fields`]); generic over the field type, like the Zig
/// loop body is instantiated per field.
pub trait AbbrevFieldVisitor {
    fn visit<F: AbbrevField>(&mut self, field: &F);
}

/// An abbreviation that belongs to block `B`.
pub trait BlockAbbrev<B: Block>: Abbrev {
    /// `abbrevId`: the position in `B.abbrevs` plus 4.
    const ABBREV_ID: u32;
}

/// The adapter passed to `writeAbbrevAdapted`. `get(param)` dispatches on the
/// parameter's type; each method here is one arm. The defaults are the identity
/// (the parameter's backing integer), which is what `writeAbbrev` uses and what
/// an adapter gets for types it does not handle.
pub trait Adapter {
    /// No upstream adapter adapts types; the writer renumbers them (a gleamx
    /// fix, see [`BitcodeWriter::id`]) through [`WriterIdAdapter`].
    fn type_(&self, ty: Type) -> u32 {
        ty.0
    }
    fn constant(&self, constant: Constant) -> u32 {
        constant.0
    }
    fn value(&self, value: Value) -> u32 {
        value.0
    }
    fn metadata(&self, metadata: Metadata) -> u32 {
        metadata.to_bits()
    }
    fn metadata_optional(&self, metadata: MetadataOptional) -> u32 {
        metadata.to_bits()
    }
    fn metadata_string(&self, metadata: MetadataString) -> u32 {
        metadata.0
    }
    fn metadata_string_optional(&self, metadata: MetadataStringOptional) -> u32 {
        metadata.0
    }
    fn function_attributes(&self, function_attributes: FunctionAttributes) -> u32 {
        function_attributes.0
    }
}

/// The identity adapter used by `writeAbbrev`.
#[derive(Clone, Copy, Debug, Default)]
pub struct IdentityAdapter;

impl Adapter for IdentityAdapter {}

/// gleamx fix: `writeAbbrevAdapted` writes `self.bitcode.id(adapter.get(param))`:
/// `adapter`, then the writer's renumbering ([`BitcodeWriter::id`]). Zig's `id`
/// renumbers by the type of the adapted value; only `Type`s are ever
/// renumbered (`toBitcode` leaves the `FunctionAttributes` ids empty, and the
/// function block's adapter turns them into `u32`s anyway), and no adapter
/// changes a `Type`, so this renumbers exactly the `Type` fields.
struct WriterIdAdapter<'a, Ad: ?Sized> {
    adapter: &'a Ad,
    bitcode: &'a BitcodeWriter,
}

impl<Ad: Adapter + ?Sized> Adapter for WriterIdAdapter<'_, Ad> {
    fn type_(&self, ty: Type) -> u32 {
        self.bitcode.id(Type(self.adapter.type_(ty))).0
    }
    fn constant(&self, constant: Constant) -> u32 {
        self.adapter.constant(constant)
    }
    fn value(&self, value: Value) -> u32 {
        self.adapter.value(value)
    }
    fn metadata(&self, metadata: Metadata) -> u32 {
        self.adapter.metadata(metadata)
    }
    fn metadata_optional(&self, metadata: MetadataOptional) -> u32 {
        self.adapter.metadata_optional(metadata)
    }
    fn metadata_string(&self, metadata: MetadataString) -> u32 {
        self.adapter.metadata_string(metadata)
    }
    fn metadata_string_optional(&self, metadata: MetadataStringOptional) -> u32 {
        self.adapter.metadata_string_optional(metadata)
    }
    fn function_attributes(&self, function_attributes: FunctionAttributes) -> u32 {
        self.adapter.function_attributes(function_attributes)
    }
}

/// A scalar record field or array element: `bufValue(adapter.get(param))`.
pub trait AbbrevValue: Copy {
    /// The integer written for this value.
    fn adapt<Ad: Adapter + ?Sized>(self, adapter: &Ad) -> u64;
    /// `slice` viewed as bytes, for a `blob` op. Only `u8` has a byte view.
    fn slice_as_bytes(slice: &[Self]) -> Option<&[u8]> {
        let _ = slice;
        None
    }
}

impl AbbrevValue for u8 {
    fn adapt<Ad: Adapter + ?Sized>(self, _: &Ad) -> u64 {
        self as u64
    }
    fn slice_as_bytes(slice: &[Self]) -> Option<&[u8]> {
        Some(slice)
    }
}

/// Implements [`AbbrevValue`] and [`AbbrevField`] for types that pass through
/// every adapter unchanged (`bufValue` of the value: its [`PackedField`]
/// backing integer).
#[macro_export]
macro_rules! impl_abbrev_value_identity {
    ($($t:ty),* $(,)?) => {$(
        impl $crate::bitcode_writer::AbbrevValue for $t {
            fn adapt<Ad: $crate::bitcode_writer::Adapter + ?Sized>(self, _: &Ad) -> u64 {
                $crate::packed::PackedField::to_packed(self)
            }
        }
        $crate::impl_abbrev_field_scalar!($t);
    )*};
}

/// Implements [`AbbrevField`] for a scalar type that implements
/// [`AbbrevValue`].
#[macro_export]
macro_rules! impl_abbrev_field_scalar {
    ($($t:ty),* $(,)?) => {$(
        impl $crate::bitcode_writer::AbbrevField for $t {
            fn scalar<Ad: $crate::bitcode_writer::Adapter + ?Sized>(&self, adapter: &Ad) -> u64 {
                $crate::bitcode_writer::AbbrevValue::adapt(*self, adapter)
            }
        }
    )*};
}

impl_abbrev_field_scalar!(u8);
impl_abbrev_value_identity!(bool, u16, u32, u64);

impl AbbrevValue for usize {
    fn adapt<Ad: Adapter + ?Sized>(self, _: &Ad) -> u64 {
        self as u64
    }
}
impl_abbrev_field_scalar!(usize);

macro_rules! impl_abbrev_value_adapted {
    ($($t:ty => $method:ident),* $(,)?) => {$(
        impl AbbrevValue for $t {
            fn adapt<Ad: Adapter + ?Sized>(self, adapter: &Ad) -> u64 {
                adapter.$method(self) as u64
            }
        }
        impl_abbrev_field_scalar!($t);
    )*};
}

impl_abbrev_value_adapted!(
    Type => type_,
    Constant => constant,
    Value => value,
    Metadata => metadata,
    MetadataOptional => metadata_optional,
    MetadataString => metadata_string,
    MetadataStringOptional => metadata_string_optional,
    FunctionAttributes => function_attributes,
);

/// A record field as `writeAbbrevAdapted` uses it. Scalars answer
/// [`AbbrevField::scalar`]; slices (`[]const T`) answer
/// [`AbbrevField::slice_len`], [`AbbrevField::element`] and, for `[]const u8`,
/// [`AbbrevField::blob`]. Using a field with an op of the wrong shape is a
/// compile error in Zig and a panic here.
pub trait AbbrevField {
    /// `adapter.get(param)` for a `fixed`, `fixed_runtime`, `vbr` or `char6` op.
    fn scalar<Ad: Adapter + ?Sized>(&self, adapter: &Ad) -> u64 {
        let _ = adapter;
        panic!("abbreviation op needs a scalar field")
    }
    /// `param.len` for an array or blob op.
    fn slice_len(&self) -> usize {
        panic!("abbreviation op needs a slice field")
    }
    /// `adapter.get(param[index])` for an array op.
    fn element<Ad: Adapter + ?Sized>(&self, index: usize, adapter: &Ad) -> u64 {
        let _ = (index, adapter);
        panic!("abbreviation op needs a slice field")
    }
    /// The bytes for a `blob` op.
    fn blob(&self) -> &[u8] {
        panic!("abbreviation op needs a byte slice field")
    }
}

impl<T: AbbrevValue> AbbrevField for &[T] {
    fn slice_len(&self) -> usize {
        <[T]>::len(self)
    }
    fn element<Ad: Adapter + ?Sized>(&self, index: usize, adapter: &Ad) -> u64 {
        self[index].adapt(adapter)
    }
    fn blob(&self) -> &[u8] {
        T::slice_as_bytes(self).expect("blob field must be a byte slice")
    }
}

/// `BlockWriter(Block)`: writes the contents of one block.
#[derive(Debug)]
// zig: bitcode_writer.zig:165 BlockWriter
pub struct BlockWriter<'a, B: Block> {
    pub start: usize,
    pub bitcode: &'a mut BitcodeWriter,
    block: PhantomData<B>,
}

impl<'a, B: Block> BlockWriter<'a, B> {
    /// The minimum abbrev id length based on the number of abbrevs present in the block
    // zig: bitcode_writer.zig:170 abbrev_len
    pub const ABBREV_LEN: u8 = abbrev_len(B::ABBREVS.len());

    /// `init`: writes ENTER_SUBBLOCK, the block id, the abbrev width and a
    /// placeholder length word, then optionally defines the block's abbrevs.
    // zig: bitcode_writer.zig:178 init
    pub fn init(
        bitcode: &'a mut BitcodeWriter,
        parent_abbrev_len: u8,
        define_abbrevs: bool,
    ) -> Self {
        bitcode.write_bits(1, parent_abbrev_len as u16);
        bitcode.write_vbr(B::ID as u64, 8);
        bitcode.write_vbr(Self::ABBREV_LEN as u64, 4);
        bitcode.align_to_32();

        // We store the index of the block size and store a dummy value as the number of words in the block
        let start = bitcode.length();
        bitcode.write_bits(0, 32);

        let mut self_ = Self {
            start,
            bitcode,
            block: PhantomData,
        };

        // Predefine all block abbrevs
        if define_abbrevs {
            for ops in B::ABBREVS {
                self_.define_abbrev(ops);
            }
        }

        self_
    }

    /// `enterSubBlock`. The sub-block borrows this block's writer until it is
    /// dropped, so end it before writing to this block again.
    // zig: bitcode_writer.zig:203 enterSubBlock
    pub fn enter_sub_block<SubBlock: Block>(
        &mut self,
        define_abbrevs: bool,
    ) -> BlockWriter<'_, SubBlock> {
        BlockWriter::init(self.bitcode, Self::ABBREV_LEN, define_abbrevs)
    }

    /// `end`: writes END_BLOCK, aligns, and backpatches the block length.
    // zig: bitcode_writer.zig:207 end
    pub fn end(&mut self) {
        self.bitcode.write_bits(0, Self::ABBREV_LEN as u16);
        self.bitcode.align_to_32();

        // Set the number of words in the block at the start of the block
        self.bitcode.buffer[self.start] = (self.bitcode.length() - self.start - 1) as u32;
    }

    /// `writeUnabbrev`: an UNABBREV_RECORD with 6-bit VBR code, length and
    /// operands.
    // zig: bitcode_writer.zig:215 writeUnabbrev
    pub fn write_unabbrev(&mut self, code: u32, values: &[u64]) {
        self.bitcode.write_bits(3, Self::ABBREV_LEN as u16);
        self.bitcode.write_vbr(code as u64, 6);
        self.bitcode.write_vbr(values.len() as u64, 6);
        for &val in values {
            self.bitcode.write_vbr(val, 6);
        }
    }

    /// `writeAbbrev`: [`BlockWriter::write_abbrev_adapted`] with the identity
    /// adapter.
    // zig: bitcode_writer.zig:224 writeAbbrev
    pub fn write_abbrev<A: BlockAbbrev<B>>(&mut self, params: &A) {
        self.write_abbrev_adapted(params, &IdentityAdapter)
    }

    /// `abbrevId`.
    // zig: bitcode_writer.zig:232 abbrevId
    pub fn abbrev_id<A: BlockAbbrev<B>>() -> u32 {
        A::ABBREV_ID
    }

    /// `writeAbbrevAdapted`: writes the abbrev id, then each field with the
    /// next non-literal op. Literal ops are implied by the abbreviation and
    /// write nothing; once every field is written the remaining ops are
    /// skipped. Like upstream's `anytype` adapter and `inline for`, the
    /// adapter and each field are statically typed.
    // zig: bitcode_writer.zig:240 writeAbbrevAdapted
    pub fn write_abbrev_adapted<A: BlockAbbrev<B>, Ad: Adapter + ?Sized>(
        &mut self,
        params: &A,
        adapter: &Ad,
    ) {
        self.bitcode
            .write_bits(Self::abbrev_id::<A>() as u64, Self::ABBREV_LEN as u16);

        let field_count = A::FIELD_COUNT;

        // This abbreviation might only contain literals
        if field_count == 0 {
            return;
        }

        /// The loop body: each field takes the next non-literal op.
        struct WriteField<'w, 'a, Ad: ?Sized> {
            bitcode: &'w mut BitcodeWriter,
            adapter: &'a Ad,
            ops: &'static [AbbrevOp],
            op_index: usize,
        }

        impl<Ad: Adapter + ?Sized> AbbrevFieldVisitor for WriteField<'_, '_, Ad> {
            #[inline(always)]
            fn visit<F: AbbrevField>(&mut self, param: &F) {
                let adapter = self.adapter;
                loop {
                    let ty = self.ops[self.op_index];
                    self.op_index += 1;
                    match ty {
                        AbbrevOp::Literal(_) => continue,
                        AbbrevOp::Fixed(len) => self.bitcode.write_bits(
                            param.scalar(&WriterIdAdapter {
                                adapter,
                                bitcode: &*self.bitcode,
                            }),
                            len,
                        ),
                        AbbrevOp::FixedRuntime(width_ty) => {
                            let width = self.bitcode.get_type_width(width_ty);
                            self.bitcode.write_bits(
                                param.scalar(&WriterIdAdapter {
                                    adapter,
                                    bitcode: &*self.bitcode,
                                }),
                                width,
                            )
                        }
                        AbbrevOp::Vbr(len) => self.bitcode.write_vbr(
                            param.scalar(&WriterIdAdapter {
                                adapter,
                                bitcode: &*self.bitcode,
                            }),
                            len,
                        ),
                        AbbrevOp::Char6 => {
                            self.bitcode.write_6bit_char(param.scalar(&WriterIdAdapter {
                                adapter,
                                bitcode: &*self.bitcode,
                            }) as u8)
                        }
                        AbbrevOp::Blob => {
                            self.bitcode.write_vbr(param.slice_len() as u64, 6);
                            self.bitcode.write_blob(param.blob());
                        }
                        AbbrevOp::ArrayFixed(len) => {
                            self.bitcode.write_vbr(param.slice_len() as u64, 6);
                            for x in 0..param.slice_len() {
                                self.bitcode.write_bits(
                                    param.element(
                                        x,
                                        &WriterIdAdapter {
                                            adapter,
                                            bitcode: &*self.bitcode,
                                        },
                                    ),
                                    len,
                                );
                            }
                        }
                        AbbrevOp::ArrayFixedRuntime(width_ty) => {
                            self.bitcode.write_vbr(param.slice_len() as u64, 6);
                            for x in 0..param.slice_len() {
                                let width = self.bitcode.get_type_width(width_ty);
                                self.bitcode.write_bits(
                                    param.element(
                                        x,
                                        &WriterIdAdapter {
                                            adapter,
                                            bitcode: &*self.bitcode,
                                        },
                                    ),
                                    width,
                                );
                            }
                        }
                        AbbrevOp::ArrayVbr(len) => {
                            self.bitcode.write_vbr(param.slice_len() as u64, 6);
                            for x in 0..param.slice_len() {
                                self.bitcode.write_vbr(
                                    param.element(
                                        x,
                                        &WriterIdAdapter {
                                            adapter,
                                            bitcode: &*self.bitcode,
                                        },
                                    ),
                                    len,
                                );
                            }
                        }
                        AbbrevOp::ArrayChar6 => {
                            self.bitcode.write_vbr(param.slice_len() as u64, 6);
                            for x in 0..param.slice_len() {
                                self.bitcode.write_6bit_char(param.element(
                                    x,
                                    &WriterIdAdapter {
                                        adapter,
                                        bitcode: &*self.bitcode,
                                    },
                                )
                                    as u8);
                            }
                        }
                    }
                    return;
                }
            }
        }

        params.visit_fields(&mut WriteField {
            bitcode: &mut *self.bitcode,
            adapter,
            ops: A::OPS,
            op_index: 0,
        });
    }

    /// `defineAbbrev`: a DEFINE_ABBREV record for `ops`.
    // zig: bitcode_writer.zig:303 defineAbbrev
    pub fn define_abbrev(&mut self, ops: &[AbbrevOp]) {
        let bitcode = &mut *self.bitcode;
        bitcode.write_bits(2, Self::ABBREV_LEN as u16);

        // ops.len is not accurate because arrays are actually two ops
        bitcode.write_vbr(
            {
                let mut count: usize = 0;
                for op in ops {
                    count += match op {
                        AbbrevOp::Literal(_)
                        | AbbrevOp::Fixed(_)
                        | AbbrevOp::FixedRuntime(_)
                        | AbbrevOp::Vbr(_)
                        | AbbrevOp::Char6
                        | AbbrevOp::Blob => 1,
                        AbbrevOp::ArrayFixed(_)
                        | AbbrevOp::ArrayFixedRuntime(_)
                        | AbbrevOp::ArrayVbr(_)
                        | AbbrevOp::ArrayChar6 => 2,
                    };
                }
                count as u64
            },
            5,
        );

        for &op in ops {
            match op {
                AbbrevOp::Literal(value) => {
                    bitcode.write_bits(1, 1);
                    bitcode.write_vbr(value as u64, 8);
                }
                AbbrevOp::Fixed(width) => {
                    bitcode.write_bits(0, 1);
                    bitcode.write_bits(1, 3);
                    bitcode.write_vbr(width as u64, 5);
                }
                AbbrevOp::FixedRuntime(width_ty) => {
                    bitcode.write_bits(0, 1);
                    bitcode.write_bits(1, 3);
                    let width = bitcode.get_type_width(width_ty);
                    bitcode.write_vbr(width as u64, 5);
                }
                AbbrevOp::Vbr(width) => {
                    bitcode.write_bits(0, 1);
                    bitcode.write_bits(2, 3);
                    bitcode.write_vbr(width as u64, 5);
                }
                AbbrevOp::Char6 => {
                    bitcode.write_bits(0, 1);
                    bitcode.write_bits(4, 3);
                }
                AbbrevOp::Blob => {
                    bitcode.write_bits(0, 1);
                    bitcode.write_bits(5, 3);
                }
                AbbrevOp::ArrayFixed(width) => {
                    // Array op
                    bitcode.write_bits(0, 1);
                    bitcode.write_bits(3, 3);

                    // Fixed or VBR op
                    bitcode.write_bits(0, 1);
                    bitcode.write_bits(1, 3);
                    bitcode.write_vbr(width as u64, 5);
                }
                AbbrevOp::ArrayFixedRuntime(width_ty) => {
                    // Array op
                    bitcode.write_bits(0, 1);
                    bitcode.write_bits(3, 3);

                    // Fixed or VBR op
                    bitcode.write_bits(0, 1);
                    bitcode.write_bits(1, 3);
                    let width = bitcode.get_type_width(width_ty);
                    bitcode.write_vbr(width as u64, 5);
                }
                AbbrevOp::ArrayVbr(width) => {
                    // Array op
                    bitcode.write_bits(0, 1);
                    bitcode.write_bits(3, 3);

                    // Fixed or VBR op
                    bitcode.write_bits(0, 1);
                    bitcode.write_bits(2, 3);
                    bitcode.write_vbr(width as u64, 5);
                }
                AbbrevOp::ArrayChar6 => {
                    // Array op
                    bitcode.write_bits(0, 1);
                    bitcode.write_bits(3, 3);

                    // Char6 op
                    bitcode.write_bits(0, 1);
                    bitcode.write_bits(4, 3);
                }
            }
        }
    }
}

/// `charTo6Bit`.
// zig: bitcode_writer.zig:395 charTo6Bit
pub fn char_to_6bit(c: u8) -> u8 {
    match c {
        b'a'..=b'z' => c - b'a',
        b'A'..=b'Z' => c - b'A' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'.' => 62,
        b'_' => 63,
        _ => panic!("Failed to encode byte as 6-bit char"),
    }
}

/// Declares an abbreviation record struct with its `ops` and implements
/// [`Abbrev`] for it. Fields keep their declaration order; a record with a
/// slice field takes a lifetime parameter:
///
/// ```ignore
/// abbrev! {
///     pub struct ModuleBlockString<'a> {
///         pub code: u16,
///         pub string: &'a [u8],
///     }
///     ops = [AbbrevOp::Vbr(4), AbbrevOp::ArrayFixed(8)];
/// }
/// ```
#[macro_export]
macro_rules! abbrev {
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident $(<$lt:lifetime>)? {
            $(
                $(#[$fmeta:meta])*
                $fvis:vis $field:ident : $fty:ty
            ),* $(,)?
        }
        ops = [$($op:expr),* $(,)?];
    ) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        $vis struct $name $(<$lt>)? {
            $(
                $(#[$fmeta])*
                $fvis $field: $fty,
            )*
        }

        impl $(<$lt>)? $name $(<$lt>)? {
            /// `ops`.
            pub const OPS: &'static [$crate::bitcode_writer::AbbrevOp] = &[$($op),*];
        }

        impl $(<$lt>)? $crate::bitcode_writer::Abbrev for $name $(<$lt>)? {
            const OPS: &'static [$crate::bitcode_writer::AbbrevOp] = &[$($op),*];
            const FIELD_COUNT: usize = { let names: &[&str] = &[$(stringify!($field)),*]; names.len() };

            #[allow(unused_variables)]
            #[inline]
            fn visit_fields<V: $crate::bitcode_writer::AbbrevFieldVisitor>(&self, visitor: &mut V) {
                $(visitor.visit(&self.$field);)*
            }
        }
    };
}

/// Implements [`Block`] for `$name` and [`BlockAbbrev`] for each abbreviation
/// (ids from 4 in list order). Abbreviations with a lifetime parameter are
/// listed with it (`ModuleBlockString<'a>`).
#[macro_export]
macro_rules! block {
    (
        $name:ident, id = $id:expr, abbrevs = [$($abbrev:ident $(<$lt:lifetime>)?),* $(,)?] $(,)?
    ) => {
        impl $crate::bitcode_writer::Block for $name {
            const ID: u32 = $id;
            const ABBREVS: &'static [&'static [$crate::bitcode_writer::AbbrevOp]] = &[$($abbrev::OPS),*];
        }
        $crate::block!(@ids $name, 4u32, $($abbrev $(<$lt>)?,)*);
    };
    (@ids $name:ident, $i:expr, $head:ident $(<$lt:lifetime>)?, $($rest:ident $(<$rlt:lifetime>)?,)*) => {
        impl $(<$lt>)? $crate::bitcode_writer::BlockAbbrev<$name> for $head $(<$lt>)? {
            const ABBREV_ID: u32 = $i;
        }
        $crate::block!(@ids $name, $i + 1, $($rest $(<$rlt>)?,)*);
    };
    (@ids $name:ident, $i:expr,) => {};
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::MetadataKind;
    use pretty_assertions::assert_eq;

    fn writer() -> BitcodeWriter {
        BitcodeWriter::init([7, 3])
    }

    #[test]
    fn write_bits_packs_lsb_first() {
        let mut w = writer();
        w.write_bits(0b101, 3);
        w.write_bits(0b11, 2);
        assert_eq!(w.bit_count, 5);
        assert_eq!(w.bit_buffer, 0b11_101);
        w.write_bits(0, 0);
        assert_eq!(w.bit_count, 5);
        w.write_bits(0x7ff_ffff, 27);
        assert_eq!(w.bit_count, 0);
        assert_eq!(w.buffer, [0xffff_ffe0 | 0b11_101]);
    }

    #[test]
    fn write_bits_partial_word_fill_flushes_and_carries() {
        let mut w = writer();
        w.write_bits(0xabc, 12);
        // 20 bits fit in the current word, the remaining 8 carry over.
        w.write_bits(0xfedcba9, 28);
        assert_eq!(w.buffer, [0xdcba_9abc]);
        assert_eq!(w.bit_count, 8);
        assert_eq!(w.bit_buffer, 0xfe);
        w.align_to_32();
        assert_eq!(w.buffer, [0xdcba_9abc, 0xfe]);
        assert_eq!(w.bit_count, 0);
        assert_eq!(w.bit_buffer, 0);
    }

    #[test]
    fn write_bits_wide_values_use_double_shift() {
        let mut w = writer();
        w.write_bits(0x1122_3344_5566_7788, 64);
        assert_eq!(w.buffer, [0x5566_7788, 0x1122_3344]);
        assert_eq!(w.bit_count, 0);

        // A 32-bit write on an empty buffer goes through the chunk loop; the
        // `>>= 31; >>= 1` leaves nothing behind.
        w.write_bits(0xdead_beef, 32);
        assert_eq!(w.buffer, [0x5566_7788, 0x1122_3344, 0xdead_beef]);
        assert_eq!(w.bit_count, 0);

        // Partial fill followed by a full chunk and a remainder.
        w.write_bits(1, 1);
        w.write_bits(0xffff_ffff_ffff_fffe, 64);
        assert_eq!(w.buffer[3..], [0xffff_fffd, 0xffff_ffff]);
        assert_eq!(w.bit_count, 1);
        assert_eq!(w.bit_buffer, 1);
    }

    #[test]
    fn write_bits_does_not_mask_excess_bits() {
        // Upstream does not mask the input to `bits`; excess bits land in the
        // bit buffer and are ORed into later writes.
        let mut w = writer();
        w.write_bits(0xff, 4);
        assert_eq!(w.bit_count, 4);
        assert_eq!(w.bit_buffer, 0xff);
        w.write_bits(0, 4);
        assert_eq!(w.bit_buffer, 0xff);
        w.write_bits(0x1, 2);
        assert_eq!(w.bit_buffer, 0x1ff);
    }

    #[test]
    fn write_vbr_chunks() {
        let mut w = writer();
        // 3 fits in a single 6-bit chunk.
        w.write_vbr(3, 6);
        // 100 = 0b1100100 → chunks 0b00100 | cont, 0b00011.
        w.write_vbr(100, 6);
        assert_eq!(w.bit_count, 18);
        assert_eq!(w.bit_buffer, 0b000011_100100_000011);
        assert_eq!(BitcodeWriter::bits_vbr(3, 6), 6);
        assert_eq!(BitcodeWriter::bits_vbr(100, 6), 12);
        assert_eq!(BitcodeWriter::bits_vbr(31, 6), 6);
        assert_eq!(BitcodeWriter::bits_vbr(32, 6), 12);
        assert_eq!(BitcodeWriter::bits_vbr(u64::MAX, 6), 13 * 6);
        assert_eq!(BitcodeWriter::bits_vbr(0, 4), 4);
    }

    #[test]
    fn write_vbr_max_u64() {
        let mut w = writer();
        w.write_vbr(u64::MAX, 32);
        w.align_to_32();
        // 31-bit chunks: 0x7fffffff|cont, 0x7fffffff|cont, 0b11.
        assert_eq!(w.buffer, [0xffff_ffff, 0xffff_ffff, 0b11]);
        assert_eq!(BitcodeWriter::bits_vbr(u64::MAX, 32), 96);
    }

    #[test]
    fn char6_encoding() {
        assert_eq!(char_to_6bit(b'a'), 0);
        assert_eq!(char_to_6bit(b'z'), 25);
        assert_eq!(char_to_6bit(b'A'), 26);
        assert_eq!(char_to_6bit(b'Z'), 51);
        assert_eq!(char_to_6bit(b'0'), 52);
        assert_eq!(char_to_6bit(b'9'), 61);
        assert_eq!(char_to_6bit(b'.'), 62);
        assert_eq!(char_to_6bit(b'_'), 63);
        let mut w = writer();
        w.write_6bit_char(b'_');
        w.write_6bit_char(b'b');
        assert_eq!(w.bit_buffer, 1 << 6 | 63);
        assert_eq!(w.bit_count, 12);
    }

    #[test]
    #[should_panic(expected = "Failed to encode byte as 6-bit char")]
    fn char6_rejects_other_bytes() {
        let _ = char_to_6bit(b'-');
    }

    #[test]
    fn write_blob_aligns_and_pads() {
        let mut w = writer();
        w.write_bits(0b1, 1);
        w.write_blob(b"hello");
        assert_eq!(
            w.buffer,
            [
                1,
                u32::from_le_bytes(*b"hell"),
                u32::from_le_bytes(*b"o\0\0\0")
            ]
        );
        w.write_blob(b"");
        assert_eq!(w.buffer.len(), 3);
        w.write_blob(b"abcd");
        assert_eq!(w.buffer[3], u32::from_le_bytes(*b"abcd"));
        assert_eq!(
            BitcodeWriter::to_le_bytes(&w.buffer[1..]),
            b"hello\0\0\0abcd".to_vec()
        );
    }

    #[test]
    fn log2_int_ceil_matches_zig() {
        assert_eq!(log2_int_ceil(1), 0);
        assert_eq!(log2_int_ceil(2), 1);
        assert_eq!(log2_int_ceil(4), 2);
        assert_eq!(log2_int_ceil(5), 3);
        assert_eq!(log2_int_ceil(8), 3);
        assert_eq!(log2_int_ceil(9), 4);
        assert_eq!(abbrev_len(0), 2);
        assert_eq!(abbrev_len(1), 3);
        assert_eq!(abbrev_len(4), 3);
        assert_eq!(abbrev_len(5), 4);
        assert_eq!(abbrev_len(22), 5);
        assert_eq!(abbrev_len(39), 6);
    }

    // Test block and records.

    struct EmptyBlock;
    impl Block for EmptyBlock {
        const ID: u32 = 13;
        const ABBREVS: &'static [&'static [AbbrevOp]] = &[];
    }

    crate::abbrev! {
        struct OnlyLiterals {}
        ops = [AbbrevOp::Literal(1), AbbrevOp::Literal(2)];
    }

    crate::abbrev! {
        struct Mixed {
            ty: u32,
            val: Constant,
            flag: bool,
        }
        ops = [
            AbbrevOp::Literal(7),
            AbbrevOp::FixedRuntime(WidthType::Type),
            AbbrevOp::Vbr(6),
            AbbrevOp::Literal(0),
            AbbrevOp::Fixed(1),
            AbbrevOp::Literal(9),
        ];
    }

    crate::abbrev! {
        struct Arrays<'a> {
            name: &'a [u8],
            vals: &'a [Value],
            tys: &'a [u32],
            tag: &'a [u8],
        }
        ops = [
            AbbrevOp::ArrayFixed(8),
            AbbrevOp::ArrayVbr(6),
            AbbrevOp::ArrayFixedRuntime(WidthType::FunctionAttributes),
            AbbrevOp::ArrayChar6,
        ];
    }

    crate::abbrev! {
        struct BlobRecord<'a> {
            count: u32,
            blob: &'a [u8],
        }
        ops = [AbbrevOp::Literal(35), AbbrevOp::Vbr(6), AbbrevOp::Blob];
    }

    crate::abbrev! {
        struct MetaRecord {
            md: Metadata,
            opt: MetadataOptional,
            attrs: FunctionAttributes,
        }
        ops = [AbbrevOp::Fixed(32), AbbrevOp::Fixed(32), AbbrevOp::FixedRuntime(WidthType::FunctionAttributes)];
    }

    struct TestBlock;
    crate::block!(TestBlock, id = 8, abbrevs = [OnlyLiterals, Mixed, Arrays<'a>, BlobRecord<'a>, MetaRecord]);

    /// Reads bits back out of a word buffer, LSB first.
    struct Reader<'a> {
        words: &'a [u32],
        pos: usize,
    }

    impl Reader<'_> {
        fn bits(&mut self, n: usize) -> u64 {
            let mut value = 0u64;
            for i in 0..n {
                let bit = (self.words[(self.pos + i) / 32] >> ((self.pos + i) % 32)) & 1;
                value |= (bit as u64) << i;
            }
            self.pos += n;
            value
        }
        fn vbr(&mut self, n: usize) -> u64 {
            let mut value = 0u64;
            let mut shift = 0;
            loop {
                let chunk = self.bits(n);
                value |= (chunk & ((1 << (n - 1)) - 1)) << shift;
                shift += n - 1;
                if chunk & (1 << (n - 1)) == 0 {
                    return value;
                }
            }
        }
        fn align(&mut self) {
            self.pos = self.pos.next_multiple_of(32);
        }
    }

    #[test]
    fn abbrev_ids_are_position_plus_four() {
        assert_eq!(<OnlyLiterals as BlockAbbrev<TestBlock>>::ABBREV_ID, 4);
        assert_eq!(BlockWriter::<TestBlock>::abbrev_id::<Mixed>(), 5);
        assert_eq!(<Arrays<'_> as BlockAbbrev<TestBlock>>::ABBREV_ID, 6);
        assert_eq!(<BlobRecord<'_> as BlockAbbrev<TestBlock>>::ABBREV_ID, 7);
        assert_eq!(<MetaRecord as BlockAbbrev<TestBlock>>::ABBREV_ID, 8);
        assert_eq!(TestBlock::ABBREVS.len(), 5);
        assert_eq!(TestBlock::ABBREVS[1], Mixed::OPS);
        // log2_int_ceil(4 + 5) = 4
        assert_eq!(BlockWriter::<TestBlock>::ABBREV_LEN, 4);
        assert_eq!(BlockWriter::<EmptyBlock>::ABBREV_LEN, 2);
    }

    #[test]
    fn empty_block_enter_and_end() {
        let mut w = writer();
        {
            let mut block = w.enter_top_block::<EmptyBlock>();
            block.end();
        }
        // ENTER_SUBBLOCK (1, width 2), block id 13 (vbr8), abbrev len 2 (vbr4),
        // aligned; then the length word; then END_BLOCK (0, width 2), aligned.
        assert_eq!(w.buffer, [1 | 13 << 2 | 2 << 10, 1, 0]);
    }

    #[test]
    fn sub_block_uses_parent_abbrev_len_and_backpatches() {
        let mut w = writer();
        {
            let mut top = w.enter_top_block::<TestBlock>();
            {
                let mut sub = top.enter_sub_block::<EmptyBlock>(false);
                sub.write_unabbrev(5, &[1, 40]);
                sub.end();
            }
            top.end();
            let words = top.bitcode.buffer.clone();
            let mut r = Reader {
                words: &words,
                pos: 0,
            };
            assert_eq!(r.bits(2), 1);
            assert_eq!(r.vbr(8), 8);
            assert_eq!(r.vbr(4), 4);
            r.align();
            assert_eq!(r.bits(32) as usize, words.len() - 2);
        }
        let words = w.buffer.clone();
        // Find the sub block: skip the top block header and the five abbrev
        // definitions by decoding them.
        let mut r = Reader {
            words: &words,
            pos: 64,
        };
        for _ in 0..5 {
            assert_eq!(r.bits(4), 2);
            let count = r.vbr(5);
            let mut i = 0;
            while i < count {
                if r.bits(1) == 1 {
                    r.vbr(8);
                } else {
                    // fixed (1) and vbr (2) carry a width; array, char6 and blob don't.
                    if let 1 | 2 = r.bits(3) {
                        r.vbr(5);
                    }
                }
                i += 1;
            }
        }
        // ENTER_SUBBLOCK with the parent's abbrev width (4).
        assert_eq!(r.bits(4), 1);
        assert_eq!(r.vbr(8), 13);
        assert_eq!(r.vbr(4), 2);
        r.align();
        let len_word = r.pos / 32;
        assert_eq!(r.bits(32), 2);
        // UNABBREV_RECORD: id 3, code 5, 2 operands, 1, 40.
        assert_eq!(r.bits(2), 3);
        assert_eq!(r.vbr(6), 5);
        assert_eq!(r.vbr(6), 2);
        assert_eq!(r.vbr(6), 1);
        assert_eq!(r.vbr(6), 40);
        assert_eq!(r.bits(2), 0);
        r.align();
        assert_eq!(r.pos / 32, len_word + 3);
        // Then the top block's END_BLOCK.
        assert_eq!(r.bits(4), 0);
        r.align();
        assert_eq!(r.pos / 32, words.len());
    }

    #[test]
    fn define_abbrev_encoding() {
        let mut w = writer();
        {
            let mut block = BlockWriter::<EmptyBlock> {
                start: 0,
                bitcode: &mut w,
                block: PhantomData,
            };
            block.define_abbrev(&[
                AbbrevOp::Literal(7),
                AbbrevOp::Fixed(3),
                AbbrevOp::FixedRuntime(WidthType::Type),
                AbbrevOp::Vbr(6),
                AbbrevOp::Char6,
                AbbrevOp::Blob,
            ]);
            block.bitcode.align_to_32();
        }
        let expected: &[(u64, usize)] = &[
            (2, 2), // DEFINE_ABBREV
            (6, 5), // numabbrevops
            (1, 1), // literal
            (7, 8), // value
            (0, 1), // encoded
            (1, 3), // fixed
            (3, 5), // width
            (0, 1),
            (1, 3), // fixed (runtime)
            (7, 5), // width of Type
            (0, 1),
            (2, 3), // vbr
            (6, 5),
            (0, 1),
            (4, 3), // char6
            (0, 1),
            (5, 3), // blob
        ];
        assert_eq!(w.buffer, pack(expected));

        let mut w = writer();
        {
            let mut block = BlockWriter::<EmptyBlock> {
                start: 0,
                bitcode: &mut w,
                block: PhantomData,
            };
            block.define_abbrev(&[
                AbbrevOp::ArrayFixed(8),
                AbbrevOp::ArrayFixedRuntime(WidthType::FunctionAttributes),
                AbbrevOp::ArrayVbr(6),
                AbbrevOp::ArrayChar6,
            ]);
            block.bitcode.align_to_32();
        }
        let expected: &[(u64, usize)] = &[
            (2, 2),
            (8, 5), // arrays count twice
            (0, 1),
            (3, 3),
            (0, 1),
            (1, 3),
            (8, 5),
            (0, 1),
            (3, 3),
            (0, 1),
            (1, 3),
            (3, 5), // width of FunctionAttributes
            (0, 1),
            (3, 3),
            (0, 1),
            (2, 3),
            (6, 5),
            (0, 1),
            (3, 3),
            (0, 1),
            (4, 3),
        ];
        assert_eq!(w.buffer, pack(expected));
    }

    /// Packs (value, width) pairs LSB first into words, padding the last word.
    fn pack(fields: &[(u64, usize)]) -> Vec<u32> {
        let mut words = Vec::new();
        let mut acc: u128 = 0;
        let mut n = 0;
        for &(value, width) in fields {
            acc |= (value as u128) << n;
            n += width;
            while n >= 32 {
                words.push(acc as u32);
                acc >>= 32;
                n -= 32;
            }
        }
        if n > 0 {
            words.push(acc as u32);
        }
        words
    }

    fn block_body(f: impl FnOnce(&mut BlockWriter<'_, TestBlock>)) -> Vec<u32> {
        let mut w = writer();
        let mut block = BlockWriter::<TestBlock> {
            start: 0,
            bitcode: &mut w,
            block: PhantomData,
        };
        f(&mut block);
        block.bitcode.align_to_32();
        w.buffer
    }

    #[test]
    fn write_abbrev_literal_only_writes_just_the_id() {
        let words = block_body(|b| b.write_abbrev(&OnlyLiterals {}));
        assert_eq!(words, pack(&[(4, 4)]));
    }

    #[test]
    fn write_abbrev_skips_literals_and_trailing_ops() {
        let words = block_body(|b| {
            b.write_abbrev(&Mixed {
                ty: 0x55,
                val: Constant(33),
                flag: true,
            })
        });
        // id 5; ty in 7 bits (Type width); val vbr6 33 = 0b100001 → 2 chunks;
        // flag in 1 bit; the trailing literal writes nothing.
        assert_eq!(
            words,
            pack(&[(5, 4), (0x55, 7), (0b1_00001, 6), (0b000001, 6), (1, 1)])
        );
    }

    #[test]
    fn write_abbrev_arrays() {
        let words = block_body(|b| {
            b.write_abbrev(&Arrays {
                name: b"ab",
                vals: &[Value(1), Value(2)],
                tys: &[5],
                tag: b"x_",
            })
        });
        assert_eq!(
            words,
            pack(&[
                (6, 4),
                (2, 6),
                (b'a' as u64, 8),
                (b'b' as u64, 8),
                (2, 6),
                (1, 6),
                (2, 6),
                (1, 6),
                (5, 3), // FunctionAttributes width
                (2, 6),
                (23, 6), // 'x'
                (63, 6), // '_'
            ])
        );
    }

    #[test]
    fn write_abbrev_blob() {
        let words = block_body(|b| {
            b.write_abbrev(&BlobRecord {
                count: 2,
                blob: b"xyz",
            })
        });
        let mut expected = pack(&[(7, 4), (2, 6), (3, 6)]);
        expected.push(u32::from_le_bytes(*b"xyz\0"));
        assert_eq!(words, expected);
    }

    struct TestAdapter;
    impl Adapter for TestAdapter {
        fn constant(&self, constant: Constant) -> u32 {
            constant.0 + 100
        }
        fn value(&self, value: Value) -> u32 {
            // Like `getOffsetValueIndex`: wrapping u32 subtraction.
            10u32.wrapping_sub(value.0)
        }
        fn metadata(&self, metadata: Metadata) -> u32 {
            metadata.index + 1
        }
        fn metadata_optional(&self, metadata: MetadataOptional) -> u32 {
            if metadata.is_none {
                0
            } else {
                1 + self.metadata(Metadata {
                    index: metadata.index,
                    kind: metadata.kind,
                })
            }
        }
        fn function_attributes(&self, function_attributes: FunctionAttributes) -> u32 {
            function_attributes.0 * 2
        }
    }

    #[test]
    fn adapted_writes_dispatch_on_field_type() {
        let words = block_body(|b| {
            b.write_abbrev_adapted(
                &Mixed {
                    ty: 3,
                    val: Constant(1),
                    flag: false,
                },
                &TestAdapter,
            )
        });
        // u32 fields pass through; Constant maps to 101 (vbr6: 0b100101|cont, 0b000011).
        assert_eq!(
            words,
            pack(&[(5, 4), (3, 7), (0b1_00101, 6), (0b000011, 6), (0, 1)])
        );

        let words = block_body(|b| {
            b.write_abbrev_adapted(
                &Arrays {
                    name: b"",
                    vals: &[Value(9), Value(11)],
                    tys: &[],
                    tag: b"",
                },
                &TestAdapter,
            )
        });
        // Value(11) maps to 10 - 11 wrapping = 0xffffffff: 7 vbr6 chunks.
        let mut fields = vec![(6, 4), (0, 6), (2, 6), (1, 6)];
        let mut v: u64 = 0xffff_ffff;
        while v > 31 {
            fields.push((v & 31 | 32, 6));
            v >>= 5;
        }
        fields.push((v, 6));
        fields.extend([(0, 6), (0, 6)]);
        assert_eq!(words, pack(&fields));

        let record = MetaRecord {
            md: Metadata {
                index: 4,
                kind: MetadataKind::Node,
            },
            opt: MetadataOptional {
                index: 2,
                kind: MetadataKind::String,
                is_none: false,
            },
            attrs: FunctionAttributes(3),
        };
        let words = block_body(|b| b.write_abbrev_adapted(&record, &TestAdapter));
        assert_eq!(words, pack(&[(8, 4), (5, 32), (4, 32), (6, 3)]));

        // The identity adapter writes the packed bits.
        let words = block_body(|b| b.write_abbrev(&record));
        assert_eq!(words, pack(&[(8, 4), (4 | 1 << 29, 32), (2, 32), (3, 3)]));
    }
}
