//! Constants and values: `Constant`, `Value` and their constructors (Builder.zig 8468-9197, 10560-10918, 12404-13323).
//!
//! Ported from the Zig compiler's `lib/std/zig/llvm/Builder.zig` (Zig 0.17.1),
//! https://codeberg.org/ziglang/zig, MIT licensed. See `UPSTREAM.md`.

use super::*;

use std::cell::RefCell;
use std::fmt;

use num_bigint::{BigInt, Sign};

use crate::intern::{
    ExtraData, ExtraDataTrail, ExtraDataTrailResult, ExtraWord, GetOrPutResult, add_extra,
    extra_data_trail, hash_of,
};

/// `Constant`: an index into `Builder.constant_items`, or (from
/// `first_global`) a global.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(transparent)]
pub struct Constant(pub u32);

impl Constant {
    pub const FALSE: Constant = Constant(0);
    pub const TRUE: Constant = Constant(1);
    /// Zig `@"0"`.
    pub const ZERO: Constant = Constant(2);
    /// Zig `@"1"`.
    pub const ONE: Constant = Constant(3);
    pub const NONE: Constant = Constant(4);
    pub const NO_INIT: Constant = Constant((1 << 30) - 1);

    pub(crate) const FIRST_GLOBAL: Constant = Constant(1 << 29);
}

crate::impl_extra_word_newtype!(Constant);
crate::impl_packed_newtype!(Constant => 32);

/// `Value`: an instruction, a constant (from `first_constant`) or metadata
/// (from `first_metadata`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(transparent)]
pub struct Value(pub u32);

impl Value {
    pub const NONE: Value = Value(0x7fff_ffff);
    pub const FALSE: Value = Value(Value::FIRST_CONSTANT + Constant::FALSE.0);
    pub const TRUE: Value = Value(Value::FIRST_CONSTANT + Constant::TRUE.0);
    /// Zig `@"0"`.
    pub const ZERO: Value = Value(Value::FIRST_CONSTANT + Constant::ZERO.0);
    /// Zig `@"1"`.
    pub const ONE: Value = Value(Value::FIRST_CONSTANT + Constant::ONE.0);

    pub(crate) const FIRST_CONSTANT: u32 = 1 << 30;
    pub(crate) const FIRST_METADATA: u32 = 1 << 31;
}

crate::impl_extra_word_newtype!(Value);
crate::impl_packed_newtype!(Value => 32);

crate::zig_enum! {
    /// `Constant.Tag`.
    pub enum ConstantTag: u8, bits = 7 {
        PositiveInteger = 0 => "positive_integer",
        NegativeInteger = 1 => "negative_integer",
        Half = 2 => "half",
        Bfloat = 3 => "bfloat",
        Float = 4 => "float",
        Double = 5 => "double",
        Fp128 = 6 => "fp128",
        X86Fp80 = 7 => "x86_fp80",
        PpcFp128 = 8 => "ppc_fp128",
        Null = 9 => "null",
        None = 10 => "none",
        Structure = 11 => "structure",
        PackedStructure = 12 => "packed_structure",
        Array = 13 => "array",
        String = 14 => "string",
        Vector = 15 => "vector",
        Splat = 16 => "splat",
        Zeroinitializer = 17 => "zeroinitializer",
        Undef = 18 => "undef",
        Poison = 19 => "poison",
        Blockaddress = 20 => "blockaddress",
        DsoLocalEquivalent = 21 => "dso_local_equivalent",
        NoCfi = 22 => "no_cfi",
        Trunc = 23 => "trunc",
        Ptrtoint = 24 => "ptrtoint",
        Inttoptr = 25 => "inttoptr",
        Bitcast = 26 => "bitcast",
        Addrspacecast = 27 => "addrspacecast",
        Getelementptr = 28 => "getelementptr",
        GetelementptrInbounds = 29 => "getelementptr inbounds",
        Add = 30 => "add",
        AddNsw = 31 => "add nsw",
        AddNuw = 32 => "add nuw",
        Sub = 33 => "sub",
        SubNsw = 34 => "sub nsw",
        SubNuw = 35 => "sub nuw",
        // gleamx fix: no `Shl` tag. LLVM 19 removed `shl` constant expressions,
        // so the builder cannot represent one; build an `shl` instruction instead.
        Xor = 36 => "xor",
        Asm = 37 => "asm",
        AsmSideeffect = 38 => "asm sideeffect",
        AsmAlignstack = 39 => "asm alignstack",
        AsmSideeffectAlignstack = 40 => "asm sideeffect alignstack",
        AsmInteldialect = 41 => "asm inteldialect",
        AsmSideeffectInteldialect = 42 => "asm sideeffect inteldialect",
        AsmAlignstackInteldialect = 43 => "asm alignstack inteldialect",
        AsmSideeffectAlignstackInteldialect = 44 => "asm sideeffect alignstack inteldialect",
        AsmUnwind = 45 => "asm unwind",
        AsmSideeffectUnwind = 46 => "asm sideeffect unwind",
        AsmAlignstackUnwind = 47 => "asm alignstack unwind",
        AsmSideeffectAlignstackUnwind = 48 => "asm sideeffect alignstack unwind",
        AsmInteldialectUnwind = 49 => "asm inteldialect unwind",
        AsmSideeffectInteldialectUnwind = 50 => "asm sideeffect inteldialect unwind",
        AsmAlignstackInteldialectUnwind = 51 => "asm alignstack inteldialect unwind",
        AsmSideeffectAlignstackInteldialectUnwind = 52 => "asm sideeffect alignstack inteldialect unwind",
    }
}

crate::impl_extra_word_enum!(ConstantTag);

impl ConstantTag {
    // zig: Builder.zig:8535 toBinaryOpcode
    pub fn to_binary_opcode(self) -> BinaryOpcode {
        match self {
            ConstantTag::Add | ConstantTag::AddNsw | ConstantTag::AddNuw => BinaryOpcode::Add,
            ConstantTag::Sub | ConstantTag::SubNsw | ConstantTag::SubNuw => BinaryOpcode::Sub,
            // gleamx fix: no `shl` constant tag (see `ConstantTag`).
            ConstantTag::Xor => BinaryOpcode::Xor,
            _ => unreachable!(),
        }
    }

    // zig: Builder.zig:8551 toCastOpcode
    pub fn to_cast_opcode(self) -> CastOpcode {
        match self {
            ConstantTag::Trunc => CastOpcode::Trunc,
            ConstantTag::Ptrtoint => CastOpcode::Ptrtoint,
            ConstantTag::Inttoptr => CastOpcode::Inttoptr,
            ConstantTag::Bitcast => CastOpcode::Bitcast,
            ConstantTag::Addrspacecast => CastOpcode::Addrspacecast,
            _ => unreachable!(),
        }
    }
}

/// `Constant.Item.ExtraIndex`.
pub type ConstantItemExtraIndex = u32;

/// `Constant.Item`: one element of `Builder.constant_items` (a
/// `MultiArrayList` upstream).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ConstantItem {
    pub tag: ConstantTag,
    pub data: ConstantItemExtraIndex,
}

crate::packed_struct! {
    /// `Constant.Integer`: stored in `Builder.constant_limbs` as
    /// [`ConstantInteger::LIMBS`] limbs, followed by `limbs_len` magnitude limbs.
    pub struct ConstantInteger: u64 {
        pub type_: Type,
        pub limbs_len: u32,
    }
}

impl ConstantInteger {
    /// `@divExact(@bitSizeOf(Integer), @bitSizeOf(std.math.big.Limb))` with
    /// 64-bit limbs.
    pub const LIMBS: usize = 1;
}

crate::extra_data! {
    /// `Constant.Double`.
    pub struct ConstantDouble {
        pub lo: u32,
        pub hi: u32,
    }
}

crate::extra_data! {
    /// `Constant.Fp80`.
    pub struct ConstantFp80 {
        pub lo_lo: u32,
        pub lo_hi: u32,
        pub hi: u32,
    }
}

crate::extra_data! {
    /// `Constant.Fp128`.
    pub struct ConstantFp128 {
        pub lo_lo: u32,
        pub lo_hi: u32,
        pub hi_lo: u32,
        pub hi_hi: u32,
    }
}

crate::extra_data! {
    /// `Constant.Aggregate`.
    pub struct ConstantAggregate {
        pub type_: Type,
        //fields: [type.aggregateLen(builder)]Constant,
    }
}

crate::extra_data! {
    /// `Constant.Splat`.
    pub struct ConstantSplat {
        pub type_: Type,
        pub value: Constant,
    }
}

crate::extra_data! {
    /// `Constant.BlockAddress`.
    pub struct ConstantBlockAddress {
        pub function: FunctionIndex,
        pub block: FunctionBlockIndex,
    }
}

crate::extra_data! {
    /// `Constant.Cast`.
    pub struct ConstantCast {
        pub val: Constant,
        pub type_: Type,
    }
}

crate::zig_enum! {
    /// `Constant.Cast.Signedness`.
    pub enum ConstantCastSignedness: u8, bits = 2 {
        Unsigned = 0 => "unsigned",
        Signed = 1 => "signed",
        Unneeded = 2 => "unneeded",
    }
}

/// Rust model of `std.lang.Signedness`, the argument of
/// [`ConstantCastSignedness::from_std_lang`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum StdLangSignedness {
    Signed,
    Unsigned,
}

impl ConstantCastSignedness {
    // zig: Builder.zig:8619 fromStdLang
    pub fn from_std_lang(signedness: StdLangSignedness) -> ConstantCastSignedness {
        match signedness {
            StdLangSignedness::Unsigned => ConstantCastSignedness::Unsigned,
            StdLangSignedness::Signed => ConstantCastSignedness::Signed,
        }
    }
}

crate::extra_data! {
    /// `Constant.GetElementPtr`.
    pub struct ConstantGetElementPtr {
        pub type_: Type,
        pub base: Constant,
        pub info: ConstantGetElementPtrInfo,
        //indices: [info.indices_len]Constant,
        //inrange: if (info.has_inrange) [InRange.words_len]u32, // gleamx fix
    }
}

impl ConstantGetElementPtr {
    /// gleamx fix: the `inrange` of the constant at `data`, if any.
    // zig: reference/Builder.zig:9179 inRange (gleamx fix)
    pub fn in_range(
        data: ConstantItemExtraIndex,
        builder: &Builder,
    ) -> Option<ConstantGetElementPtrInRange> {
        let mut extra = builder.constant_extra_data_trail::<ConstantGetElementPtr>(data);
        if !extra.data.info.has_inrange {
            return None;
        }
        let _: Vec<Constant> = extra
            .trail
            .next(extra.data.info.indices_len as u32, builder);
        let words: Vec<u32> = extra
            .trail
            .next(ConstantGetElementPtrInRange::WORDS_LEN as u32, builder);
        Some(ConstantGetElementPtrInRange::from_words(&words))
    }
}

crate::zig_enum! {
    /// `Constant.GetElementPtr.Kind`.
    pub enum ConstantGetElementPtrKind: u8, bits = 1 {
        Normal = 0 => "normal",
        Inbounds = 1 => "inbounds",
    }
}

/// gleamx fix: `Constant.GetElementPtr.InRange`, LLVM's `inrange(start, end)`
/// (since LLVM 19): the result may only be used to access the bytes from
/// `start` (inclusive) to `end` (exclusive), relative to the result. Upstream
/// stored the index of an operand instead (`InRangeIndex`, the pre-LLVM 19
/// `inrange` operand, which LLVM 22 cannot express), and emitted nothing.
/// The fixed reference has no `InRangeIndex`; this type replaces it.
// zig: Builder.zig:8635 InRangeIndex
// zig: reference/Builder.zig:9156 InRange (gleamx fix)
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ConstantGetElementPtrInRange {
    pub start: i64,
    pub end: i64,
}

impl ConstantGetElementPtrInRange {
    /// `words_len`.
    pub const WORDS_LEN: usize = 4;

    // zig: reference/Builder.zig:9162 toWords (gleamx fix)
    pub(crate) fn to_words(self) -> [u32; Self::WORDS_LEN] {
        let start = self.start as u64;
        let end = self.end as u64;
        [
            start as u32,
            (start >> 32) as u32,
            end as u32,
            (end >> 32) as u32,
        ]
    }

    // zig: reference/Builder.zig:9168 fromWords (gleamx fix)
    pub(crate) fn from_words(words: &[u32]) -> Self {
        ConstantGetElementPtrInRange {
            start: (words[0] as u64 | (words[1] as u64) << 32) as i64,
            end: (words[2] as u64 | (words[3] as u64) << 32) as i64,
        }
    }
}

crate::packed_struct! {
    /// `Constant.GetElementPtr.Info`. gleamx fix: `has_inrange` replaces
    /// upstream's `inrange: InRangeIndex`.
    pub struct ConstantGetElementPtrInfo: u32 {
        pub indices_len: u16,
        pub has_inrange: bool,
        /// Zig default: `0`.
        pub unused: u16 => 15,
    }
}

crate::impl_extra_word_packed!(ConstantGetElementPtrInfo);

crate::extra_data! {
    /// `Constant.Binary`.
    pub struct ConstantBinary {
        pub lhs: Constant,
        pub rhs: Constant,
    }
}

crate::extra_data! {
    /// `Constant.Assembly`.
    pub struct ConstantAssembly {
        pub type_: Type,
        pub assembly: String,
        pub constraints: String,
    }
}

crate::packed_struct! {
    /// `Constant.Assembly.Info` (a `u4` packed struct; every field defaults to
    /// `false` upstream).
    pub struct ConstantAssemblyInfo: u8 {
        pub sideeffect: bool,
        pub alignstack: bool,
        pub inteldialect: bool,
        pub unwind: bool,
    }
}

/// The result of `Constant.unwrap`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ConstantUnwrapResult {
    /// `u30`.
    Constant(u32),
    Global(GlobalIndex),
}

impl Constant {
    // zig: Builder.zig:8657 unwrap
    pub fn unwrap(self) -> ConstantUnwrapResult {
        if self.0 < Constant::FIRST_GLOBAL.0 {
            ConstantUnwrapResult::Constant(self.0)
        } else {
            ConstantUnwrapResult::Global(GlobalIndex(self.0 - Constant::FIRST_GLOBAL.0))
        }
    }

    // zig: Builder.zig:8667 toValue
    pub fn to_value(self) -> Value {
        Value(Value::FIRST_CONSTANT + self.0)
    }

    // zig: Builder.zig:8671 typeOf
    pub fn type_of(self, builder: &mut Builder) -> Type {
        match self.unwrap() {
            ConstantUnwrapResult::Constant(constant) => {
                let item = builder.constant_items[constant as usize];
                match item.tag {
                    ConstantTag::PositiveInteger | ConstantTag::NegativeInteger => {
                        ConstantInteger::from_bits(builder.constant_limbs[item.data as usize]).type_
                    }
                    ConstantTag::Half => Type::HALF,
                    ConstantTag::Bfloat => Type::BFLOAT,
                    ConstantTag::Float => Type::FLOAT,
                    ConstantTag::Double => Type::DOUBLE,
                    ConstantTag::Fp128 => Type::FP128,
                    ConstantTag::X86Fp80 => Type::X86_FP80,
                    ConstantTag::PpcFp128 => Type::PPC_FP128,
                    ConstantTag::Null
                    | ConstantTag::None
                    | ConstantTag::Zeroinitializer
                    | ConstantTag::Undef
                    | ConstantTag::Poison => Type(item.data),
                    ConstantTag::Structure
                    | ConstantTag::PackedStructure
                    | ConstantTag::Array
                    | ConstantTag::Vector => {
                        builder
                            .constant_extra_data::<ConstantAggregate>(item.data)
                            .type_
                    }
                    ConstantTag::Splat => {
                        builder
                            .constant_extra_data::<ConstantSplat>(item.data)
                            .type_
                    }
                    ConstantTag::String => {
                        let len = String(item.data).slice(builder).unwrap().len() as u64;
                        builder.array_type_assume_capacity(len, Type::I8)
                    }
                    ConstantTag::Blockaddress => {
                        let addr_space = builder
                            .constant_extra_data::<ConstantBlockAddress>(item.data)
                            .function
                            .ptr_const(builder)
                            .global
                            .ptr_const(builder)
                            .addr_space;
                        builder.ptr_type_assume_capacity(addr_space)
                    }
                    ConstantTag::DsoLocalEquivalent | ConstantTag::NoCfi => {
                        let addr_space = FunctionIndex(item.data)
                            .ptr_const(builder)
                            .global
                            .ptr_const(builder)
                            .addr_space;
                        builder.ptr_type_assume_capacity(addr_space)
                    }
                    ConstantTag::Trunc
                    | ConstantTag::Ptrtoint
                    | ConstantTag::Inttoptr
                    | ConstantTag::Bitcast
                    | ConstantTag::Addrspacecast => {
                        builder.constant_extra_data::<ConstantCast>(item.data).type_
                    }
                    ConstantTag::Getelementptr | ConstantTag::GetelementptrInbounds => {
                        let mut extra =
                            builder.constant_extra_data_trail::<ConstantGetElementPtr>(item.data);
                        let indices: Vec<Constant> = extra
                            .trail
                            .next(extra.data.info.indices_len as u32, builder);
                        let base_ty = extra.data.base.type_of(builder);
                        if !base_ty.is_vector(builder) {
                            for index in indices {
                                let index_ty = index.type_of(builder);
                                if !index_ty.is_vector(builder) {
                                    continue;
                                }
                                return index_ty.change_scalar_assume_capacity(base_ty, builder);
                            }
                        }
                        base_ty
                    }
                    ConstantTag::Add
                    | ConstantTag::AddNsw
                    | ConstantTag::AddNuw
                    | ConstantTag::Sub
                    | ConstantTag::SubNsw
                    | ConstantTag::SubNuw
                    // gleamx fix: no `shl` constant tag (see `ConstantTag`).
                    | ConstantTag::Xor => builder
                        .constant_extra_data::<ConstantBinary>(item.data)
                        .lhs
                        .type_of(builder),
                    ConstantTag::Asm
                    | ConstantTag::AsmSideeffect
                    | ConstantTag::AsmAlignstack
                    | ConstantTag::AsmSideeffectAlignstack
                    | ConstantTag::AsmInteldialect
                    | ConstantTag::AsmSideeffectInteldialect
                    | ConstantTag::AsmAlignstackInteldialect
                    | ConstantTag::AsmSideeffectAlignstackInteldialect
                    | ConstantTag::AsmUnwind
                    | ConstantTag::AsmSideeffectUnwind
                    | ConstantTag::AsmAlignstackUnwind
                    | ConstantTag::AsmSideeffectAlignstackUnwind
                    | ConstantTag::AsmInteldialectUnwind
                    | ConstantTag::AsmSideeffectInteldialectUnwind
                    | ConstantTag::AsmAlignstackInteldialectUnwind
                    | ConstantTag::AsmSideeffectAlignstackInteldialectUnwind => Type::PTR,
                }
            }
            ConstantUnwrapResult::Global(global) => {
                let addr_space = global.ptr_const(builder).addr_space;
                builder.ptr_type_assume_capacity(addr_space)
            }
        }
    }

    // zig: Builder.zig:8767 isZeroInit
    pub fn is_zero_init(self, builder: &Builder) -> bool {
        match self.unwrap() {
            ConstantUnwrapResult::Constant(constant) => {
                let item = builder.constant_items[constant as usize];
                match item.tag {
                    ConstantTag::PositiveInteger => {
                        let extra =
                            ConstantInteger::from_bits(builder.constant_limbs[item.data as usize]);
                        let start = item.data as usize + ConstantInteger::LIMBS;
                        let limbs = &builder.constant_limbs[start..][..extra.limbs_len as usize];
                        limbs == [0]
                    }
                    ConstantTag::Half | ConstantTag::Bfloat | ConstantTag::Float => item.data == 0,
                    ConstantTag::Double => {
                        let extra = builder.constant_extra_data::<ConstantDouble>(item.data);
                        extra.lo == 0 && extra.hi == 0
                    }
                    ConstantTag::Fp128 | ConstantTag::PpcFp128 => {
                        let extra = builder.constant_extra_data::<ConstantFp128>(item.data);
                        extra.lo_lo == 0 && extra.lo_hi == 0 && extra.hi_lo == 0 && extra.hi_hi == 0
                    }
                    ConstantTag::X86Fp80 => {
                        let extra = builder.constant_extra_data::<ConstantFp80>(item.data);
                        extra.lo_lo == 0 && extra.lo_hi == 0 && extra.hi == 0
                    }
                    ConstantTag::Vector => {
                        let mut extra =
                            builder.constant_extra_data_trail::<ConstantAggregate>(item.data);
                        let len = u32::try_from(extra.data.type_.aggregate_len(builder)).unwrap();
                        let vals: Vec<Constant> = extra.trail.next(len, builder);
                        for val in vals {
                            if !val.is_zero_init(builder) {
                                return false;
                            }
                        }
                        true
                    }
                    ConstantTag::Null | ConstantTag::Zeroinitializer => true,
                    _ => false,
                }
            }
            ConstantUnwrapResult::Global(_) => false,
        }
    }

    // zig: Builder.zig:8808 getBase
    pub fn get_base(self, builder: &Builder) -> GlobalIndex {
        let mut cur = self;
        loop {
            match cur.unwrap() {
                ConstantUnwrapResult::Constant(constant) => {
                    let item = builder.constant_items[constant as usize];
                    match item.tag {
                        ConstantTag::Ptrtoint | ConstantTag::Inttoptr | ConstantTag::Bitcast => {
                            cur = builder.constant_extra_data::<ConstantCast>(item.data).val;
                        }
                        ConstantTag::Getelementptr => {
                            cur = builder
                                .constant_extra_data::<ConstantGetElementPtr>(item.data)
                                .base;
                        }
                        ConstantTag::Add => {
                            let extra = builder.constant_extra_data::<ConstantBinary>(item.data);
                            let lhs_base = extra.lhs.get_base(builder);
                            let rhs_base = extra.rhs.get_base(builder);
                            return if lhs_base != GlobalIndex::NONE && rhs_base != GlobalIndex::NONE
                            {
                                GlobalIndex::NONE
                            } else if lhs_base != GlobalIndex::NONE {
                                lhs_base
                            } else {
                                rhs_base
                            };
                        }
                        ConstantTag::Sub => {
                            let extra = builder.constant_extra_data::<ConstantBinary>(item.data);
                            if extra.rhs.get_base(builder) != GlobalIndex::NONE {
                                return GlobalIndex::NONE;
                            }
                            cur = extra.lhs;
                        }
                        _ => return GlobalIndex::NONE,
                    }
                }
                ConstantUnwrapResult::Global(global) => match global.ptr_const(builder).kind {
                    GlobalKind::Alias(alias) => cur = alias.ptr_const(builder).aliasee,
                    GlobalKind::Variable(_) | GlobalKind::Function(_) => return global,
                    GlobalKind::Replaced(_) => unreachable!(),
                },
            }
        }
    }

    // zig: Builder.zig:8848 format
    pub(crate) fn format<W: std::fmt::Write + ?Sized>(
        data: &ConstantFormatData<'_>,
        w: &mut W,
    ) -> fmt::Result {
        let mut builder_ref = data.builder.borrow_mut();
        let builder: &mut Builder = &mut builder_ref;
        if data.flags.comma {
            if data.constant == Constant::NO_INIT {
                return Ok(());
            }
            w.write_char(',')?;
        }
        if data.flags.space {
            if data.constant == Constant::NO_INIT {
                return Ok(());
            }
            w.write_char(' ')?;
        }
        if data.flags.percent {
            let ty = data.constant.type_of(builder);
            Type::format(ty.fmt(builder, TypeFormatDataMode::Percent), w)?;
            w.write_char(' ')?;
        }
        assert!(data.constant != Constant::NO_INIT);
        if let Some(name) = data.constant.tag_name() {
            return w.write_str(name);
        }
        let percent = FormatFlags {
            percent: true,
            ..FormatFlags::default()
        };
        match data.constant.unwrap() {
            ConstantUnwrapResult::Constant(constant) => {
                let item = builder.constant_items[constant as usize];
                match item.tag {
                    tag @ (ConstantTag::PositiveInteger | ConstantTag::NegativeInteger) => {
                        let extra =
                            ConstantInteger::from_bits(builder.constant_limbs[item.data as usize]);
                        let start = item.data as usize + ConstantInteger::LIMBS;
                        let limbs = &builder.constant_limbs[start..][..extra.limbs_len as usize];
                        let positive = match tag {
                            ConstantTag::PositiveInteger => true,
                            ConstantTag::NegativeInteger => false,
                            _ => unreachable!(),
                        };
                        write_big_int_decimal(limbs, positive, w)?;
                    }
                    tag @ (ConstantTag::Half | ConstantTag::Bfloat) => write!(
                        w,
                        "0x{}{:04X}",
                        match tag {
                            ConstantTag::Half => 'H',
                            ConstantTag::Bfloat => 'R',
                            _ => unreachable!(),
                        },
                        item.data
                            >> match tag {
                                ConstantTag::Half => 0,
                                ConstantTag::Bfloat => 16,
                                _ => unreachable!(),
                            }
                    )?,
                    ConstantTag::Float => {
                        write!(w, "0x{:016X}", float_repr_to_double_repr(item.data))?
                    }
                    ConstantTag::Double => {
                        let extra = builder.constant_extra_data::<ConstantDouble>(item.data);
                        write!(w, "0x{:08X}{:08X}", extra.hi, extra.lo)?;
                    }
                    tag @ (ConstantTag::Fp128 | ConstantTag::PpcFp128) => {
                        let extra = builder.constant_extra_data::<ConstantFp128>(item.data);
                        write!(
                            w,
                            "0x{}{:08X}{:08X}{:08X}{:08X}",
                            match tag {
                                ConstantTag::Fp128 => 'L',
                                ConstantTag::PpcFp128 => 'M',
                                _ => unreachable!(),
                            },
                            extra.lo_hi,
                            extra.lo_lo,
                            extra.hi_hi,
                            extra.hi_lo,
                        )?;
                    }
                    ConstantTag::X86Fp80 => {
                        let extra = builder.constant_extra_data::<ConstantFp80>(item.data);
                        write!(
                            w,
                            "0xK{:04X}{:08X}{:08X}",
                            extra.hi, extra.lo_hi, extra.lo_lo
                        )?;
                    }
                    tag @ (ConstantTag::Null
                    | ConstantTag::None
                    | ConstantTag::Zeroinitializer
                    | ConstantTag::Undef
                    | ConstantTag::Poison) => w.write_str(tag.name())?,
                    tag @ (ConstantTag::Structure
                    | ConstantTag::PackedStructure
                    | ConstantTag::Array
                    | ConstantTag::Vector) => {
                        let mut extra =
                            builder.constant_extra_data_trail::<ConstantAggregate>(item.data);
                        let len = u32::try_from(extra.data.type_.aggregate_len(builder)).unwrap();
                        let vals: Vec<Constant> = extra.trail.next(len, builder);
                        w.write_str(match tag {
                            ConstantTag::Structure => "{ ",
                            ConstantTag::PackedStructure => "<{ ",
                            ConstantTag::Array => "[",
                            ConstantTag::Vector => "<",
                            _ => unreachable!(),
                        })?;
                        for (index, val) in vals.into_iter().enumerate() {
                            if index > 0 {
                                w.write_str(", ")?;
                            }
                            put!(w; val.fmt(builder, percent))?;
                        }
                        w.write_str(match tag {
                            ConstantTag::Structure => " }",
                            ConstantTag::PackedStructure => " }>",
                            ConstantTag::Array => "]",
                            ConstantTag::Vector => ">",
                            _ => unreachable!(),
                        })?;
                    }
                    ConstantTag::Splat => {
                        let extra = builder.constant_extra_data::<ConstantSplat>(item.data);
                        let len = extra.type_.vector_len(builder);
                        w.write_char('<')?;
                        for index in 0..len {
                            if index > 0 {
                                w.write_str(", ")?;
                            }
                            put!(w; extra.value.fmt(builder, percent))?;
                        }
                        w.write_char('>')?;
                    }
                    ConstantTag::String => {
                        put!(w; "c", String(item.data).fmt_q(builder))?;
                    }
                    tag @ ConstantTag::Blockaddress => {
                        let extra = builder.constant_extra_data::<ConstantBlockAddress>(item.data);
                        let function = extra.function.ptr_const(builder);
                        let global = function.global;
                        let block = extra.block.to_inst(function);
                        put!(w; tag.name(), "(", global.fmt(builder), ", ")?;
                        put!(w; block.fmt(extra.function, builder, FormatFlags::default()), ")")?;
                    }
                    tag @ (ConstantTag::DsoLocalEquivalent | ConstantTag::NoCfi) => {
                        let function = FunctionIndex(item.data);
                        put!(w; tag.name(), " ", function.ptr_const(builder).global.fmt(builder))?;
                    }
                    tag @ (ConstantTag::Trunc
                    | ConstantTag::Ptrtoint
                    | ConstantTag::Inttoptr
                    | ConstantTag::Bitcast
                    | ConstantTag::Addrspacecast) => {
                        let extra = builder.constant_extra_data::<ConstantCast>(item.data);
                        put!(w; tag.name(), " (", extra.val.fmt(builder, percent))?;
                        put!(
                            w;
                            " to ",
                            extra.type_.fmt(builder, TypeFormatDataMode::Percent),
                            ")",
                        )?;
                    }
                    tag @ (ConstantTag::Getelementptr | ConstantTag::GetelementptrInbounds) => {
                        let mut extra =
                            builder.constant_extra_data_trail::<ConstantGetElementPtr>(item.data);
                        let indices: Vec<Constant> = extra
                            .trail
                            .next(extra.data.info.indices_len as u32, builder);
                        w.write_str(tag.name())?;
                        // gleamx fix: LLVM 22 prints `inrange(start, end)` after the flags.
                        if let Some(range) = ConstantGetElementPtr::in_range(item.data, builder) {
                            put!(w; " inrange(", range.start, ", ", range.end, ")")?;
                        }
                        put!(
                            w;
                            " (",
                            extra.data.type_.fmt(builder, TypeFormatDataMode::Percent),
                            ", ",
                        )?;
                        put!(w; extra.data.base.fmt(builder, percent))?;
                        for index in indices {
                            put!(w; ", ", index.fmt(builder, percent))?;
                        }
                        w.write_char(')')?;
                    }
                    tag @ (ConstantTag::Add
                    | ConstantTag::AddNsw
                    | ConstantTag::AddNuw
                    | ConstantTag::Sub
                    | ConstantTag::SubNsw
                    | ConstantTag::SubNuw
                    // gleamx fix: no `shl` constant tag (see `ConstantTag`).
                    | ConstantTag::Xor) => {
                        let extra = builder.constant_extra_data::<ConstantBinary>(item.data);
                        put!(w; tag.name(), " (", extra.lhs.fmt(builder, percent), ", ")?;
                        put!(w; extra.rhs.fmt(builder, percent), ")")?;
                    }
                    tag @ (ConstantTag::Asm
                    | ConstantTag::AsmSideeffect
                    | ConstantTag::AsmAlignstack
                    | ConstantTag::AsmSideeffectAlignstack
                    | ConstantTag::AsmInteldialect
                    | ConstantTag::AsmSideeffectInteldialect
                    | ConstantTag::AsmAlignstackInteldialect
                    | ConstantTag::AsmSideeffectAlignstackInteldialect
                    | ConstantTag::AsmUnwind
                    | ConstantTag::AsmSideeffectUnwind
                    | ConstantTag::AsmAlignstackUnwind
                    | ConstantTag::AsmSideeffectAlignstackUnwind
                    | ConstantTag::AsmInteldialectUnwind
                    | ConstantTag::AsmSideeffectInteldialectUnwind
                    | ConstantTag::AsmAlignstackInteldialectUnwind
                    | ConstantTag::AsmSideeffectAlignstackInteldialectUnwind) => {
                        let extra = builder.constant_extra_data::<ConstantAssembly>(item.data);
                        put!(
                            w;
                            tag.name(),
                            " ",
                            extra.assembly.fmt_q(builder),
                            ", ",
                            extra.constraints.fmt_q(builder),
                        )?;
                    }
                }
            }
            ConstantUnwrapResult::Global(global) => put!(w; global.fmt(builder))?,
        }
        Ok(())
    }

    /// `std.enums.tagName(Constant, self)`: the name of a named tag, or `None`.
    fn tag_name(self) -> Option<&'static str> {
        match self {
            Constant::FALSE => Some("false"),
            Constant::TRUE => Some("true"),
            Constant::ZERO => Some("0"),
            Constant::ONE => Some("1"),
            Constant::NONE => Some("none"),
            Constant::NO_INIT => Some("no_init"),
            _ => None,
        }
    }

    // zig: Builder.zig:9114 fmt
    pub fn fmt(self, builder: &mut Builder, flags: FormatFlags) -> ConstantFormatData<'_> {
        ConstantFormatData {
            constant: self,
            builder: RefCell::new(builder),
            flags,
        }
    }
}

/// `Constant.FormatData`. Upstream holds a mutable `*Builder` (formatting may
/// intern types via `typeOf`); `Display` only gets `&self`, so the builder sits
/// in a `RefCell`.
#[derive(Debug)]
pub struct ConstantFormatData<'a> {
    pub constant: Constant,
    pub builder: RefCell<&'a mut Builder>,
    pub flags: FormatFlags,
}

impl fmt::Display for ConstantFormatData<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Constant::format(self, f)
    }
}

/// The result of `Value.unwrap`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ValueUnwrapResult {
    Instruction(FunctionInstructionIndex),
    Constant(Constant),
    Metadata(Metadata),
}

impl Value {
    // zig: Builder.zig:9134 unwrap
    pub fn unwrap(self) -> ValueUnwrapResult {
        if self.0 < Value::FIRST_CONSTANT {
            ValueUnwrapResult::Instruction(FunctionInstructionIndex(self.0))
        } else if self.0 < Value::FIRST_METADATA {
            ValueUnwrapResult::Constant(Constant(self.0 - Value::FIRST_CONSTANT))
        } else {
            ValueUnwrapResult::Metadata(Metadata::from_bits(self.0 - Value::FIRST_METADATA))
        }
    }

    /// Takes `&mut WipFunction` (upstream: `*const WipFunction`, whose
    /// `builder` field is a mutable pointer) because computing the type may
    /// intern it in `wip.builder`.
    // zig: Builder.zig:9147 typeOfWip
    pub fn type_of_wip(self, wip: &mut WipFunction<'_>) -> Type {
        match self.unwrap() {
            ValueUnwrapResult::Instruction(instruction) => instruction.type_of_wip(wip),
            ValueUnwrapResult::Constant(constant) => constant.type_of(wip.builder),
            ValueUnwrapResult::Metadata(_) => Type::METADATA,
        }
    }

    // zig: Builder.zig:9155 typeOf
    pub fn type_of(self, function: FunctionIndex, builder: &mut Builder) -> Type {
        match self.unwrap() {
            ValueUnwrapResult::Instruction(instruction) => instruction.type_of(function, builder),
            ValueUnwrapResult::Constant(constant) => constant.type_of(builder),
            ValueUnwrapResult::Metadata(_) => Type::METADATA,
        }
    }

    // zig: Builder.zig:9163 toConst
    pub fn to_const(self) -> Option<Constant> {
        match self.unwrap() {
            ValueUnwrapResult::Instruction(_) | ValueUnwrapResult::Metadata(_) => None,
            ValueUnwrapResult::Constant(constant) => Some(constant),
        }
    }

    // zig: Builder.zig:9176 format
    pub(crate) fn format<W: std::fmt::Write + ?Sized>(
        data: &ValueFormatData<'_>,
        w: &mut W,
    ) -> fmt::Result {
        let mut builder_ref = data.builder.borrow_mut();
        let builder: &mut Builder = &mut builder_ref;
        match data.value.unwrap() {
            ValueUnwrapResult::Instruction(instruction) => FunctionInstructionIndex::format(
                &FunctionInstructionIndexFormatData {
                    instruction,
                    function: data.function,
                    builder: RefCell::new(builder),
                    flags: data.flags,
                },
                w,
            ),
            ValueUnwrapResult::Constant(constant) => Constant::format(
                &ConstantFormatData {
                    constant,
                    builder: RefCell::new(builder),
                    flags: data.flags,
                },
                w,
            ),
            ValueUnwrapResult::Metadata(_) => unreachable!(),
        }
    }

    // zig: Builder.zig:9192 fmt
    pub fn fmt(
        self,
        function: FunctionIndex,
        builder: &mut Builder,
        flags: FormatFlags,
    ) -> ValueFormatData<'_> {
        ValueFormatData {
            value: self,
            function,
            builder: RefCell::new(builder),
            flags,
        }
    }
}

/// `Value.FormatData`. See [`ConstantFormatData`] for the `RefCell`.
#[derive(Debug)]
pub struct ValueFormatData<'a> {
    pub value: Value,
    pub function: FunctionIndex,
    pub builder: RefCell<&'a mut Builder>,
    pub flags: FormatFlags,
}

impl fmt::Display for ValueFormatData<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Value::format(self, f)
    }
}

/// The result of `getOrPutConstantNoExtraAssumeCapacity`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct GetOrPutConstantNoExtraAssumeCapacityResult {
    pub new: bool,
    pub constant: Constant,
}

/// The result of `getOrPutConstantAggregateAssumeCapacity`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct GetOrPutConstantAggregateAssumeCapacityResult {
    pub new: bool,
    pub constant: Constant,
}

/// `ConstantExtraDataTrail`: the data stored after a constant's extra struct.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ConstantExtraDataTrail {
    pub index: ConstantItemExtraIndex,
}

impl ConstantExtraDataTrail {
    /// The next `len` raw words, writable in place (convert with [`ExtraWord`]).
    // zig: Builder.zig:13277 nextMut
    #[allow(dead_code)] // Unused upstream as well; ported like every other fn.
    pub(crate) fn next_mut<'a>(&mut self, len: u32, builder: &'a mut Builder) -> &'a mut [u32] {
        let mut trail = ExtraDataTrail { index: self.index };
        let items = trail.next_mut(len, &mut builder.constant_extra);
        self.index = trail.index;
        items
    }

    // zig: Builder.zig:13283 next
    pub(crate) fn next<T: ExtraWord>(&mut self, len: u32, builder: &Builder) -> Vec<T> {
        let mut trail = ExtraDataTrail { index: self.index };
        let items = trail.next(len, &builder.constant_extra);
        self.index = trail.index;
        items
    }
}

/// Writes `std.math.big.int.Const{ .limbs = limbs, .positive = positive }`
/// in decimal, like [`format_big_int_decimal`] but without allocating when
/// the magnitude fits in 64 bits.
pub(crate) fn write_big_int_decimal<W: std::fmt::Write + ?Sized>(
    limbs: &[u64],
    positive: bool,
    w: &mut W,
) -> fmt::Result {
    match *limbs {
        [limb] => {
            if !positive && limb != 0 {
                w.write_char('-')?;
            }
            write_int(w, limb)
        }
        _ => w.write_str(&format_big_int_decimal(limbs, positive)),
    }
}

/// `std.math.big.int.Const{ .limbs = limbs, .positive = positive }.toStringAlloc(_, 10, _)`:
/// the decimal text of a big integer given as little-endian 64-bit magnitude
/// limbs. Zero prints as `0` whatever its sign.
pub(crate) fn format_big_int_decimal(limbs: &[u64], positive: bool) -> std::string::String {
    let magnitude = num_bigint::BigUint::from_slice(
        &limbs
            .iter()
            .flat_map(|&limb| [limb as u32, (limb >> 32) as u32])
            .collect::<Vec<u32>>(),
    );
    let sign = if positive { Sign::Plus } else { Sign::Minus };
    BigInt::from_biguint(sign, magnitude).to_string()
}

/// The `.float` case of `Constant.format`: re-encodes the bits of an `f32`
/// as the bits of the `f64` with the same value (LLVM prints `float`
/// constants as doubles). Denormals are normalized; infinities and NaNs keep
/// their mantissa bits.
fn float_repr_to_double_repr(bits: u32) -> u64 {
    // `Float.Repr(f32)`: mantissa u23, exponent u8, sign u1.
    let mantissa = bits & 0x7f_ffff;
    let exponent = (bits >> 23) & 0xff;
    let sign = bits >> 31;
    // `@clz(repr.mantissa)` counts within the 23-bit field.
    let denormal_shift: u32 = match exponent {
        0 => (mantissa.leading_zeros() - (32 - 23)) + 1,
        _ => 0,
    };
    // `std.math.shl(Mantissa64, ...)`: shifting by the bit count or more gives
    // zero, and bits shifted past bit 51 are truncated.
    let shift = 52 - 23 + denormal_shift;
    let mantissa64: u64 = if shift >= 52 {
        0
    } else {
        ((mantissa as u64) << shift) & ((1 << 52) - 1)
    };
    let exponent64: u64 = match exponent {
        0 => {
            if mantissa > 0 {
                // `floatExponentMin(f32) + floatExponentMax(f64)` is -126 + 1023.
                (897 - denormal_shift) as u64
            } else {
                0
            }
        }
        0xff => 0x7ff,
        // `floatExponentMax(f64) - floatExponentMax(f32)` is 1023 - 127.
        _ => exponent as u64 + (1023 - 127),
    };
    (sign as u64) << 63 | exponent64 << 52 | mantissa64
}

/// Zig's normalized view of a big integer (`std.math.big.int.Const`): sign
/// plus little-endian 64-bit magnitude limbs with no leading zero limbs, and
/// zero represented by the single limb `[0]` (always positive).
fn constant_zig_big_int_parts(value: &BigInt) -> (bool, Vec<u64>) {
    let (sign, mut limbs) = value.to_u64_digits();
    if limbs.is_empty() {
        limbs.push(0);
    }
    (sign != Sign::Minus, limbs)
}

/// `value.fitsInTwosComp(signedness, bits)`.
fn constant_big_int_fits_in_twos_comp(value: &BigInt, signed: bool, bits: u32) -> bool {
    if value.sign() == Sign::NoSign {
        return true;
    }
    let one = BigInt::from(1u8);
    if signed {
        if bits == 0 {
            return false;
        }
        let bound = &one << (bits - 1);
        let min = -&bound;
        value >= &min && value < &bound
    } else {
        value.sign() == Sign::Plus && *value < (&one << bits)
    }
}

/// `Mutable.truncate(value, .signed, bits)`: the signed `bits`-bit two's
/// complement interpretation of `value`'s low `bits` bits.
fn constant_big_int_truncate_signed(value: &BigInt, bits: u32) -> BigInt {
    if bits == 0 {
        return BigInt::from(0u8);
    }
    let one = BigInt::from(1u8);
    let modulus = &one << bits;
    let mut low = value % &modulus;
    if low.sign() == Sign::Minus {
        low += &modulus;
    }
    if low >= (&one << (bits - 1)) {
        low -= &modulus;
    }
    low
}

/// The canonical value `bigIntConstAssumeCapacity` interns for `value` at
/// `bits` bits: signed values pass through, values that only fit unsigned are
/// reinterpreted as signed.
fn constant_canonical_big_int(value: &BigInt, bits: u32) -> BigInt {
    let canonical_value = if constant_big_int_fits_in_twos_comp(value, true, bits) {
        value.clone()
    } else {
        assert!(constant_big_int_fits_in_twos_comp(value, false, bits));
        constant_big_int_truncate_signed(value, bits)
    };
    assert!(constant_big_int_fits_in_twos_comp(
        &canonical_value,
        true,
        bits
    ));
    canonical_value
}

/// The `value: anytype` of `intConst`/`intValue`: a Rust integer, kept as a
/// sign and a 128-bit magnitude (Zig's stack-allocated `big.int.Mutable`), or
/// a big integer.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum IntConstValue {
    Small { negative: bool, magnitude: u128 },
    Big(BigInt),
}

macro_rules! int_const_value_from_unsigned {
    ($($t:ty),*) => {$(
        impl From<$t> for IntConstValue {
            fn from(value: $t) -> Self {
                IntConstValue::Small {
                    negative: false,
                    magnitude: value as u128,
                }
            }
        }
    )*};
}

macro_rules! int_const_value_from_signed {
    ($($t:ty),*) => {$(
        impl From<$t> for IntConstValue {
            fn from(value: $t) -> Self {
                IntConstValue::Small {
                    negative: value < 0,
                    magnitude: (value as i128).unsigned_abs(),
                }
            }
        }
    )*};
}

int_const_value_from_unsigned!(u8, u16, u32, u64, u128, usize);
int_const_value_from_signed!(i8, i16, i32, i64, i128, isize);

impl From<BigInt> for IntConstValue {
    fn from(value: BigInt) -> Self {
        IntConstValue::Big(value)
    }
}

impl From<num_bigint::BigUint> for IntConstValue {
    fn from(value: num_bigint::BigUint) -> Self {
        IntConstValue::Big(value.into())
    }
}

/// `constant_canonical_big_int` followed by `constant_zig_big_int_parts` for
/// a value given as sign and 128-bit magnitude, without heap allocation:
/// returns `positive` and the canonical value's limbs (`[0]` for zero) with
/// their count.
fn constant_canonical_small_int(
    negative: bool,
    magnitude: u128,
    bits: u32,
) -> (bool, [u64; 2], usize) {
    // `fitsInTwosComp(.signed, bits)`.
    let fits_signed = magnitude == 0
        || (bits != 0
            && (bits > 128
                || if negative {
                    magnitude <= 1u128 << (bits - 1)
                } else {
                    magnitude < 1u128 << (bits - 1)
                }));
    let (positive, magnitude) = if fits_signed {
        (!negative || magnitude == 0, magnitude)
    } else {
        // `fitsInTwosComp(.unsigned, bits)`; then `truncate(.signed, bits)`
        // of a value in `[2^(bits-1), 2^bits)` is `value - 2^bits`, so
        // `bits <= 128` here.
        assert!(!negative && (bits >= 128 || magnitude < 1u128 << bits));
        let complement = if bits == 128 {
            magnitude.wrapping_neg()
        } else {
            (1u128 << bits) - magnitude
        };
        (false, complement)
    };
    let limbs = [magnitude as u64, (magnitude >> 64) as u64];
    let len = if limbs[1] == 0 { 1 } else { 2 };
    (positive, limbs, len)
}

/// The local `VectorInfo` struct of `gepConstAssumeCapacity`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct GepConstVectorInfo {
    kind: TypeVectorKind,
    len: u32,
}

impl GepConstVectorInfo {
    /// `VectorInfo.init`.
    fn init(vector_ty: Type, builder: &Builder) -> GepConstVectorInfo {
        GepConstVectorInfo {
            kind: vector_ty.vector_kind(builder),
            len: vector_ty.vector_len(builder),
        }
    }
}

impl Builder {
    /// A Rust integer takes the allocation-free path
    /// ([`IntConstValue::Small`]), like upstream's stack-allocated limbs; a
    /// [`BigInt`] goes through [`Builder::big_int_const`].
    // zig: Builder.zig:10560 intConst
    pub fn int_const(&mut self, ty: Type, value: impl Into<IntConstValue>) -> Constant {
        match value.into() {
            IntConstValue::Small {
                negative,
                magnitude,
            } => {
                self.constant_map.ensure_unused_capacity(1);
                self.constant_items.reserve(1);
                self.constant_limbs.reserve(ConstantInteger::LIMBS + 2);
                self.small_int_const_assume_capacity(ty, negative, magnitude)
            }
            IntConstValue::Big(int_value) => self.big_int_const(ty, &int_value),
        }
    }

    // zig: Builder.zig:10576 intValue
    pub fn int_value(&mut self, ty: Type, value: impl Into<IntConstValue>) -> Value {
        self.int_const(ty, value).to_value()
    }

    // zig: Builder.zig:10580 bigIntConst
    pub fn big_int_const(&mut self, ty: Type, value: &BigInt) -> Constant {
        self.constant_map.ensure_unused_capacity(1);
        self.constant_items.reserve(1);
        let limbs_len = value.magnitude().iter_u64_digits().len().max(1);
        self.constant_limbs
            .reserve(ConstantInteger::LIMBS + limbs_len);
        self.big_int_const_assume_capacity(ty, value)
    }

    // zig: Builder.zig:10587 bigIntValue
    pub fn big_int_value(&mut self, ty: Type, value: &BigInt) -> Value {
        self.big_int_const(ty, value).to_value()
    }

    /// `fpConst` for a `comptime_float` that is exactly an `f64` (the common
    /// case: every `f64` is an `f128`). The conversion to `ty` rounds to
    /// nearest, ties to even, exactly as Zig coerces the `comptime_float`;
    /// see [`Builder::fp_const_f128`] for values that need `f128` precision
    /// and [`Builder::fp_const_bits`] for a constant given by its bits.
    // zig: Builder.zig:10591 fpConst
    pub fn fp_const(&mut self, ty: Type, val: f64) -> Constant {
        self.fp_const_f128(ty, ComptimeFloat::from_f64(val))
    }

    // zig: Builder.zig:10604 fpValue
    pub fn fp_value(&mut self, ty: Type, value: f64) -> Value {
        self.fp_const(ty, value).to_value()
    }

    /// `fpConst` with Zig's full `comptime_float` precision: `val` is an
    /// `f128` ([`ComptimeFloat::parse`] reads a Zig float literal into one,
    /// as Zig does), coerced to `ty` by `@floatCast` (to nearest, ties to
    /// even): `half`, `bfloat` (through `f32`, as `bfloatConst` takes an
    /// `f32`), `float`, `double`, `fp128` (exact), `x86_fp80`, and
    /// `ppc_fp128` as `.{ @as(f64, val), -0.0 }`.
    pub fn fp_const_f128(&mut self, ty: Type, val: ComptimeFloat) -> Constant {
        match ty {
            Type::HALF => self.half_const(val.to_f16_bits()),
            Type::BFLOAT => self.bfloat_const(val.to_f32()),
            Type::FLOAT => self.float_const(val.to_f32()),
            Type::DOUBLE => self.double_const(val.to_f64()),
            Type::FP128 => self.fp128_const(val.to_bits()),
            Type::X86_FP80 => self.x86_fp80_const(val.to_f80_bits()),
            Type::PPC_FP128 => self.ppc_fp128_const([val.to_f64(), -0.0]),
            _ => unreachable!(),
        }
    }

    /// [`Builder::fp_const_f128`] as a value.
    pub fn fp_value_f128(&mut self, ty: Type, value: ComptimeFloat) -> Value {
        self.fp_const_f128(ty, value).to_value()
    }

    /// A float constant of type `ty` given exactly by the target format's
    /// bits, in the low bits of `bits`: binary16 for `half`, the 16
    /// `bfloat` bits (the top half of the `f32` that `bfloatConst` takes),
    /// binary32 for `float`, binary64 for `double`, binary128 for `fp128`,
    /// the 80 x87 extended-precision bits (explicit integer bit included)
    /// for `x86_fp80`, and for `ppc_fp128` the 128 bits of Zig's `[2]f64`
    /// operand of `ppc_fp128Const`, first element in the low 64 bits (as
    /// `@bitCast` on a little-endian host). Bits above the format's width
    /// must be zero.
    pub fn fp_const_bits(&mut self, ty: Type, bits: u128) -> Constant {
        let width = match ty {
            Type::HALF | Type::BFLOAT => 16,
            Type::FLOAT => 32,
            Type::DOUBLE => 64,
            Type::X86_FP80 => 80,
            Type::FP128 | Type::PPC_FP128 => 128,
            _ => unreachable!(),
        };
        assert!(width == 128 || bits >> width == 0);
        match ty {
            Type::HALF => self.half_const(bits as u16),
            Type::BFLOAT => self.bfloat_const(f32::from_bits((bits as u32) << 16)),
            Type::FLOAT => self.float_const(f32::from_bits(bits as u32)),
            Type::DOUBLE => self.double_const(f64::from_bits(bits as u64)),
            Type::FP128 => self.fp128_const(bits),
            Type::X86_FP80 => self.x86_fp80_const(bits),
            Type::PPC_FP128 => self.ppc_fp128_const([
                f64::from_bits(bits as u64),
                f64::from_bits((bits >> 64) as u64),
            ]),
            _ => unreachable!(),
        }
    }

    /// [`Builder::fp_const_bits`] as a value.
    pub fn fp_value_bits(&mut self, ty: Type, bits: u128) -> Value {
        self.fp_const_bits(ty, bits).to_value()
    }

    // zig: Builder.zig:10608 nanConst
    pub fn nan_const(&mut self, ty: Type) -> Constant {
        match ty {
            Type::HALF => self.half_const(0x7e00),
            Type::BFLOAT => self.bfloat_const(f32::from_bits(0x7fc0_0000)),
            Type::FLOAT => self.float_const(f32::from_bits(0x7fc0_0000)),
            Type::DOUBLE => self.double_const(f64::from_bits(0x7ff8_0000_0000_0000)),
            Type::FP128 => self.fp128_const(0x7fff_8000_0000_0000_0000_0000_0000_0000),
            Type::X86_FP80 => self.x86_fp80_const(0x7fff_c000_0000_0000_0000),
            // zig: reference/Builder.zig:11267 nanConst (Roc addition: both halves NaN)
            Type::PPC_FP128 => self.ppc_fp128_const([f64::from_bits(0x7ff8_0000_0000_0000); 2]),
            _ => unreachable!(),
        }
    }

    // zig: Builder.zig:10621 nanValue
    pub fn nan_value(&mut self, ty: Type) -> Value {
        self.nan_const(ty).to_value()
    }

    /// `val: f16`, passed as its IEEE binary16 bits (exact).
    // zig: Builder.zig:10625 halfConst
    pub fn half_const(&mut self, val: u16) -> Constant {
        self.ensure_unused_constant_capacity::<NoExtra>(1, 0);
        self.half_const_assume_capacity(val)
    }

    /// `value: f16`, passed as its IEEE binary16 bits.
    // zig: Builder.zig:10630 halfValue
    pub fn half_value(&mut self, value: u16) -> Value {
        self.half_const(value).to_value()
    }

    /// `val` must be exactly a `bfloat` (its low 16 bits zero); the
    /// constant is that value. [`Builder::fp_const_bits`] takes the 16
    /// `bfloat` bits instead.
    // zig: Builder.zig:10634 bfloatConst
    pub fn bfloat_const(&mut self, val: f32) -> Constant {
        self.ensure_unused_constant_capacity::<NoExtra>(1, 0);
        self.bfloat_const_assume_capacity(val)
    }

    // zig: Builder.zig:10639 bfloatValue
    pub fn bfloat_value(&mut self, value: f32) -> Value {
        self.bfloat_const(value).to_value()
    }

    /// Exact: the constant is `val` (any `f32` bit pattern, NaN payloads
    /// included).
    // zig: Builder.zig:10643 floatConst
    pub fn float_const(&mut self, val: f32) -> Constant {
        self.ensure_unused_constant_capacity::<NoExtra>(1, 0);
        self.float_const_assume_capacity(val)
    }

    // zig: Builder.zig:10648 floatValue
    pub fn float_value(&mut self, value: f32) -> Value {
        self.float_const(value).to_value()
    }

    /// Exact: the constant is `val` (any `f64` bit pattern, NaN payloads
    /// included).
    // zig: Builder.zig:10652 doubleConst
    pub fn double_const(&mut self, val: f64) -> Constant {
        self.ensure_unused_constant_capacity::<ConstantDouble>(1, 0);
        self.double_const_assume_capacity(val)
    }

    // zig: Builder.zig:10657 doubleValue
    pub fn double_value(&mut self, value: f64) -> Value {
        self.double_const(value).to_value()
    }

    /// `val: f128`, passed as its IEEE binary128 bits (exact).
    // zig: Builder.zig:10661 fp128Const
    pub fn fp128_const(&mut self, val: u128) -> Constant {
        self.ensure_unused_constant_capacity::<ConstantFp128>(1, 0);
        self.fp128_const_assume_capacity(val)
    }

    /// `value: f128`, passed as its IEEE binary128 bits.
    // zig: Builder.zig:10666 fp128Value
    pub fn fp128_value(&mut self, value: u128) -> Value {
        self.fp128_const(value).to_value()
    }

    /// `val: f80`, passed as its x87 extended-precision bits (low 80 bits,
    /// explicit integer bit included; exact).
    // zig: Builder.zig:10670 x86_fp80Const
    pub fn x86_fp80_const(&mut self, val: u128) -> Constant {
        self.ensure_unused_constant_capacity::<ConstantFp80>(1, 0);
        self.x86_fp80_const_assume_capacity(val)
    }

    /// `value: f80`, passed as its x87 extended-precision bits (low 80 bits).
    // zig: Builder.zig:10675 x86_fp80Value
    pub fn x86_fp80_value(&mut self, value: u128) -> Value {
        self.x86_fp80_const(value).to_value()
    }

    /// Exact: `val` is the double-double pair, high part first, as in Zig's
    /// `[2]f64` operand.
    // zig: Builder.zig:10679 ppc_fp128Const
    pub fn ppc_fp128_const(&mut self, val: [f64; 2]) -> Constant {
        self.ensure_unused_constant_capacity::<ConstantFp128>(1, 0);
        self.ppc_fp128_const_assume_capacity(val)
    }

    // zig: Builder.zig:10684 ppc_fp128Value
    pub fn ppc_fp128_value(&mut self, value: [f64; 2]) -> Value {
        self.ppc_fp128_const(value).to_value()
    }

    // zig: Builder.zig:10688 nullConst
    pub fn null_const(&mut self, ty: Type) -> Constant {
        self.ensure_unused_constant_capacity::<NoExtra>(1, 0);
        self.null_const_assume_capacity(ty)
    }

    // zig: Builder.zig:10693 nullValue
    pub fn null_value(&mut self, ty: Type) -> Value {
        self.null_const(ty).to_value()
    }

    // zig: Builder.zig:10697 noneConst
    pub fn none_const(&mut self, ty: Type) -> Constant {
        self.ensure_unused_constant_capacity::<NoExtra>(1, 0);
        self.none_const_assume_capacity(ty)
    }

    // zig: Builder.zig:10702 noneValue
    pub fn none_value(&mut self, ty: Type) -> Value {
        self.none_const(ty).to_value()
    }

    // zig: Builder.zig:10706 structConst
    pub fn struct_const(&mut self, ty: Type, vals: &[Constant]) -> Constant {
        self.ensure_unused_constant_capacity::<ConstantAggregate>(1, vals.len());
        self.struct_const_assume_capacity(ty, vals)
    }

    // zig: Builder.zig:10711 structValue
    pub fn struct_value(&mut self, ty: Type, vals: &[Constant]) -> Value {
        self.struct_const(ty, vals).to_value()
    }

    // zig: Builder.zig:10715 arrayConst
    pub fn array_const(&mut self, ty: Type, vals: &[Constant]) -> Constant {
        self.ensure_unused_constant_capacity::<ConstantAggregate>(1, vals.len());
        self.array_const_assume_capacity(ty, vals)
    }

    // zig: Builder.zig:10720 arrayValue
    pub fn array_value(&mut self, ty: Type, vals: &[Constant]) -> Value {
        self.array_const(ty, vals).to_value()
    }

    // zig: Builder.zig:10724 stringConst
    pub fn string_const(&mut self, val: String) -> Constant {
        self.ensure_unused_type_capacity::<TypeArray>(1, 0);
        self.ensure_unused_constant_capacity::<NoExtra>(1, 0);
        self.string_const_assume_capacity(val)
    }

    // zig: Builder.zig:10730 stringValue
    pub fn string_value(&mut self, val: String) -> Value {
        self.string_const(val).to_value()
    }

    // zig: Builder.zig:10734 vectorConst
    pub fn vector_const(&mut self, ty: Type, vals: &[Constant]) -> Constant {
        self.ensure_unused_constant_capacity::<ConstantAggregate>(1, vals.len());
        self.vector_const_assume_capacity(ty, vals)
    }

    // zig: Builder.zig:10739 vectorValue
    pub fn vector_value(&mut self, ty: Type, vals: &[Constant]) -> Value {
        self.vector_const(ty, vals).to_value()
    }

    // zig: Builder.zig:10743 splatConst
    pub fn splat_const(&mut self, ty: Type, val: Constant) -> Constant {
        self.ensure_unused_constant_capacity::<ConstantSplat>(1, 0);
        self.splat_const_assume_capacity(ty, val)
    }

    // zig: Builder.zig:10748 splatValue
    pub fn splat_value(&mut self, ty: Type, val: Constant) -> Value {
        self.splat_const(ty, val).to_value()
    }

    // zig: Builder.zig:10752 zeroInitConst
    pub fn zero_init_const(&mut self, ty: Type) -> Constant {
        self.ensure_unused_constant_capacity::<ConstantFp128>(1, 0);
        // `calcLimbLen(0)` is one limb.
        self.constant_limbs.reserve(ConstantInteger::LIMBS + 1);
        self.zero_init_const_assume_capacity(ty)
    }

    // zig: Builder.zig:10761 zeroInitValue
    pub fn zero_init_value(&mut self, ty: Type) -> Value {
        self.zero_init_const(ty).to_value()
    }

    // zig: Builder.zig:10765 undefConst
    pub fn undef_const(&mut self, ty: Type) -> Constant {
        self.ensure_unused_constant_capacity::<NoExtra>(1, 0);
        self.undef_const_assume_capacity(ty)
    }

    // zig: Builder.zig:10770 undefValue
    pub fn undef_value(&mut self, ty: Type) -> Value {
        self.undef_const(ty).to_value()
    }

    // zig: Builder.zig:10774 poisonConst
    pub fn poison_const(&mut self, ty: Type) -> Constant {
        self.ensure_unused_constant_capacity::<NoExtra>(1, 0);
        self.poison_const_assume_capacity(ty)
    }

    // zig: Builder.zig:10779 poisonValue
    pub fn poison_value(&mut self, ty: Type) -> Value {
        self.poison_const(ty).to_value()
    }

    // zig: Builder.zig:10783 blockAddrConst
    pub fn block_addr_const(
        &mut self,
        function: FunctionIndex,
        block: FunctionBlockIndex,
    ) -> Constant {
        self.ensure_unused_constant_capacity::<ConstantBlockAddress>(1, 0);
        self.block_addr_const_assume_capacity(function, block)
    }

    // zig: Builder.zig:10792 blockAddrValue
    pub fn block_addr_value(
        &mut self,
        function: FunctionIndex,
        block: FunctionBlockIndex,
    ) -> Value {
        self.block_addr_const(function, block).to_value()
    }

    // zig: Builder.zig:10800 dsoLocalEquivalentConst
    pub fn dso_local_equivalent_const(&mut self, function: FunctionIndex) -> Constant {
        self.ensure_unused_constant_capacity::<NoExtra>(1, 0);
        self.dso_local_equivalent_const_assume_capacity(function)
    }

    // zig: Builder.zig:10805 dsoLocalEquivalentValue
    pub fn dso_local_equivalent_value(&mut self, function: FunctionIndex) -> Value {
        self.dso_local_equivalent_const(function).to_value()
    }

    // zig: Builder.zig:10809 noCfiConst
    pub fn no_cfi_const(&mut self, function: FunctionIndex) -> Constant {
        self.ensure_unused_constant_capacity::<NoExtra>(1, 0);
        self.no_cfi_const_assume_capacity(function)
    }

    // zig: Builder.zig:10814 noCfiValue
    pub fn no_cfi_value(&mut self, function: FunctionIndex) -> Value {
        self.no_cfi_const(function).to_value()
    }

    // zig: Builder.zig:10818 convConst
    pub fn conv_const(&mut self, val: Constant, ty: Type) -> Constant {
        self.ensure_unused_constant_capacity::<ConstantCast>(1, 0);
        self.conv_const_assume_capacity(val, ty)
    }

    // zig: Builder.zig:10827 convValue
    pub fn conv_value(&mut self, val: Constant, ty: Type) -> Value {
        self.conv_const(val, ty).to_value()
    }

    // zig: Builder.zig:10835 castConst
    pub fn cast_const(&mut self, tag: ConstantTag, val: Constant, ty: Type) -> Constant {
        self.ensure_unused_constant_capacity::<ConstantCast>(1, 0);
        self.cast_const_assume_capacity(tag, val, ty)
    }

    // zig: Builder.zig:10840 castValue
    pub fn cast_value(&mut self, tag: ConstantTag, val: Constant, ty: Type) -> Value {
        self.cast_const(tag, val, ty).to_value()
    }

    /// `comptime kind` is a runtime parameter.
    // zig: Builder.zig:10844 gepConst
    pub fn gep_const(
        &mut self,
        kind: ConstantGetElementPtrKind,
        ty: Type,
        base: Constant,
        // gleamx fix: an LLVM 22 `inrange(start, end)` (upstream: `?u16`, an operand index).
        inrange: Option<ConstantGetElementPtrInRange>,
        indices: &[Constant],
    ) -> Constant {
        self.ensure_unused_type_capacity::<TypeVector>(1, 0);
        self.ensure_unused_constant_capacity::<ConstantGetElementPtr>(
            1,
            indices.len() + ConstantGetElementPtrInRange::WORDS_LEN,
        );
        self.gep_const_assume_capacity(kind, ty, base, inrange, indices)
    }

    // zig: Builder.zig:10857 gepValue
    pub fn gep_value(
        &mut self,
        kind: ConstantGetElementPtrKind,
        ty: Type,
        base: Constant,
        // gleamx fix: see `gep_const`.
        inrange: Option<ConstantGetElementPtrInRange>,
        indices: &[Constant],
    ) -> Value {
        self.gep_const(kind, ty, base, inrange, indices).to_value()
    }

    // zig: Builder.zig:10868 binConst
    pub fn bin_const(&mut self, tag: ConstantTag, lhs: Constant, rhs: Constant) -> Constant {
        self.ensure_unused_constant_capacity::<ConstantBinary>(1, 0);
        self.bin_const_assume_capacity(tag, lhs, rhs)
    }

    // zig: Builder.zig:10878 binValue
    pub fn bin_value(&mut self, tag: ConstantTag, lhs: Constant, rhs: Constant) -> Value {
        self.bin_const(tag, lhs, rhs).to_value()
    }

    // zig: Builder.zig:10882 asmConst
    pub fn asm_const(
        &mut self,
        ty: Type,
        info: ConstantAssemblyInfo,
        assembly: String,
        constraints: String,
    ) -> Constant {
        self.ensure_unused_constant_capacity::<ConstantAssembly>(1, 0);
        self.asm_const_assume_capacity(ty, info, assembly, constraints)
    }

    // zig: Builder.zig:10893 asmValue
    pub fn asm_value(
        &mut self,
        ty: Type,
        info: ConstantAssemblyInfo,
        assembly: String,
        constraints: String,
    ) -> Value {
        self.asm_const(ty, info, assembly, constraints).to_value()
    }

    /// The initial "resolved" value of the forward reference is `Alignment.default`.
    // zig: Builder.zig:10904 alignmentForwardReference
    pub fn alignment_forward_reference(&mut self) -> AlignmentLazy {
        let index = self.alignment_forward_references.len();
        self.alignment_forward_references.push(Alignment::DEFAULT);
        AlignmentLazy::from_fwd_ref_index(index)
    }

    /// Updates the "resolved" value of the alignment forward reference `fwd_ref` to `value`.
    ///
    /// Asserts that `fwd_ref` is a forward reference, as opposed to a resolved alignment value.
    // zig: Builder.zig:10913 resolveAlignmentForwardReference
    pub fn resolve_alignment_forward_reference(
        &mut self,
        fwd_ref: AlignmentLazy,
        value: Alignment,
    ) {
        let index = fwd_ref.to_fwd_ref_index();
        self.alignment_forward_references[index] = value;
    }

    // zig: Builder.zig:12404 bigIntConstAssumeCapacity
    pub(crate) fn big_int_const_assume_capacity(&mut self, ty: Type, value: &BigInt) -> Constant {
        let type_item = self.type_items[ty.0 as usize];
        assert!(type_item.tag == TypeTag::Integer);
        let bits = type_item.data;

        let canonical_value = constant_canonical_big_int(value, bits);
        let (positive, limbs) = constant_zig_big_int_parts(&canonical_value);
        self.int_limbs_const_assume_capacity(ty, positive, &limbs)
    }

    /// `bigIntConstAssumeCapacity` for a value given as sign and 128-bit
    /// magnitude (`intConst` of a Rust integer): canonicalizes it without
    /// heap allocation and interns the same limbs.
    pub(crate) fn small_int_const_assume_capacity(
        &mut self,
        ty: Type,
        negative: bool,
        magnitude: u128,
    ) -> Constant {
        let type_item = self.type_items[ty.0 as usize];
        assert!(type_item.tag == TypeTag::Integer);
        let bits = type_item.data;

        let (positive, limbs, len) = constant_canonical_small_int(negative, magnitude, bits);
        self.int_limbs_const_assume_capacity(ty, positive, &limbs[..len])
    }

    /// The second half of `bigIntConstAssumeCapacity`: interns the integer
    /// constant of type `ty` whose canonical value has sign `positive` and
    /// magnitude `limbs` (normalized: no leading zero limbs, zero is `[0]`).
    fn int_limbs_const_assume_capacity(
        &mut self,
        ty: Type,
        positive: bool,
        limbs: &[u64],
    ) -> Constant {
        let tag = if positive {
            ConstantTag::PositiveInteger
        } else {
            ConstantTag::NegativeInteger
        };
        let constant_items = &self.constant_items;
        let constant_limbs = &self.constant_limbs;
        let gop = self.constant_map.get_or_put_assume_capacity_adapted(
            hash_of(&(tag, ty, limbs)),
            |rhs_index| {
                let rhs_item = constant_items[rhs_index];
                if tag != rhs_item.tag {
                    return false;
                }
                let rhs_data = rhs_item.data as usize;
                let rhs_extra = ConstantInteger::from_bits(constant_limbs[rhs_data]);
                let rhs_start = rhs_data + ConstantInteger::LIMBS;
                let rhs_limbs =
                    &constant_limbs[rhs_start..rhs_start + rhs_extra.limbs_len as usize];
                ty == rhs_extra.type_ && limbs == rhs_limbs
            },
        );
        if !gop.found_existing {
            self.constant_items.push(ConstantItem {
                tag,
                data: u32::try_from(self.constant_limbs.len()).unwrap(),
            });
            let extra = ConstantInteger {
                type_: ty,
                limbs_len: u32::try_from(limbs.len()).unwrap(),
            };
            self.constant_limbs.push(extra.to_bits());
            self.constant_limbs.extend_from_slice(limbs);
        }
        Constant(u32::try_from(gop.index).unwrap())
    }

    /// `val: f16`, passed as its IEEE binary16 bits.
    // zig: Builder.zig:12474 halfConstAssumeCapacity
    pub(crate) fn half_const_assume_capacity(&mut self, val: u16) -> Constant {
        let result = self.get_or_put_constant_no_extra_assume_capacity(ConstantItem {
            tag: ConstantTag::Half,
            data: val as u32,
        });
        result.constant
    }

    // zig: Builder.zig:12481 bfloatConstAssumeCapacity
    pub(crate) fn bfloat_const_assume_capacity(&mut self, val: f32) -> Constant {
        assert!(val.to_bits() as u16 == 0);
        let result = self.get_or_put_constant_no_extra_assume_capacity(ConstantItem {
            tag: ConstantTag::Bfloat,
            data: val.to_bits(),
        });
        result.constant
    }

    // zig: Builder.zig:12489 floatConstAssumeCapacity
    pub(crate) fn float_const_assume_capacity(&mut self, val: f32) -> Constant {
        let result = self.get_or_put_constant_no_extra_assume_capacity(ConstantItem {
            tag: ConstantTag::Float,
            data: val.to_bits(),
        });
        result.constant
    }

    // zig: Builder.zig:12496 doubleConstAssumeCapacity
    pub(crate) fn double_const_assume_capacity(&mut self, val: f64) -> Constant {
        let bits = val.to_bits();
        let constant_items = &self.constant_items;
        let constant_extra = &self.constant_extra;
        let gop = self.constant_map.get_or_put_assume_capacity_adapted(
            hash_of(&(ConstantTag::Double, bits)),
            |rhs_index| {
                if constant_items[rhs_index].tag != ConstantTag::Double {
                    return false;
                }
                let rhs_data = constant_items[rhs_index].data;
                let rhs_extra = extra_data_trail::<ConstantDouble>(constant_extra, rhs_data).data;
                bits == ((rhs_extra.hi as u64) << 32 | rhs_extra.lo as u64)
            },
        );
        if !gop.found_existing {
            let data = self.add_constant_extra_assume_capacity(ConstantDouble {
                lo: bits as u32,
                hi: (bits >> 32) as u32,
            });
            self.constant_items.push(ConstantItem {
                tag: ConstantTag::Double,
                data,
            });
        }
        Constant(u32::try_from(gop.index).unwrap())
    }

    /// `val: f128`, passed as its IEEE binary128 bits.
    // zig: Builder.zig:12527 fp128ConstAssumeCapacity
    pub(crate) fn fp128_const_assume_capacity(&mut self, val: u128) -> Constant {
        let constant_items = &self.constant_items;
        let constant_extra = &self.constant_extra;
        let gop = self.constant_map.get_or_put_assume_capacity_adapted(
            hash_of(&(ConstantTag::Fp128, val)),
            |rhs_index| {
                if constant_items[rhs_index].tag != ConstantTag::Fp128 {
                    return false;
                }
                let rhs_data = constant_items[rhs_index].data;
                let rhs_extra = extra_data_trail::<ConstantFp128>(constant_extra, rhs_data).data;
                val == ((rhs_extra.hi_hi as u128) << 96
                    | (rhs_extra.hi_lo as u128) << 64
                    | (rhs_extra.lo_hi as u128) << 32
                    | rhs_extra.lo_lo as u128)
            },
        );
        if !gop.found_existing {
            let data = self.add_constant_extra_assume_capacity(ConstantFp128 {
                lo_lo: val as u32,
                lo_hi: (val >> 32) as u32,
                hi_lo: (val >> 64) as u32,
                hi_hi: (val >> 96) as u32,
            });
            self.constant_items.push(ConstantItem {
                tag: ConstantTag::Fp128,
                data,
            });
        }
        Constant(u32::try_from(gop.index).unwrap())
    }

    /// `val: f80`, passed as its x87 extended-precision bits (low 80 bits).
    // zig: Builder.zig:12561 x86_fp80ConstAssumeCapacity
    pub(crate) fn x86_fp80_const_assume_capacity(&mut self, val: u128) -> Constant {
        assert!(val >> 80 == 0);
        let constant_items = &self.constant_items;
        let constant_extra = &self.constant_extra;
        let gop = self.constant_map.get_or_put_assume_capacity_adapted(
            hash_of(&(ConstantTag::X86Fp80, val)),
            |rhs_index| {
                if constant_items[rhs_index].tag != ConstantTag::X86Fp80 {
                    return false;
                }
                let rhs_data = constant_items[rhs_index].data;
                let rhs_extra = extra_data_trail::<ConstantFp80>(constant_extra, rhs_data).data;
                val == ((rhs_extra.hi as u128) << 64
                    | (rhs_extra.lo_hi as u128) << 32
                    | rhs_extra.lo_lo as u128)
            },
        );
        if !gop.found_existing {
            let hi = (val >> 64) as u64;
            let data = self.add_constant_extra_assume_capacity(ConstantFp80 {
                lo_lo: val as u32,
                lo_hi: (val >> 32) as u32,
                hi: u32::try_from(hi).unwrap(),
            });
            self.constant_items.push(ConstantItem {
                tag: ConstantTag::X86Fp80,
                data,
            });
        }
        Constant(u32::try_from(gop.index).unwrap())
    }

    // zig: Builder.zig:12594 ppc_fp128ConstAssumeCapacity
    pub(crate) fn ppc_fp128_const_assume_capacity(&mut self, val: [f64; 2]) -> Constant {
        let bits = [val[0].to_bits(), val[1].to_bits()];
        let constant_items = &self.constant_items;
        let constant_extra = &self.constant_extra;
        let gop = self.constant_map.get_or_put_assume_capacity_adapted(
            hash_of(&(ConstantTag::PpcFp128, bits)),
            |rhs_index| {
                if constant_items[rhs_index].tag != ConstantTag::PpcFp128 {
                    return false;
                }
                let rhs_data = constant_items[rhs_index].data;
                let rhs_extra = extra_data_trail::<ConstantFp128>(constant_extra, rhs_data).data;
                bits[0] == ((rhs_extra.lo_hi as u64) << 32 | rhs_extra.lo_lo as u64)
                    && bits[1] == ((rhs_extra.hi_hi as u64) << 32 | rhs_extra.hi_lo as u64)
            },
        );
        if !gop.found_existing {
            let data = self.add_constant_extra_assume_capacity(ConstantFp128 {
                lo_lo: bits[0] as u32,
                lo_hi: (bits[0] >> 32) as u32,
                hi_lo: bits[1] as u32,
                hi_hi: (bits[1] >> 32) as u32,
            });
            self.constant_items.push(ConstantItem {
                tag: ConstantTag::PpcFp128,
                data,
            });
        }
        Constant(u32::try_from(gop.index).unwrap())
    }

    // zig: Builder.zig:12628 nullConstAssumeCapacity
    pub(crate) fn null_const_assume_capacity(&mut self, ty: Type) -> Constant {
        assert!(self.type_items[ty.0 as usize].tag == TypeTag::Pointer);
        let result = self.get_or_put_constant_no_extra_assume_capacity(ConstantItem {
            tag: ConstantTag::Null,
            data: ty.0,
        });
        result.constant
    }

    // zig: Builder.zig:12636 noneConstAssumeCapacity
    pub(crate) fn none_const_assume_capacity(&mut self, ty: Type) -> Constant {
        assert!(ty == Type::TOKEN);
        let result = self.get_or_put_constant_no_extra_assume_capacity(ConstantItem {
            tag: ConstantTag::None,
            data: ty.0,
        });
        result.constant
    }

    // zig: Builder.zig:12644 structConstAssumeCapacity
    pub(crate) fn struct_const_assume_capacity(&mut self, ty: Type, vals: &[Constant]) -> Constant {
        let type_item = self.type_items[ty.0 as usize];
        let mut extra = self.type_extra_data_trail::<TypeStructure>(match type_item.tag {
            TypeTag::Structure | TypeTag::PackedStructure => type_item.data,
            TypeTag::NamedStructure => {
                let body_ty = self
                    .type_extra_data::<TypeNamedStructure>(type_item.data)
                    .body;
                let body_item = self.type_items[body_ty.0 as usize];
                match body_item.tag {
                    TypeTag::Structure | TypeTag::PackedStructure => body_item.data,
                    _ => unreachable!(),
                }
            }
            _ => unreachable!(),
        });
        let fields: Vec<Type> = extra.trail.next(extra.data.fields_len, self);
        assert!(fields.len() == vals.len());
        for (&field, &val) in fields.iter().zip(vals) {
            assert!(field == val.type_of(self));
        }

        if vals.iter().all(|val| val.is_zero_init(self)) {
            return self.zero_init_const_assume_capacity(ty);
        }

        let tag = match ty.unnamed_tag(self) {
            TypeTag::Structure => ConstantTag::Structure,
            TypeTag::PackedStructure => ConstantTag::PackedStructure,
            _ => unreachable!(),
        };
        let result = self.get_or_put_constant_aggregate_assume_capacity(tag, ty, vals);
        result.constant
    }

    // zig: Builder.zig:12674 arrayConstAssumeCapacity
    pub(crate) fn array_const_assume_capacity(&mut self, ty: Type, vals: &[Constant]) -> Constant {
        let type_item = self.type_items[ty.0 as usize];
        let (type_extra_len, type_extra_child) = match type_item.tag {
            TypeTag::SmallArray => {
                let extra = self.type_extra_data::<TypeVector>(type_item.data);
                (extra.length() as u64, extra.child)
            }
            TypeTag::Array => {
                let extra = self.type_extra_data::<TypeArray>(type_item.data);
                (extra.length(), extra.child)
            }
            _ => unreachable!(),
        };
        assert!(type_extra_len == vals.len() as u64);
        for &val in vals {
            assert!(type_extra_child == val.type_of(self));
        }

        if vals.iter().all(|val| val.is_zero_init(self)) {
            return self.zero_init_const_assume_capacity(ty);
        }

        let result =
            self.get_or_put_constant_aggregate_assume_capacity(ConstantTag::Array, ty, vals);
        result.constant
    }

    // zig: Builder.zig:12698 stringConstAssumeCapacity
    pub(crate) fn string_const_assume_capacity(&mut self, val: String) -> Constant {
        let slice = val.slice(self).unwrap();
        let len = slice.len() as u64;
        let all_zero = slice.iter().all(|&byte| byte == 0);
        let ty = self.array_type_assume_capacity(len, Type::I8);
        if all_zero {
            return self.zero_init_const_assume_capacity(ty);
        }
        let result = self.get_or_put_constant_no_extra_assume_capacity(ConstantItem {
            tag: ConstantTag::String,
            data: val.0,
        });
        result.constant
    }

    // zig: Builder.zig:12708 vectorConstAssumeCapacity
    pub(crate) fn vector_const_assume_capacity(&mut self, ty: Type, vals: &[Constant]) -> Constant {
        assert!(ty.is_vector(self));
        assert!(ty.vector_len(self) as usize == vals.len());
        for &val in vals {
            assert!(ty.child_type(self) == val.type_of(self));
        }

        if vals[1..].iter().all(|&val| vals[0] == val) {
            return self.splat_const_assume_capacity(ty, vals[0]);
        }
        if vals.iter().all(|val| val.is_zero_init(self)) {
            return self.zero_init_const_assume_capacity(ty);
        }

        let result =
            self.get_or_put_constant_aggregate_assume_capacity(ConstantTag::Vector, ty, vals);
        result.constant
    }

    // zig: Builder.zig:12724 splatConstAssumeCapacity
    pub(crate) fn splat_const_assume_capacity(&mut self, ty: Type, val: Constant) -> Constant {
        assert!(ty.scalar_type(self) == val.type_of(self));

        if !ty.is_vector(self) {
            return val;
        }
        if val.is_zero_init(self) {
            return self.zero_init_const_assume_capacity(ty);
        }

        let data = ConstantSplat {
            type_: ty,
            value: val,
        };
        let constant_items = &self.constant_items;
        let constant_extra = &self.constant_extra;
        let gop = self.constant_map.get_or_put_assume_capacity_adapted(
            hash_of(&(ConstantTag::Splat, data)),
            |rhs_index| {
                if constant_items[rhs_index].tag != ConstantTag::Splat {
                    return false;
                }
                let rhs_data = constant_items[rhs_index].data;
                let rhs_extra = extra_data_trail::<ConstantSplat>(constant_extra, rhs_data).data;
                data == rhs_extra
            },
        );
        if !gop.found_existing {
            let extra = self.add_constant_extra_assume_capacity(data);
            self.constant_items.push(ConstantItem {
                tag: ConstantTag::Splat,
                data: extra,
            });
        }
        Constant(u32::try_from(gop.index).unwrap())
    }

    // zig: Builder.zig:12758 zeroInitConstAssumeCapacity
    pub(crate) fn zero_init_const_assume_capacity(&mut self, ty: Type) -> Constant {
        match ty {
            Type::HALF => return self.half_const_assume_capacity(0),
            Type::BFLOAT => return self.bfloat_const_assume_capacity(0.0),
            Type::FLOAT => return self.float_const_assume_capacity(0.0),
            Type::DOUBLE => return self.double_const_assume_capacity(0.0),
            Type::FP128 => return self.fp128_const_assume_capacity(0),
            Type::X86_FP80 => return self.x86_fp80_const_assume_capacity(0),
            Type::PPC_FP128 => return self.ppc_fp128_const_assume_capacity([0.0, 0.0]),
            Type::TOKEN => return Constant::NONE,
            Type::I1 => return Constant::FALSE,
            _ => match self.type_items[ty.0 as usize].tag {
                TypeTag::Simple | TypeTag::Function | TypeTag::VarargFunction => unreachable!(),
                TypeTag::Integer => {
                    return self.small_int_const_assume_capacity(ty, false, 0);
                }
                TypeTag::Pointer => return self.null_const_assume_capacity(ty),
                TypeTag::Target
                | TypeTag::Vector
                | TypeTag::ScalableVector
                | TypeTag::SmallArray
                | TypeTag::Array
                | TypeTag::Structure
                | TypeTag::PackedStructure
                | TypeTag::NamedStructure => {}
            },
        }
        let result = self.get_or_put_constant_no_extra_assume_capacity(ConstantItem {
            tag: ConstantTag::Zeroinitializer,
            data: ty.0,
        });
        result.constant
    }

    // zig: Builder.zig:12798 undefConstAssumeCapacity
    pub(crate) fn undef_const_assume_capacity(&mut self, ty: Type) -> Constant {
        match self.type_items[ty.0 as usize].tag {
            TypeTag::Simple => match ty {
                Type::VOID | Type::LABEL => unreachable!(),
                _ => {}
            },
            TypeTag::Function | TypeTag::VarargFunction => unreachable!(),
            _ => {}
        }
        let result = self.get_or_put_constant_no_extra_assume_capacity(ConstantItem {
            tag: ConstantTag::Undef,
            data: ty.0,
        });
        result.constant
    }

    // zig: Builder.zig:12813 poisonConstAssumeCapacity
    pub(crate) fn poison_const_assume_capacity(&mut self, ty: Type) -> Constant {
        match self.type_items[ty.0 as usize].tag {
            TypeTag::Simple => match ty {
                Type::VOID | Type::LABEL => unreachable!(),
                _ => {}
            },
            TypeTag::Function | TypeTag::VarargFunction => unreachable!(),
            _ => {}
        }
        let result = self.get_or_put_constant_no_extra_assume_capacity(ConstantItem {
            tag: ConstantTag::Poison,
            data: ty.0,
        });
        result.constant
    }

    // zig: Builder.zig:12828 blockAddrConstAssumeCapacity
    pub(crate) fn block_addr_const_assume_capacity(
        &mut self,
        function: FunctionIndex,
        block: FunctionBlockIndex,
    ) -> Constant {
        let data = ConstantBlockAddress { function, block };
        let constant_items = &self.constant_items;
        let constant_extra = &self.constant_extra;
        let gop = self.constant_map.get_or_put_assume_capacity_adapted(
            hash_of(&(ConstantTag::Blockaddress, data)),
            |rhs_index| {
                if constant_items[rhs_index].tag != ConstantTag::Blockaddress {
                    return false;
                }
                let rhs_data = constant_items[rhs_index].data;
                let rhs_extra =
                    extra_data_trail::<ConstantBlockAddress>(constant_extra, rhs_data).data;
                data == rhs_extra
            },
        );
        if !gop.found_existing {
            let extra = self.add_constant_extra_assume_capacity(data);
            self.constant_items.push(ConstantItem {
                tag: ConstantTag::Blockaddress,
                data: extra,
            });
        }
        Constant(u32::try_from(gop.index).unwrap())
    }

    // zig: Builder.zig:12861 dsoLocalEquivalentConstAssumeCapacity
    pub(crate) fn dso_local_equivalent_const_assume_capacity(
        &mut self,
        function: FunctionIndex,
    ) -> Constant {
        let result = self.get_or_put_constant_no_extra_assume_capacity(ConstantItem {
            tag: ConstantTag::DsoLocalEquivalent,
            data: function.0,
        });
        result.constant
    }

    // zig: Builder.zig:12868 noCfiConstAssumeCapacity
    pub(crate) fn no_cfi_const_assume_capacity(&mut self, function: FunctionIndex) -> Constant {
        let result = self.get_or_put_constant_no_extra_assume_capacity(ConstantItem {
            tag: ConstantTag::NoCfi,
            data: function.0,
        });
        result.constant
    }

    // zig: Builder.zig:12875 convTag
    pub(crate) fn conv_tag(
        &mut self,
        val_signedness: ConstantCastSignedness,
        val_ty: Type,
        ty_signedness: ConstantCastSignedness,
        ty: Type,
    ) -> FunctionInstructionTag {
        use std::cmp::Ordering;
        assert!(val_ty != ty);
        match val_ty.scalar_tag(self) {
            TypeTag::Simple => match ty.scalar_tag(self) {
                TypeTag::Simple => match val_ty.scalar_bits(self).cmp(&ty.scalar_bits(self)) {
                    Ordering::Less => FunctionInstructionTag::Fpext,
                    Ordering::Equal => unreachable!(),
                    Ordering::Greater => FunctionInstructionTag::Fptrunc,
                },
                TypeTag::Integer => match ty_signedness {
                    ConstantCastSignedness::Unsigned => FunctionInstructionTag::Fptoui,
                    ConstantCastSignedness::Signed => FunctionInstructionTag::Fptosi,
                    ConstantCastSignedness::Unneeded => unreachable!(),
                },
                _ => unreachable!(),
            },
            TypeTag::Integer => match ty.scalar_tag(self) {
                TypeTag::Simple => match val_signedness {
                    ConstantCastSignedness::Unsigned => FunctionInstructionTag::Uitofp,
                    ConstantCastSignedness::Signed => FunctionInstructionTag::Sitofp,
                    ConstantCastSignedness::Unneeded => unreachable!(),
                },
                TypeTag::Integer => match val_ty.scalar_bits(self).cmp(&ty.scalar_bits(self)) {
                    Ordering::Less => match val_signedness {
                        ConstantCastSignedness::Unsigned => FunctionInstructionTag::Zext,
                        ConstantCastSignedness::Signed => FunctionInstructionTag::Sext,
                        ConstantCastSignedness::Unneeded => unreachable!(),
                    },
                    Ordering::Equal => unreachable!(),
                    Ordering::Greater => match ty_signedness {
                        ConstantCastSignedness::Unsigned => FunctionInstructionTag::TruncNuw,
                        ConstantCastSignedness::Signed => match val_signedness {
                            ConstantCastSignedness::Unsigned => FunctionInstructionTag::TruncNuwNsw,
                            ConstantCastSignedness::Signed | ConstantCastSignedness::Unneeded => {
                                FunctionInstructionTag::TruncNsw
                            }
                        },
                        ConstantCastSignedness::Unneeded => FunctionInstructionTag::Trunc,
                    },
                },
                TypeTag::Pointer => FunctionInstructionTag::Inttoptr,
                _ => unreachable!(),
            },
            TypeTag::Pointer => match ty.scalar_tag(self) {
                TypeTag::Integer => FunctionInstructionTag::Ptrtoint,
                TypeTag::Pointer => FunctionInstructionTag::Addrspacecast,
                _ => unreachable!(),
            },
            _ => unreachable!(),
        }
    }

    // zig: Builder.zig:12931 convConstTag
    pub(crate) fn conv_const_tag(&mut self, val_ty: Type, ty: Type) -> ConstantTag {
        assert!(val_ty != ty);
        match val_ty.scalar_tag(self) {
            TypeTag::Integer => match ty.scalar_tag(self) {
                TypeTag::Integer => match val_ty.scalar_bits(self).cmp(&ty.scalar_bits(self)) {
                    std::cmp::Ordering::Greater => ConstantTag::Trunc,
                    _ => unreachable!(),
                },
                TypeTag::Pointer => ConstantTag::Inttoptr,
                _ => unreachable!(),
            },
            TypeTag::Pointer => match ty.scalar_tag(self) {
                TypeTag::Integer => ConstantTag::Ptrtoint,
                TypeTag::Pointer => ConstantTag::Addrspacecast,
                _ => unreachable!(),
            },
            _ => unreachable!(),
        }
    }

    // zig: Builder.zig:12955 convConstAssumeCapacity
    pub(crate) fn conv_const_assume_capacity(&mut self, val: Constant, ty: Type) -> Constant {
        let val_ty = val.type_of(self);
        if val_ty == ty {
            return val;
        }
        let tag = self.conv_const_tag(val_ty, ty);
        self.cast_const_assume_capacity(tag, val, ty)
    }

    // zig: Builder.zig:12965 castConstAssumeCapacity
    pub(crate) fn cast_const_assume_capacity(
        &mut self,
        tag: ConstantTag,
        val: Constant,
        ty: Type,
    ) -> Constant {
        let cast = ConstantCast { val, type_: ty };
        let constant_items = &self.constant_items;
        let constant_extra = &self.constant_extra;
        let gop = self.constant_map.get_or_put_assume_capacity_adapted(
            hash_of(&(tag, cast)),
            |rhs_index| {
                if tag != constant_items[rhs_index].tag {
                    return false;
                }
                let rhs_data = constant_items[rhs_index].data;
                let rhs_extra = extra_data_trail::<ConstantCast>(constant_extra, rhs_data).data;
                cast == rhs_extra
            },
        );
        if !gop.found_existing {
            let data = self.add_constant_extra_assume_capacity(cast);
            self.constant_items.push(ConstantItem { tag, data });
        }
        Constant(u32::try_from(gop.index).unwrap())
    }

    /// `comptime kind` is a runtime parameter.
    // zig: Builder.zig:12995 gepConstAssumeCapacity
    pub(crate) fn gep_const_assume_capacity(
        &mut self,
        kind: ConstantGetElementPtrKind,
        ty: Type,
        base: Constant,
        // gleamx fix: see `gep_const`.
        inrange: Option<ConstantGetElementPtrInRange>,
        indices: &[Constant],
    ) -> Constant {
        let tag = match kind {
            ConstantGetElementPtrKind::Normal => ConstantTag::Getelementptr,
            ConstantGetElementPtrKind::Inbounds => ConstantTag::GetelementptrInbounds,
        };
        let base_ty = base.type_of(self);
        let base_is_vector = base_ty.is_vector(self);

        let mut vector_info = if base_is_vector {
            Some(GepConstVectorInfo::init(base_ty, self))
        } else {
            None
        };
        for &index in indices {
            let index_ty = index.type_of(self);
            match index_ty.tag(self) {
                TypeTag::Integer => {}
                TypeTag::Vector | TypeTag::ScalableVector => {
                    let index_info = GepConstVectorInfo::init(index_ty, self);
                    match vector_info {
                        Some(info) => assert!(info == index_info),
                        None => vector_info = Some(index_info),
                    }
                }
                _ => unreachable!(),
            }
        }
        if !base_is_vector && let Some(info) = vector_info {
            let _ = self.vector_type_assume_capacity(info.kind, info.len, base_ty);
        }
        // gleamx fix: LLVM's parser requires `start < end`, both in the index type of
        // the base's address space.
        if let Some(range) = inrange {
            assert!(range.start < range.end);
            let index_bits = self
                .data_layout
                .get_pointer_spec(base_ty.scalar_type(self).pointer_addr_space(self))
                .index_bit_width;
            if index_bits < 64 {
                let min = -(1i64 << (index_bits - 1));
                assert!(range.start >= min && range.end <= -1 - min);
            }
        }

        let constant_items = &self.constant_items;
        let constant_extra = &self.constant_extra;
        let gop = self.constant_map.get_or_put_assume_capacity_adapted(
            // gleamx fix: an `inrange` range (upstream: `InRangeIndex`).
            hash_of(&(tag, ty, base, inrange, indices)),
            |rhs_index| {
                if constant_items[rhs_index].tag != tag {
                    return false;
                }
                let rhs_data = constant_items[rhs_index].data;
                let mut rhs_extra =
                    extra_data_trail::<ConstantGetElementPtr>(constant_extra, rhs_data);
                let rhs_indices: Vec<Constant> = rhs_extra
                    .trail
                    .next(rhs_extra.data.info.indices_len as u32, constant_extra);
                // gleamx fix: `Constant.GetElementPtr.inRange` of the candidate.
                let rhs_inrange = if rhs_extra.data.info.has_inrange {
                    let words: Vec<u32> = rhs_extra.trail.next(
                        ConstantGetElementPtrInRange::WORDS_LEN as u32,
                        constant_extra,
                    );
                    Some(ConstantGetElementPtrInRange::from_words(&words))
                } else {
                    None
                };
                ty == rhs_extra.data.type_
                    && base == rhs_extra.data.base
                    && inrange == rhs_inrange
                    && indices == rhs_indices.as_slice()
            },
        );
        if !gop.found_existing {
            let data = self.add_constant_extra_assume_capacity(ConstantGetElementPtr {
                type_: ty,
                base,
                info: ConstantGetElementPtrInfo {
                    indices_len: u16::try_from(indices.len()).unwrap(),
                    has_inrange: inrange.is_some(),
                    unused: 0,
                },
            });
            self.constant_items.push(ConstantItem { tag, data });
            self.constant_extra
                .extend(indices.iter().map(|index| index.to_word()));
            // gleamx fix: the `inrange` range follows the indices.
            if let Some(range) = inrange {
                self.constant_extra.extend(range.to_words());
            }
        }
        Constant(u32::try_from(gop.index).unwrap())
    }

    // zig: Builder.zig:13087 binConstAssumeCapacity
    pub(crate) fn bin_const_assume_capacity(
        &mut self,
        tag: ConstantTag,
        lhs: Constant,
        rhs: Constant,
    ) -> Constant {
        match tag {
            ConstantTag::Add
            | ConstantTag::AddNsw
            | ConstantTag::AddNuw
            | ConstantTag::Sub
            | ConstantTag::SubNsw
            | ConstantTag::SubNuw
            // gleamx fix: no `shl` constant tag (see `ConstantTag`).
            | ConstantTag::Xor => {}
            _ => unreachable!(),
        }
        let extra = ConstantBinary { lhs, rhs };
        let constant_items = &self.constant_items;
        let constant_extra = &self.constant_extra;
        let gop = self.constant_map.get_or_put_assume_capacity_adapted(
            hash_of(&(tag, extra)),
            |rhs_index| {
                if tag != constant_items[rhs_index].tag {
                    return false;
                }
                let rhs_data = constant_items[rhs_index].data;
                let rhs_extra = extra_data_trail::<ConstantBinary>(constant_extra, rhs_data).data;
                extra == rhs_extra
            },
        );
        if !gop.found_existing {
            let data = self.add_constant_extra_assume_capacity(extra);
            self.constant_items.push(ConstantItem { tag, data });
        }
        Constant(u32::try_from(gop.index).unwrap())
    }

    // zig: Builder.zig:13134 asmConstAssumeCapacity
    pub(crate) fn asm_const_assume_capacity(
        &mut self,
        ty: Type,
        info: ConstantAssemblyInfo,
        assembly: String,
        constraints: String,
    ) -> Constant {
        assert!(ty.function_kind(self) == TypeFunctionKind::Normal);

        let tag = ConstantTag::from_raw(ConstantTag::Asm as u8 + info.to_bits());
        let extra = ConstantAssembly {
            type_: ty,
            assembly,
            constraints,
        };
        let constant_items = &self.constant_items;
        let constant_extra = &self.constant_extra;
        let gop = self.constant_map.get_or_put_assume_capacity_adapted(
            hash_of(&(tag, extra)),
            |rhs_index| {
                if tag != constant_items[rhs_index].tag {
                    return false;
                }
                let rhs_data = constant_items[rhs_index].data;
                let rhs_extra = extra_data_trail::<ConstantAssembly>(constant_extra, rhs_data).data;
                extra == rhs_extra
            },
        );
        if !gop.found_existing {
            let data = self.add_constant_extra_assume_capacity(extra);
            self.constant_items.push(ConstantItem { tag, data });
        }
        Constant(u32::try_from(gop.index).unwrap())
    }

    // zig: Builder.zig:13176 ensureUnusedConstantCapacity
    pub(crate) fn ensure_unused_constant_capacity<Extra: ExtraData>(
        &mut self,
        count: usize,
        trail_len: usize,
    ) {
        self.constant_map.ensure_unused_capacity(count);
        self.constant_items.reserve(count);
        self.constant_extra
            .reserve(count * (Extra::LEN + trail_len));
    }

    // zig: Builder.zig:13190 getOrPutConstantNoExtraAssumeCapacity
    pub(crate) fn get_or_put_constant_no_extra_assume_capacity(
        &mut self,
        item: ConstantItem,
    ) -> GetOrPutConstantNoExtraAssumeCapacityResult {
        let constant_items = &self.constant_items;
        let gop = self
            .constant_map
            .get_or_put_assume_capacity_adapted(hash_of(&item), |rhs_index| {
                item == constant_items[rhs_index]
            });
        if !gop.found_existing {
            self.constant_items.push(item);
        }
        GetOrPutConstantNoExtraAssumeCapacityResult {
            new: !gop.found_existing,
            constant: Constant(u32::try_from(gop.index).unwrap()),
        }
    }

    // zig: Builder.zig:13215 getOrPutConstantAggregateAssumeCapacity
    pub(crate) fn get_or_put_constant_aggregate_assume_capacity(
        &mut self,
        tag: ConstantTag,
        ty: Type,
        vals: &[Constant],
    ) -> GetOrPutConstantAggregateAssumeCapacityResult {
        match tag {
            ConstantTag::Structure
            | ConstantTag::PackedStructure
            | ConstantTag::Array
            | ConstantTag::Vector => {}
            _ => unreachable!(),
        }
        let constant_items = &self.constant_items;
        let constant_extra = &self.constant_extra;
        let gop: GetOrPutResult = self.constant_map.get_or_put_assume_capacity_adapted(
            hash_of(&(tag, ty, vals)),
            |rhs_index| {
                if tag != constant_items[rhs_index].tag {
                    return false;
                }
                let rhs_data = constant_items[rhs_index].data;
                let mut rhs_extra = extra_data_trail::<ConstantAggregate>(constant_extra, rhs_data);
                if ty != rhs_extra.data.type_ {
                    return false;
                }
                let rhs_vals: Vec<Constant> = rhs_extra
                    .trail
                    .next(u32::try_from(vals.len()).unwrap(), constant_extra);
                vals == rhs_vals.as_slice()
            },
        );
        if !gop.found_existing {
            let data = self.add_constant_extra_assume_capacity(ConstantAggregate { type_: ty });
            self.constant_items.push(ConstantItem { tag, data });
            self.constant_extra
                .extend(vals.iter().map(|val| val.to_word()));
        }
        GetOrPutConstantAggregateAssumeCapacityResult {
            new: !gop.found_existing,
            constant: Constant(u32::try_from(gop.index).unwrap()),
        }
    }

    // zig: Builder.zig:13259 addConstantExtraAssumeCapacity
    pub(crate) fn add_constant_extra_assume_capacity<T: ExtraData>(
        &mut self,
        extra: T,
    ) -> ConstantItemExtraIndex {
        add_extra(&mut self.constant_extra, &extra)
    }

    // zig: Builder.zig:13295 constantExtraDataTrail
    pub(crate) fn constant_extra_data_trail<T: ExtraData>(
        &self,
        index: ConstantItemExtraIndex,
    ) -> ExtraDataTrailResult<T, ConstantExtraDataTrail> {
        let result = extra_data_trail::<T>(&self.constant_extra, index);
        ExtraDataTrailResult {
            data: result.data,
            trail: ConstantExtraDataTrail {
                index: result.trail.index,
            },
        }
    }

    // zig: Builder.zig:13319 constantExtraData
    pub(crate) fn constant_extra_data<T: ExtraData>(&self, index: ConstantItemExtraIndex) -> T {
        self.constant_extra_data_trail::<T>(index).data
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constant_integer_layout() {
        let integer = ConstantInteger {
            type_: Type(0x1234_5678),
            limbs_len: 0x9abc_def0,
        };
        assert_eq!(ConstantInteger::BITS, 64);
        assert_eq!(integer.to_bits(), 0x9abc_def0_1234_5678);
        assert_eq!(ConstantInteger::from_bits(0x9abc_def0_1234_5678), integer);
    }

    #[test]
    fn constant_get_element_ptr_info_layout() {
        let info = ConstantGetElementPtrInfo {
            indices_len: 0x1234,
            has_inrange: true,
            unused: 0,
        };
        assert_eq!(ConstantGetElementPtrInfo::BITS, 32);
        assert_eq!(info.to_bits(), 0x0001_1234);
        assert_eq!(ConstantGetElementPtrInfo::from_bits(0x0001_1234), info);
        assert_eq!(info.to_word(), 0x0001_1234);
    }

    #[test]
    fn constant_assembly_info_layout() {
        let info = ConstantAssemblyInfo {
            sideeffect: true,
            alignstack: false,
            inteldialect: true,
            unwind: true,
        };
        assert_eq!(ConstantAssemblyInfo::BITS, 4);
        assert_eq!(info.to_bits(), 0b1101);
        assert_eq!(ConstantAssemblyInfo::from_bits(0b1101), info);
        // The asm tags are ordered by the info bits.
        assert_eq!(
            ConstantTag::from_raw(ConstantTag::Asm as u8 + info.to_bits()),
            ConstantTag::AsmSideeffectInteldialectUnwind
        );
    }

    #[test]
    fn constant_tag_names_and_values() {
        // gleamx fix: 53, without `shl`.
        assert_eq!(ConstantTag::ALL.len(), 53);
        assert_eq!(
            ConstantTag::GetelementptrInbounds.name(),
            "getelementptr inbounds"
        );
        assert_eq!(
            ConstantTag::AsmSideeffectAlignstackInteldialectUnwind as u8,
            ConstantTag::Asm as u8 + 15
        );
        assert_eq!(ConstantTag::AddNuw.to_binary_opcode(), BinaryOpcode::Add);
        assert_eq!(
            ConstantTag::Addrspacecast.to_cast_opcode(),
            CastOpcode::Addrspacecast
        );
    }

    #[test]
    fn extra_structs_use_declaration_order() {
        let mut extra = Vec::new();
        ConstantGetElementPtr {
            type_: Type(1),
            base: Constant(2),
            info: ConstantGetElementPtrInfo {
                indices_len: 3,
                has_inrange: false,
                unused: 0,
            },
        }
        .to_extra(&mut extra);
        ConstantCast {
            val: Constant(4),
            type_: Type(5),
        }
        .to_extra(&mut extra);
        assert_eq!(extra, [1, 2, 0x0000_0003, 4, 5]);
        assert_eq!(ConstantFp128::LEN, 4);
        assert_eq!(ConstantAssembly::LEN, 3);
    }

    #[test]
    fn big_int_canonicalization() {
        // 255 does not fit in i8, so it is reinterpreted as -1.
        let canonical = constant_canonical_big_int(&BigInt::from(255), 8);
        assert_eq!(canonical, BigInt::from(-1));
        assert_eq!(constant_zig_big_int_parts(&canonical), (false, vec![1]));
        // i1 1 becomes -1 (how `true` is interned).
        assert_eq!(
            constant_canonical_big_int(&BigInt::from(1), 1),
            BigInt::from(-1)
        );
        // Zero is one limb, positive.
        assert_eq!(
            constant_zig_big_int_parts(&BigInt::from(0)),
            (true, vec![0])
        );
        assert_eq!(
            constant_canonical_big_int(&BigInt::from(0), 1),
            BigInt::from(0)
        );
        // In-range signed values pass through.
        assert_eq!(
            constant_canonical_big_int(&BigInt::from(-128), 8),
            BigInt::from(-128)
        );
        assert_eq!(
            constant_canonical_big_int(&BigInt::from(127), 8),
            BigInt::from(127)
        );
        // u64::MAX at 64 bits is -1; at 128 bits it stays positive with one limb.
        assert_eq!(
            constant_canonical_big_int(&BigInt::from(u64::MAX), 64),
            BigInt::from(-1)
        );
        let wide = constant_canonical_big_int(&BigInt::from(u64::MAX), 128);
        assert_eq!(constant_zig_big_int_parts(&wide), (true, vec![u64::MAX]));
        let big = BigInt::from(1u128 << 64 | 5);
        assert_eq!(constant_zig_big_int_parts(&big), (true, vec![5, 1]));
    }

    /// The allocation-free path of `intConst` agrees with the big-integer one.
    #[test]
    fn small_int_canonicalization_matches_big_int() {
        let values: Vec<i128> = vec![
            0,
            1,
            -1,
            2,
            -2,
            127,
            128,
            -128,
            -129,
            255,
            256,
            i64::MAX as i128,
            i64::MIN as i128,
            u64::MAX as i128,
            1 << 64,
            -(1 << 64),
            i128::MAX,
            i128::MIN,
        ];
        let mut inputs: Vec<(bool, u128)> = values
            .iter()
            .map(|&value| (value < 0, value.unsigned_abs()))
            .collect();
        inputs.extend([(false, u128::MAX), (false, 1u128 << 127)]);
        for (negative, magnitude) in inputs {
            let big = if negative {
                -BigInt::from(magnitude)
            } else {
                BigInt::from(magnitude)
            };
            for bits in [
                1,
                2,
                7,
                8,
                9,
                16,
                32,
                63,
                64,
                65,
                127,
                128,
                129,
                200,
                1 << 20,
            ] {
                let fits = constant_big_int_fits_in_twos_comp(&big, true, bits)
                    || constant_big_int_fits_in_twos_comp(&big, false, bits);
                if !fits {
                    continue;
                }
                let expected = constant_zig_big_int_parts(&constant_canonical_big_int(&big, bits));
                let (positive, limbs, len) =
                    constant_canonical_small_int(negative, magnitude, bits);
                assert_eq!(
                    (positive, limbs[..len].to_vec()),
                    expected,
                    "{big} at {bits} bits"
                );
            }
        }
        assert_eq!(constant_canonical_small_int(false, 0, 0), (true, [0, 0], 1));
    }

    #[test]
    #[should_panic]
    fn small_int_canonicalization_rejects_out_of_range() {
        let _ = constant_canonical_small_int(false, 256, 8);
    }

    #[test]
    #[should_panic]
    fn big_int_canonicalization_rejects_out_of_range() {
        let _ = constant_canonical_big_int(&BigInt::from(256), 8);
    }

    #[test]
    fn constant_and_value_unwrap() {
        assert_eq!(Constant(7).unwrap(), ConstantUnwrapResult::Constant(7));
        assert_eq!(
            Constant((1 << 29) + 3).unwrap(),
            ConstantUnwrapResult::Global(GlobalIndex(3))
        );
        assert_eq!(Constant::ONE.to_value(), Value::ONE);
        assert_eq!(
            Value(5).unwrap(),
            ValueUnwrapResult::Instruction(FunctionInstructionIndex(5))
        );
        assert_eq!(
            Value::TRUE.unwrap(),
            ValueUnwrapResult::Constant(Constant::TRUE)
        );
        assert_eq!(Value::TRUE.to_const(), Some(Constant::TRUE));
        assert_eq!(Value(5).to_const(), None);
        let metadata = Metadata {
            index: 9,
            kind: MetadataKind::Node,
        };
        let value = Value(Value::FIRST_METADATA + metadata.to_bits());
        assert_eq!(value.unwrap(), ValueUnwrapResult::Metadata(metadata));
        assert_eq!(value.to_const(), None);
    }

    use std::fmt::Write as _;

    /// Output of `scripts/zig-probes/types_constants_globals.zig`.
    const PROBE: &str = include_str!("../../scripts/zig-probes/types_constants_globals.expected");

    /// The lines of the probe output section headed `== name`.
    fn probe_section(name: &str) -> &'static str {
        let header = format!("== {name}\n");
        let start = PROBE.find(&header).unwrap() + header.len();
        let end = PROBE[start..]
            .find("== ")
            .map_or(PROBE.len(), |end| start + end);
        &PROBE[start..end]
    }

    fn builder() -> Builder {
        let target = Target::x86_64_linux_gnu();
        Builder::init(Options {
            strip: true,
            name: b"",
            ..Options::new(&target)
        })
    }

    /// The probe's `dumpConst` line.
    fn dump_const(out: &mut std::string::String, b: &Builder, label: &str, c: Constant) {
        let item = b.constant_items[c.0 as usize];
        write!(
            out,
            "fp {label} c={} tag={} data={}",
            c.0,
            item.tag.name(),
            item.data
        )
        .unwrap();
        let words = match item.tag {
            ConstantTag::Double => 2,
            ConstantTag::X86Fp80 => 3,
            ConstantTag::Fp128 | ConstantTag::PpcFp128 => 4,
            _ => 0,
        };
        if words > 0 {
            for word in &b.constant_extra[item.data as usize..][..words] {
                write!(out, " 0x{word:x}").unwrap();
            }
        }
        out.push('\n');
    }

    /// The probe's `fpConst` section: every float kind, rounding to `half`
    /// (ties, overflow, subnormals) and exact widening to `fp128`/`x86_fp80`.
    #[test]
    fn fp_const_every_float_kind() {
        let mut b = builder();
        let b = &mut b;
        let mut out = std::string::String::new();
        let p = |exp: i32| 2f64.powi(exp);
        let half_vals = [
            0.0,
            -0.0,
            1.0,
            0.1,
            65504.0,
            65519.0,
            65520.0,
            1e10,
            -1e10,
            p(-14),
            6.0e-05,
            p(-24),
            p(-25),
            3.0e-08,
            1.5 * p(-24),
            2049.0,
            2051.0,
            1e-30,
            0.333333333,
            -3.140625,
            2047.0 * p(-25),
        ];
        for (i, v) in half_vals.into_iter().enumerate() {
            let c = b.fp_const(Type::HALF, v);
            dump_const(&mut out, b, &format!("half{i}"), c);
        }
        let bfloat_max = f32::from_bits(0x7f7f_0000) as f64;
        for (i, v) in [0.0, 1.0, -2.5, 0.5, bfloat_max].into_iter().enumerate() {
            let c = b.fp_const(Type::BFLOAT, v);
            dump_const(&mut out, b, &format!("bfloat{i}"), c);
        }
        let f64_vals = [
            0.0,
            -0.0,
            1.0,
            -2.5,
            0.1,
            f64::from_bits(1),
            f64::from_bits(0x000f_ffff_ffff_ffff),
            f64::MAX,
            f64::from_bits(0x1234_0000_0000),
        ];
        for (i, v) in f64_vals.into_iter().enumerate() {
            for (label, ty) in [
                ("float", Type::FLOAT),
                ("double", Type::DOUBLE),
                ("fp128_", Type::FP128),
                ("fp80_", Type::X86_FP80),
                ("ppc", Type::PPC_FP128),
            ] {
                let c = b.fp_const(ty, v);
                assert_eq!(c.type_of(b), ty);
                dump_const(&mut out, b, &format!("{label}{i}"), c);
            }
        }
        writeln!(out, "fp zero-again {}", b.fp_const(Type::DOUBLE, 0.0).0).unwrap();
        writeln!(out, "fp constants {}", b.constant_items.len()).unwrap();
        assert_eq!(out, probe_section("fpConst"));
    }

    /// `scripts/zig-probes/fp_const_f128.zig`: every literal's `f128` bits
    /// (from the Zig literal and from `parseFloat`), its `@floatCast`s, and
    /// the constants `fpConst` stores, rebuilt from the literal's text with
    /// `ComptimeFloat::parse` and `fp_const_f128`.
    #[test]
    fn fp_const_f128_matches_zig() {
        let expected = include_str!("../../scripts/zig-probes/fp_const_f128.expected");
        let mut b = builder();
        let mut out = std::string::String::new();
        for line in expected.lines() {
            let Some(text) = line.strip_prefix("lit ") else {
                continue;
            };
            let val = ComptimeFloat::parse(text).unwrap();
            writeln!(out, "lit {text}").unwrap();
            writeln!(
                out,
                "f128 {:032x} parse {:032x}",
                val.to_bits(),
                val.to_bits()
            )
            .unwrap();
            writeln!(
                out,
                "f16 {:04x} f32 {:08x} f64 {:016x} f80 {:020x}",
                val.to_f16_bits(),
                val.to_f32().to_bits(),
                val.to_f64().to_bits(),
                val.to_f80_bits()
            )
            .unwrap();
            for (label, ty) in [
                ("half", Type::HALF),
                ("float", Type::FLOAT),
                ("double", Type::DOUBLE),
                ("fp128", Type::FP128),
                ("x86_fp80", Type::X86_FP80),
                ("ppc_fp128", Type::PPC_FP128),
            ] {
                let c = b.fp_const_f128(ty, val);
                dump_const(&mut out, &b, label, c);
            }
        }
        pretty_assertions::assert_eq!(out, expected);
    }

    #[test]
    fn fp_const_bits_is_exact() {
        let mut b = builder();
        let half = b.fp_const_bits(Type::HALF, 0x7c01);
        assert_eq!(half, b.half_const(0x7c01));
        let bfloat = b.fp_const_bits(Type::BFLOAT, 0x3fc0);
        assert_eq!(bfloat, b.bfloat_const(1.5));
        let float = b.fp_const_bits(Type::FLOAT, 0x7f80_0001);
        assert_eq!(float, b.float_const(f32::from_bits(0x7f80_0001)));
        let double = b.fp_const_bits(Type::DOUBLE, 0x3fb9_9999_9999_999a);
        assert_eq!(double, b.double_const(0.1));
        let fp128 = b.fp_const_bits(Type::FP128, 0x3ffb_9999_9999_9999_9999_9999_9999_999a);
        assert_eq!(
            fp128,
            b.fp_const_f128(Type::FP128, ComptimeFloat::parse("0.1").unwrap())
        );
        let fp80 = b.fp_const_bits(Type::X86_FP80, 0x3ffb_cccc_cccc_cccc_cccd);
        assert_eq!(
            fp80,
            b.fp_const_f128(Type::X86_FP80, ComptimeFloat::parse("0.1").unwrap())
        );
        let ppc = b.fp_const_bits(Type::PPC_FP128, 0x3c80_0000_0000_0000_3ff0_0000_0000_0000);
        assert_eq!(ppc, b.ppc_fp128_const([1.0, f64::EPSILON / 8.0]));
        assert_eq!(
            b.fp_value_bits(Type::DOUBLE, 0),
            b.fp_value(Type::DOUBLE, 0.0)
        );
    }

    #[test]
    #[should_panic]
    fn fp_const_bits_rejects_bits_above_the_format() {
        let mut b = builder();
        let _ = b.fp_const_bits(Type::HALF, 0x1_0000);
    }

    #[test]
    fn fp_conversions_of_special_values() {
        let f = ComptimeFloat::from_f64;
        assert_eq!(f(f64::INFINITY).to_f16_bits(), 0x7c00);
        assert_eq!(f(f64::NEG_INFINITY).to_f16_bits(), 0xfc00);
        assert_eq!(f(f64::NAN).to_f16_bits(), 0x7e00);
        assert_eq!(f(f64::MAX).to_f16_bits(), 0x7c00);
        assert_eq!(f(f64::from_bits(1)).to_f16_bits(), 0);
        assert_eq!(f(-f64::from_bits(1)).to_f16_bits(), 0x8000);
        assert_eq!(f(65504.0).to_f16_bits(), 0x7bff);
        assert_eq!(
            f(f64::INFINITY).to_bits(),
            0x7fff_0000_0000_0000_0000_0000_0000_0000
        );
        assert_eq!(
            f(f64::NAN).to_bits(),
            0x7fff_8000_0000_0000_0000_0000_0000_0000
        );
        assert_eq!(
            f(f64::NEG_INFINITY).to_f80_bits(),
            0xffff_8000_0000_0000_0000
        );
        assert_eq!(f(f64::NAN).to_f80_bits(), 0x7fff_c000_0000_0000_0000);
        // `fp_const` agrees with `nan_const`'s canonical NaN patterns.
        let mut b = builder();
        for ty in [
            Type::HALF,
            Type::FLOAT,
            Type::DOUBLE,
            Type::FP128,
            Type::X86_FP80,
        ] {
            assert_eq!(b.fp_const(ty, f64::NAN), b.nan_const(ty));
        }
    }

    #[test]
    #[should_panic]
    fn fp_const_rejects_non_float_types() {
        let mut b = builder();
        let _ = b.fp_const(Type::I32, 1.0);
    }

    #[test]
    #[should_panic]
    fn fp_const_bfloat_requires_bfloat_precision() {
        let mut b = builder();
        let _ = b.fp_const(Type::BFLOAT, 0.1);
    }

    /// The probe's `showConst` line.
    fn show_const(out: &mut std::string::String, b: &mut Builder, label: &str, c: Constant) {
        let ty = c.type_of(b).0;
        let zero = c.is_zero_init(b);
        let base = c.get_base(b).0;
        match c.unwrap() {
            ConstantUnwrapResult::Constant(i) => writeln!(
                out,
                "const {label} c={} tag={} type={ty} zero={zero} base={base}",
                c.0,
                b.constant_items[i as usize].tag.name(),
            ),
            ConstantUnwrapResult::Global(_) => writeln!(
                out,
                "const {label} c={} global type={ty} zero={zero} base={base}",
                c.0
            ),
        }
        .unwrap();
    }

    /// The probe's `constants` section: aggregate, splat and zero-init
    /// interning (dedup returns the same index), GEPs with vectors and
    /// inbounds/inrange, conversions, `typeOf`, `isZeroInit` and `getBase`.
    #[test]
    fn constant_interning_type_of_zero_init_and_base() {
        let mut b = builder();
        let b = &mut b;
        let mut out = std::string::String::new();
        let o = &mut out;
        let s_ty = b.struct_type(TypeStructureKind::Normal, &[Type::I8, Type::I32]);
        let p_ty = b.struct_type(TypeStructureKind::Packed, &[Type::I8, Type::I32]);
        let name = b.string(b"n");
        let named = b.opaque_type(name);
        b.named_type_set_body(named, s_ty);
        let a_ty = b.array_type(2, Type::I32);
        let v_ty = b.vector_type(TypeVectorKind::Normal, 4, Type::I32);
        let i8_1 = b.int_const(Type::I8, 1);
        let i8_0 = b.int_const(Type::I8, 0);
        let i32_2 = b.int_const(Type::I32, 2);
        let i32_3 = b.int_const(Type::I32, 3);
        let i32_0 = Constant::ZERO;
        let i32_1 = Constant::ONE;

        let c = b.struct_const(s_ty, &[i8_1, i32_2]);
        show_const(o, b, "struct", c);
        let c = b.struct_const(s_ty, &[i8_1, i32_2]);
        show_const(o, b, "struct-again", c);
        let c = b.struct_const(s_ty, &[i8_0, i32_0]);
        show_const(o, b, "struct-zero", c);
        let c = b.struct_const(p_ty, &[i8_1, i32_2]);
        show_const(o, b, "packed", c);
        let c = b.struct_const(named, &[i8_1, i32_2]);
        show_const(o, b, "named", c);
        let c = b.struct_const(named, &[i8_0, i32_0]);
        show_const(o, b, "named-zero", c);
        let c = b.array_const(a_ty, &[i32_2, i32_3]);
        show_const(o, b, "array", c);
        let c = b.array_const(a_ty, &[i32_2, i32_3]);
        show_const(o, b, "array-again", c);
        let c = b.array_const(a_ty, &[i32_0, i32_0]);
        show_const(o, b, "array-zero", c);
        let c = b.vector_const(v_ty, &[i32_0, i32_1, i32_2, i32_3]);
        show_const(o, b, "vector", c);
        let c = b.vector_const(v_ty, &[i32_0, i32_1, i32_2, i32_3]);
        show_const(o, b, "vector-again", c);
        let c = b.vector_const(v_ty, &[i32_2, i32_2, i32_2, i32_2]);
        show_const(o, b, "vector-splat", c);
        let c = b.vector_const(v_ty, &[i32_0, i32_0, i32_0, i32_0]);
        show_const(o, b, "vector-zero", c);
        let c = b.splat_const(v_ty, i32_2);
        show_const(o, b, "splat", c);
        let c = b.splat_const(Type::I32, i32_3);
        show_const(o, b, "splat-scalar", c);
        let c = b.splat_const(v_ty, i32_0);
        show_const(o, b, "splat-zero", c);
        let vf_ty = b.vector_type(TypeVectorKind::Normal, 2, Type::DOUBLE);
        let neg_zero = b.fp_const(Type::DOUBLE, -0.0);
        let c = b.splat_const(vf_ty, neg_zero);
        show_const(o, b, "splat-negzero", c);
        let pos_zero = b.fp_const(Type::DOUBLE, 0.0);
        let c = b.vector_const(vf_ty, &[neg_zero, pos_zero]);
        show_const(o, b, "vector-mixedzero", c);
        for (label, ty) in [
            ("half", Type::HALF),
            ("bfloat", Type::BFLOAT),
            ("float", Type::FLOAT),
            ("double", Type::DOUBLE),
            ("fp128", Type::FP128),
            ("x86_fp80", Type::X86_FP80),
            ("ppc_fp128", Type::PPC_FP128),
            ("token", Type::TOKEN),
            ("i1", Type::I1),
            ("i32", Type::I32),
            ("i64", Type::I64),
            ("ptr", Type::PTR),
            ("ptr4", Type::PTR_ADDRSPACE_4),
        ] {
            let c = b.zero_init_const(ty);
            show_const(o, b, &format!("zero-{label}"), c);
        }
        let c = b.zero_init_const(v_ty);
        show_const(o, b, "zero-vector", c);
        let c = b.zero_init_const(a_ty);
        show_const(o, b, "zero-array", c);
        let c = b.zero_init_const(s_ty);
        show_const(o, b, "zero-struct", c);
        let c = b.zero_init_const(named);
        show_const(o, b, "zero-named", c);
        let c = b.zero_init_const(v_ty);
        show_const(o, b, "zero-vector-again", c);
        let s = b.string(b"hi");
        let c = b.string_const(s);
        show_const(o, b, "string", c);
        let s = b.string(b"\x00\x00");
        let c = b.string_const(s);
        show_const(o, b, "string-zero", c);
        let c = b.undef_const(Type::I32);
        show_const(o, b, "undef", c);
        let c = b.poison_const(v_ty);
        show_const(o, b, "poison", c);

        let name = b.strtab_string(b"g");
        let g = b.add_variable(name, Type::I32, AddrSpace::DEFAULT);
        let name = b.strtab_string(b"g4");
        let g4 = b.add_variable(name, Type::I32, AddrSpace(4));
        let gc = g.to_const(b);
        let g4c = g4.to_const(b);
        show_const(o, b, "global", gc);
        show_const(o, b, "global4", g4c);
        let i64_1 = b.int_const(Type::I64, 1);
        let i64_2 = b.int_const(Type::I64, 2);
        use ConstantGetElementPtrKind::{Inbounds, Normal};
        let gep = b.gep_const(Normal, Type::I8, gc, None, &[i64_1]);
        show_const(o, b, "gep", gep);
        let c = b.gep_const(Normal, Type::I8, gc, None, &[i64_1]);
        show_const(o, b, "gep-again", c);
        let c = b.gep_const(Inbounds, Type::I8, gc, None, &[i64_1]);
        show_const(o, b, "gep-inbounds", c);
        let in_range = |start, end| Some(ConstantGetElementPtrInRange { start, end });
        let c = b.gep_const(Normal, Type::I8, gc, in_range(-1, 1), &[i64_1]);
        show_const(o, b, "gep-inrange", c);
        let c = b.gep_const(Normal, Type::I8, gc, in_range(-1, 1), &[i64_1]);
        show_const(o, b, "gep-inrange-again", c);
        let c = b.gep_const(Inbounds, s_ty, gc, in_range(0, 4), &[i64_1, i32_1]);
        show_const(o, b, "gep-two", c);
        let c = b.gep_const(Normal, Type::I8, g4c, None, &[i64_1]);
        show_const(o, b, "gep-as4", c);
        let v2i64_ty = b.vector_type(TypeVectorKind::Normal, 2, Type::I64);
        let v2i64 = b.vector_const(v2i64_ty, &[i64_1, i64_2]);
        writeln!(o, "types-before-vgep {}", b.type_items.len()).unwrap();
        let c = b.gep_const(Normal, Type::I32, gc, None, &[v2i64]);
        show_const(o, b, "gep-vidx", c);
        writeln!(o, "types-after-vgep {}", b.type_items.len()).unwrap();
        let sv_ty = b.vector_type(TypeVectorKind::Scalable, 2, Type::I64);
        let sv_idx = b.splat_const(sv_ty, i64_1);
        let c = b.gep_const(Normal, Type::I32, g4c, None, &[i64_2, sv_idx]);
        show_const(o, b, "gep-svidx", c);
        writeln!(o, "types-after-svgep {}", b.type_items.len()).unwrap();
        let v2ptr = b.vector_type(TypeVectorKind::Normal, 2, Type::PTR);
        let vbase = b.splat_const(v2ptr, gc);
        show_const(o, b, "vbase", vbase);
        let c = b.gep_const(Normal, Type::I32, vbase, None, &[i64_1]);
        show_const(o, b, "gep-vbase", c);
        let c = b.gep_const(Normal, Type::I32, vbase, None, &[v2i64]);
        show_const(o, b, "gep-vbase-vidx", c);
        let c = b.gep_const(Normal, Type::I32, gc, None, &[]);
        show_const(o, b, "gep-noidx", c);

        let p2i = b.conv_const(gc, Type::I64);
        show_const(o, b, "ptrtoint", p2i);
        let c = b.conv_const(p2i, Type::I32);
        show_const(o, b, "trunc", c);
        let c = b.conv_const(i64_2, Type::PTR);
        show_const(o, b, "inttoptr", c);
        let c = b.conv_const(gc, Type::PTR_ADDRSPACE_4);
        show_const(o, b, "addrspacecast", c);
        let c = b.conv_const(i64_2, Type::I64);
        show_const(o, b, "conv-same", c);
        let v2i32_ty = b.vector_type(TypeVectorKind::Normal, 2, Type::I32);
        let c = b.conv_const(v2i64, v2i32_ty);
        show_const(o, b, "vtrunc", c);
        let c = b.cast_const(ConstantTag::Bitcast, gc, Type::PTR);
        show_const(o, b, "bitcast", c);
        let add = b.bin_const(ConstantTag::Add, p2i, i64_2);
        show_const(o, b, "add", add);
        let g4i = b.conv_const(g4c, Type::I64);
        let c = b.bin_const(ConstantTag::Add, p2i, g4i);
        show_const(o, b, "add-both", c);
        let c = b.bin_const(ConstantTag::Add, i64_2, p2i);
        show_const(o, b, "add-rhs", c);
        let c = b.bin_const(ConstantTag::Sub, p2i, i64_2);
        show_const(o, b, "sub", c);
        let c = b.bin_const(ConstantTag::Sub, i64_2, p2i);
        show_const(o, b, "sub-rhs", c);
        let c = b.bin_const(ConstantTag::Xor, p2i, i64_2);
        show_const(o, b, "xor", c);
        let name = b.strtab_string(b"a");
        let alias = b.add_alias(name, Type::PTR, AddrSpace::DEFAULT, gep);
        let c = alias.to_const(b);
        show_const(o, b, "alias", c);
        let fty = b.fn_type(Type::VOID, &[], TypeFunctionKind::Normal);
        let name = b.strtab_string(b"f");
        let f = b.add_function(fty, name, AddrSpace(3));
        let c = f.to_const(b);
        show_const(o, b, "function", c);
        let c = b.dso_local_equivalent_const(f);
        show_const(o, b, "dso_local_equivalent", c);
        let c = b.no_cfi_const(f);
        show_const(o, b, "no_cfi", c);
        let c = b.block_addr_const(f, WipFunctionBlockIndex::ENTRY);
        show_const(o, b, "blockaddress", c);
        let assembly = b.string(b"nop");
        let constraints = b.string(b"");
        let info = ConstantAssemblyInfo {
            sideeffect: false,
            alignstack: false,
            inteldialect: false,
            unwind: false,
        };
        let c = b.asm_const(fty, info, assembly, constraints);
        show_const(o, b, "asm", c);
        let c = b.int_const(Type::I64, 0);
        show_const(o, b, "i64-zero", c);
        let c = b.int_const(Type::I64, -1);
        show_const(o, b, "i64-neg", c);
        let c = b.null_const(Type::PTR);
        show_const(o, b, "null", c);
        writeln!(
            o,
            "constants {} types {}",
            b.constant_items.len(),
            b.type_items.len()
        )
        .unwrap();
        assert_eq!(out, probe_section("constants"));
    }

    #[test]
    fn gep_const_stores_info_and_indices() {
        let mut b = builder();
        let name = b.strtab_string(b"g");
        let g = b
            .add_variable(name, Type::I32, AddrSpace::DEFAULT)
            .to_const(&b);
        let i64_1 = b.int_const(Type::I64, 1);
        let c = b.gep_const(
            ConstantGetElementPtrKind::Inbounds,
            Type::I8,
            g,
            Some(ConstantGetElementPtrInRange {
                start: -8,
                end: 1 << 40,
            }),
            &[i64_1, Constant::ONE],
        );
        let item = b.constant_items[c.0 as usize];
        assert_eq!(item.tag, ConstantTag::GetelementptrInbounds);
        let mut extra = b.constant_extra_data_trail::<ConstantGetElementPtr>(item.data);
        assert_eq!(extra.data.type_, Type::I8);
        assert_eq!(extra.data.base, g);
        assert_eq!(
            extra.data.info,
            ConstantGetElementPtrInfo {
                indices_len: 2,
                has_inrange: true,
                unused: 0,
            }
        );
        let indices: Vec<Constant> = extra.trail.next(2, &b);
        assert_eq!(indices, [i64_1, Constant::ONE]);
        // gleamx fix: the range follows the indices, start then end, low word first.
        let words: Vec<u32> = extra.trail.next(4, &b);
        assert_eq!(words, [-8i32 as u32, u32::MAX, 0, 1 << 8]);
        assert_eq!(
            ConstantGetElementPtr::in_range(item.data, &b),
            Some(ConstantGetElementPtrInRange {
                start: -8,
                end: 1 << 40,
            })
        );
        // The range is part of the key.
        let none = b.gep_const(ConstantGetElementPtrKind::Normal, Type::I8, g, None, &[]);
        let ranged = |b: &mut Builder, end| {
            b.gep_const(
                ConstantGetElementPtrKind::Normal,
                Type::I8,
                g,
                Some(ConstantGetElementPtrInRange { start: 0, end }),
                &[],
            )
        };
        let r1 = ranged(&mut b, 1);
        assert_ne!(none, r1);
        assert_eq!(ranged(&mut b, 1), r1);
        assert_ne!(ranged(&mut b, 2), r1);
        assert_eq!(
            ConstantGetElementPtr::in_range(b.constant_items[none.0 as usize].data, &b),
            None
        );
    }

    #[test]
    #[should_panic]
    fn gep_const_rejects_mismatched_vector_indices() {
        let mut b = builder();
        let i64_1 = b.int_const(Type::I64, 1);
        let v2 = b.vector_type(TypeVectorKind::Normal, 2, Type::I64);
        let v4 = b.vector_type(TypeVectorKind::Normal, 4, Type::I64);
        let a = b.splat_const(v2, i64_1);
        let c = b.splat_const(v4, i64_1);
        let base = b.null_const(Type::PTR);
        let _ = b.gep_const(
            ConstantGetElementPtrKind::Normal,
            Type::I8,
            base,
            None,
            &[a, c],
        );
    }

    #[test]
    #[should_panic]
    fn gep_const_rejects_scalable_and_fixed_vector_indices() {
        let mut b = builder();
        let i64_1 = b.int_const(Type::I64, 1);
        let v2 = b.vector_type(TypeVectorKind::Normal, 2, Type::I64);
        let nxv2 = b.vector_type(TypeVectorKind::Scalable, 2, Type::I64);
        let a = b.splat_const(v2, i64_1);
        let c = b.splat_const(nxv2, i64_1);
        let base = b.null_const(Type::PTR);
        let _ = b.gep_const(
            ConstantGetElementPtrKind::Normal,
            Type::I8,
            base,
            None,
            &[a, c],
        );
    }

    #[test]
    #[should_panic]
    fn gep_const_rejects_non_integer_indices() {
        let mut b = builder();
        let base = b.null_const(Type::PTR);
        let _ = b.gep_const(
            ConstantGetElementPtrKind::Normal,
            Type::I8,
            base,
            None,
            &[base],
        );
    }

    #[test]
    #[should_panic]
    fn struct_const_rejects_field_count_mismatch() {
        let mut b = builder();
        let s = b.struct_type(TypeStructureKind::Normal, &[Type::I32, Type::I32]);
        let _ = b.struct_const(s, &[Constant::ONE]);
    }

    #[test]
    #[should_panic]
    fn struct_const_rejects_field_type_mismatch() {
        let mut b = builder();
        let s = b.struct_type(TypeStructureKind::Normal, &[Type::I32]);
        let _ = b.struct_const(s, &[Constant::TRUE]);
    }

    #[test]
    #[should_panic]
    fn array_const_rejects_length_mismatch() {
        let mut b = builder();
        let a = b.array_type(3, Type::I32);
        let _ = b.array_const(a, &[Constant::ONE]);
    }

    #[test]
    #[should_panic]
    fn vector_const_rejects_non_vector_types() {
        let mut b = builder();
        let a = b.array_type(1, Type::I32);
        let _ = b.vector_const(a, &[Constant::ONE]);
    }

    #[test]
    #[should_panic]
    fn splat_const_rejects_scalar_type_mismatch() {
        let mut b = builder();
        let v = b.vector_type(TypeVectorKind::Normal, 2, Type::I64);
        let _ = b.splat_const(v, Constant::ONE);
    }

    #[test]
    #[should_panic]
    fn zero_init_const_rejects_void() {
        let mut b = builder();
        let _ = b.zero_init_const(Type::VOID);
    }

    #[test]
    #[should_panic]
    fn zero_init_const_rejects_function_types() {
        let mut b = builder();
        let f = b.fn_type(Type::VOID, &[], TypeFunctionKind::Normal);
        let _ = b.zero_init_const(f);
    }

    #[test]
    fn zero_init_const_of_wide_vectors_and_arrays_is_one_item() {
        let mut b = builder();
        let a = b.array_type(1 << 40, Type::I8);
        let c = b.zero_init_const(a);
        assert_eq!(
            b.constant_items[c.0 as usize],
            ConstantItem {
                tag: ConstantTag::Zeroinitializer,
                data: a.0,
            }
        );
        assert!(c.is_zero_init(&b));
        assert_eq!(c.type_of(&mut b), a);
        let nxv = b.vector_type(TypeVectorKind::Scalable, 4, Type::I32);
        let c = b.zero_init_const(nxv);
        assert_eq!(
            b.constant_items[c.0 as usize].tag,
            ConstantTag::Zeroinitializer
        );
        assert_eq!(b.splat_const(nxv, Constant::ZERO), c);
    }

    /// Every pair class of `convTag`.
    #[test]
    fn conv_tag_table() {
        use ConstantCastSignedness::{Signed as S, Unneeded as N, Unsigned as U};
        use FunctionInstructionTag as T;
        let mut b = builder();
        let v4f32 = b.vector_type(TypeVectorKind::Normal, 4, Type::FLOAT);
        let v4f64 = b.vector_type(TypeVectorKind::Normal, 4, Type::DOUBLE);
        let v4i32 = b.vector_type(TypeVectorKind::Normal, 4, Type::I32);
        let v4i64 = b.vector_type(TypeVectorKind::Normal, 4, Type::I64);
        let v4ptr = b.vector_type(TypeVectorKind::Normal, 4, Type::PTR);
        let cases = [
            (N, Type::FLOAT, N, Type::DOUBLE, T::Fpext),
            (N, Type::HALF, N, Type::X86_FP80, T::Fpext),
            (N, Type::FP128, N, Type::DOUBLE, T::Fptrunc),
            (N, v4f64, N, v4f32, T::Fptrunc),
            (N, Type::DOUBLE, U, Type::I32, T::Fptoui),
            (N, Type::DOUBLE, S, Type::I32, T::Fptosi),
            (N, v4f32, S, v4i32, T::Fptosi),
            (U, Type::I32, N, Type::FLOAT, T::Uitofp),
            (S, Type::I32, N, Type::FLOAT, T::Sitofp),
            (S, v4i64, N, v4f64, T::Sitofp),
            (U, Type::I8, N, Type::I32, T::Zext),
            (S, Type::I8, N, Type::I32, T::Sext),
            (S, v4i32, U, v4i64, T::Sext),
            (U, Type::I64, U, Type::I32, T::TruncNuw),
            (S, Type::I64, U, Type::I32, T::TruncNuw),
            (U, Type::I64, S, Type::I32, T::TruncNuwNsw),
            (S, Type::I64, S, Type::I32, T::TruncNsw),
            (N, Type::I64, S, Type::I32, T::TruncNsw),
            (U, Type::I64, N, Type::I32, T::Trunc),
            (N, v4i64, N, v4i32, T::Trunc),
            (N, Type::I64, N, Type::PTR, T::Inttoptr),
            (N, v4i64, N, v4ptr, T::Inttoptr),
            (N, Type::PTR, N, Type::I64, T::Ptrtoint),
            (N, Type::PTR, N, Type::PTR_ADDRSPACE_4, T::Addrspacecast),
        ];
        for (val_signedness, val_ty, ty_signedness, ty, expected) in cases {
            assert_eq!(
                b.conv_tag(val_signedness, val_ty, ty_signedness, ty),
                expected,
                "{val_ty:?} -> {ty:?}"
            );
        }
    }

    fn conv_tag_panics(
        val_signedness: ConstantCastSignedness,
        val_ty: Type,
        ty_signedness: ConstantCastSignedness,
        ty: Type,
    ) -> bool {
        std::panic::catch_unwind(move || {
            let mut b = builder();
            let _ = b.conv_tag(val_signedness, val_ty, ty_signedness, ty);
        })
        .is_err()
    }

    #[test]
    #[cfg_attr(
        not(panic = "unwind"),
        ignore = "needs unwinding to observe the panics"
    )]
    fn conv_tag_unreachable_pairs() {
        use ConstantCastSignedness::{Signed as S, Unneeded as N};
        // Same type, equal widths, unneeded signedness where one is required,
        // and pairs with no conversion.
        assert!(conv_tag_panics(N, Type::I32, N, Type::I32));
        assert!(conv_tag_panics(N, Type::FP128, N, Type::PPC_FP128));
        assert!(conv_tag_panics(N, Type::FLOAT, N, Type::I32));
        assert!(conv_tag_panics(N, Type::I32, N, Type::FLOAT));
        assert!(conv_tag_panics(N, Type::I8, N, Type::I32));
        assert!(conv_tag_panics(S, Type::FLOAT, S, Type::PTR));
        assert!(conv_tag_panics(S, Type::PTR, S, Type::FLOAT));
    }

    /// Every pair class of `convConstTag`.
    #[test]
    fn conv_const_tag_table() {
        let mut b = builder();
        let v2i64 = b.vector_type(TypeVectorKind::Normal, 2, Type::I64);
        let v2i8 = b.vector_type(TypeVectorKind::Normal, 2, Type::I8);
        let v2ptr = b.vector_type(TypeVectorKind::Normal, 2, Type::PTR);
        let v2ptr4 = b.vector_type(TypeVectorKind::Normal, 2, Type::PTR_ADDRSPACE_4);
        let cases = [
            (Type::I64, Type::I32, ConstantTag::Trunc),
            (v2i64, v2i8, ConstantTag::Trunc),
            (Type::I64, Type::PTR, ConstantTag::Inttoptr),
            (v2i64, v2ptr, ConstantTag::Inttoptr),
            (Type::PTR, Type::I64, ConstantTag::Ptrtoint),
            (v2ptr, v2i64, ConstantTag::Ptrtoint),
            (Type::PTR, Type::PTR_ADDRSPACE_4, ConstantTag::Addrspacecast),
            (v2ptr, v2ptr4, ConstantTag::Addrspacecast),
        ];
        for (val_ty, ty, expected) in cases {
            assert_eq!(b.conv_const_tag(val_ty, ty), expected);
        }
        // Needs unwinding to observe the panics (wasm32 aborts instead).
        #[cfg(panic = "unwind")]
        for (val_ty, ty) in [
            (Type::I8, Type::I32),
            (Type::I32, Type::I32),
            (Type::FLOAT, Type::DOUBLE),
            (Type::I32, Type::FLOAT),
            (Type::PTR, Type::FLOAT),
        ] {
            let panicked = std::panic::catch_unwind(move || {
                let mut b = builder();
                let _ = b.conv_const_tag(val_ty, ty);
            })
            .is_err();
            assert!(panicked, "{val_ty:?} -> {ty:?}");
        }
    }
}
