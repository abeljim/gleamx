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
        Shl = 36 => "shl",
        Xor = 37 => "xor",
        Asm = 38 => "asm",
        AsmSideeffect = 39 => "asm sideeffect",
        AsmAlignstack = 40 => "asm alignstack",
        AsmSideeffectAlignstack = 41 => "asm sideeffect alignstack",
        AsmInteldialect = 42 => "asm inteldialect",
        AsmSideeffectInteldialect = 43 => "asm sideeffect inteldialect",
        AsmAlignstackInteldialect = 44 => "asm alignstack inteldialect",
        AsmSideeffectAlignstackInteldialect = 45 => "asm sideeffect alignstack inteldialect",
        AsmUnwind = 46 => "asm unwind",
        AsmSideeffectUnwind = 47 => "asm sideeffect unwind",
        AsmAlignstackUnwind = 48 => "asm alignstack unwind",
        AsmSideeffectAlignstackUnwind = 49 => "asm sideeffect alignstack unwind",
        AsmInteldialectUnwind = 50 => "asm inteldialect unwind",
        AsmSideeffectInteldialectUnwind = 51 => "asm sideeffect inteldialect unwind",
        AsmAlignstackInteldialectUnwind = 52 => "asm alignstack inteldialect unwind",
        AsmSideeffectAlignstackInteldialectUnwind = 53 => "asm sideeffect alignstack inteldialect unwind",
    }
}

crate::impl_extra_word_enum!(ConstantTag);

impl ConstantTag {
    // zig: Builder.zig:8535 toBinaryOpcode
    pub fn to_binary_opcode(self) -> BinaryOpcode {
        match self {
            ConstantTag::Add | ConstantTag::AddNsw | ConstantTag::AddNuw => BinaryOpcode::Add,
            ConstantTag::Sub | ConstantTag::SubNsw | ConstantTag::SubNuw => BinaryOpcode::Sub,
            ConstantTag::Shl => BinaryOpcode::Shl,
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
    }
}

crate::zig_enum! {
    /// `Constant.GetElementPtr.Kind`.
    pub enum ConstantGetElementPtrKind: u8, bits = 1 {
        Normal = 0 => "normal",
        Inbounds = 1 => "inbounds",
    }
}

/// `Constant.GetElementPtr.InRangeIndex`: `enum(u16) { none = maxInt(u16), _ }`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(transparent)]
pub struct ConstantGetElementPtrInRangeIndex(pub u16);

impl ConstantGetElementPtrInRangeIndex {
    pub const NONE: ConstantGetElementPtrInRangeIndex = ConstantGetElementPtrInRangeIndex(u16::MAX);
}

crate::impl_packed_newtype!(ConstantGetElementPtrInRangeIndex => 16);

crate::packed_struct! {
    /// `Constant.GetElementPtr.Info`.
    pub struct ConstantGetElementPtrInfo: u32 {
        pub indices_len: u16,
        pub inrange: ConstantGetElementPtrInRangeIndex,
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

    pub fn type_of(self, builder: &mut Builder) -> Type {
        todo!("port: Builder.zig:8671 typeOf")
    }

    pub fn is_zero_init(self, builder: &Builder) -> bool {
        todo!("port: Builder.zig:8767 isZeroInit")
    }

    pub fn get_base(self, builder: &Builder) -> GlobalIndex {
        todo!("port: Builder.zig:8808 getBase")
    }

    // zig: Builder.zig:8848 format
    pub(crate) fn format(data: &ConstantFormatData<'_>, w: &mut dyn fmt::Write) -> fmt::Result {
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
            write!(w, "{} ", ty.fmt(builder, TypeFormatDataMode::Percent))?;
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
                        w.write_str(&format_big_int_decimal(limbs, positive))?;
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
                            write!(w, "{}", val.fmt(builder, percent))?;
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
                            write!(w, "{}", extra.value.fmt(builder, percent))?;
                        }
                        w.write_char('>')?;
                    }
                    ConstantTag::String => {
                        write!(w, "c{}", String(item.data).fmt_q(builder))?;
                    }
                    tag @ ConstantTag::Blockaddress => {
                        let extra = builder.constant_extra_data::<ConstantBlockAddress>(item.data);
                        let function = extra.function.ptr_const(builder);
                        let global = function.global;
                        let block = extra.block.to_inst(function);
                        write!(w, "{}({}, ", tag.name(), global.fmt(builder))?;
                        write!(
                            w,
                            "{})",
                            block.fmt(extra.function, builder, FormatFlags::default())
                        )?;
                    }
                    tag @ (ConstantTag::DsoLocalEquivalent | ConstantTag::NoCfi) => {
                        let function = FunctionIndex(item.data);
                        write!(
                            w,
                            "{} {}",
                            tag.name(),
                            function.ptr_const(builder).global.fmt(builder)
                        )?;
                    }
                    tag @ (ConstantTag::Trunc
                    | ConstantTag::Ptrtoint
                    | ConstantTag::Inttoptr
                    | ConstantTag::Bitcast
                    | ConstantTag::Addrspacecast) => {
                        let extra = builder.constant_extra_data::<ConstantCast>(item.data);
                        write!(w, "{} ({}", tag.name(), extra.val.fmt(builder, percent))?;
                        write!(
                            w,
                            " to {})",
                            extra.type_.fmt(builder, TypeFormatDataMode::Percent)
                        )?;
                    }
                    tag @ (ConstantTag::Getelementptr | ConstantTag::GetelementptrInbounds) => {
                        let mut extra =
                            builder.constant_extra_data_trail::<ConstantGetElementPtr>(item.data);
                        let indices: Vec<Constant> = extra
                            .trail
                            .next(extra.data.info.indices_len as u32, builder);
                        write!(
                            w,
                            "{} ({}, ",
                            tag.name(),
                            extra.data.type_.fmt(builder, TypeFormatDataMode::Percent)
                        )?;
                        write!(w, "{}", extra.data.base.fmt(builder, percent))?;
                        for index in indices {
                            write!(w, ", {}", index.fmt(builder, percent))?;
                        }
                        w.write_char(')')?;
                    }
                    tag @ (ConstantTag::Add
                    | ConstantTag::AddNsw
                    | ConstantTag::AddNuw
                    | ConstantTag::Sub
                    | ConstantTag::SubNsw
                    | ConstantTag::SubNuw
                    | ConstantTag::Shl
                    | ConstantTag::Xor) => {
                        let extra = builder.constant_extra_data::<ConstantBinary>(item.data);
                        write!(w, "{} ({}, ", tag.name(), extra.lhs.fmt(builder, percent))?;
                        write!(w, "{})", extra.rhs.fmt(builder, percent))?;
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
                        write!(
                            w,
                            "{} {}, {}",
                            tag.name(),
                            extra.assembly.fmt_q(builder),
                            extra.constraints.fmt_q(builder),
                        )?;
                    }
                }
            }
            ConstantUnwrapResult::Global(global) => write!(w, "{}", global.fmt(builder))?,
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

    /// Upstream reaches the builder through `wip.builder` (a mutable pointer
    /// inside a const `WipFunction`); see the phase-2 note in `PORTING.md`.
    pub fn type_of_wip(self, wip: &WipFunction<'_>) -> Type {
        todo!("port: Builder.zig:9147 typeOfWip")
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
    pub(crate) fn format(data: &ValueFormatData<'_>, w: &mut dyn fmt::Write) -> fmt::Result {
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

impl Builder {
    // zig: Builder.zig:10560 intConst
    pub fn int_const(&mut self, ty: Type, value: impl Into<BigInt>) -> Constant {
        let int_value: BigInt = value.into();
        self.big_int_const(ty, &int_value)
    }

    // zig: Builder.zig:10576 intValue
    pub fn int_value(&mut self, ty: Type, value: impl Into<BigInt>) -> Value {
        self.int_const(ty, value).to_value()
    }

    // zig: Builder.zig:10580 bigIntConst
    pub fn big_int_const(&mut self, ty: Type, value: &BigInt) -> Constant {
        self.constant_map.ensure_unused_capacity(1);
        self.constant_items.reserve(1);
        let (_, limbs) = constant_zig_big_int_parts(value);
        self.constant_limbs
            .reserve(ConstantInteger::LIMBS + limbs.len());
        self.big_int_const_assume_capacity(ty, value)
    }

    // zig: Builder.zig:10587 bigIntValue
    pub fn big_int_value(&mut self, ty: Type, value: &BigInt) -> Value {
        self.big_int_const(ty, value).to_value()
    }

    /// `comptime val: comptime_float` is modelled as `f64`.
    pub fn fp_const(&mut self, ty: Type, val: f64) -> Constant {
        todo!("port: Builder.zig:10591 fpConst")
    }

    // zig: Builder.zig:10604 fpValue
    pub fn fp_value(&mut self, ty: Type, value: f64) -> Value {
        self.fp_const(ty, value).to_value()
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
            Type::PPC_FP128 => self.ppc_fp128_const([f64::from_bits(0x7ff8_0000_0000_0000); 2]),
            _ => unreachable!(),
        }
    }

    // zig: Builder.zig:10621 nanValue
    pub fn nan_value(&mut self, ty: Type) -> Value {
        self.nan_const(ty).to_value()
    }

    /// `val: f16`, passed as its IEEE binary16 bits.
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

    // zig: Builder.zig:10634 bfloatConst
    pub fn bfloat_const(&mut self, val: f32) -> Constant {
        self.ensure_unused_constant_capacity::<NoExtra>(1, 0);
        self.bfloat_const_assume_capacity(val)
    }

    // zig: Builder.zig:10639 bfloatValue
    pub fn bfloat_value(&mut self, value: f32) -> Value {
        self.bfloat_const(value).to_value()
    }

    // zig: Builder.zig:10643 floatConst
    pub fn float_const(&mut self, val: f32) -> Constant {
        self.ensure_unused_constant_capacity::<NoExtra>(1, 0);
        self.float_const_assume_capacity(val)
    }

    // zig: Builder.zig:10648 floatValue
    pub fn float_value(&mut self, value: f32) -> Value {
        self.float_const(value).to_value()
    }

    // zig: Builder.zig:10652 doubleConst
    pub fn double_const(&mut self, val: f64) -> Constant {
        self.ensure_unused_constant_capacity::<ConstantDouble>(1, 0);
        self.double_const_assume_capacity(val)
    }

    // zig: Builder.zig:10657 doubleValue
    pub fn double_value(&mut self, value: f64) -> Value {
        self.double_const(value).to_value()
    }

    /// `val: f128`, passed as its IEEE binary128 bits.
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

    /// `val: f80`, passed as its x87 extended-precision bits (low 80 bits).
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
        inrange: Option<u16>,
        indices: &[Constant],
    ) -> Constant {
        self.ensure_unused_type_capacity::<TypeVector>(1, 0);
        self.ensure_unused_constant_capacity::<ConstantGetElementPtr>(1, indices.len());
        self.gep_const_assume_capacity(kind, ty, base, inrange, indices)
    }

    // zig: Builder.zig:10857 gepValue
    pub fn gep_value(
        &mut self,
        kind: ConstantGetElementPtrKind,
        ty: Type,
        base: Constant,
        inrange: Option<u16>,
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

        let tag = if positive {
            ConstantTag::PositiveInteger
        } else {
            ConstantTag::NegativeInteger
        };
        let constant_items = &self.constant_items;
        let constant_limbs = &self.constant_limbs;
        let gop = self.constant_map.get_or_put_assume_capacity_adapted(
            hash_of(&(tag, ty, limbs.as_slice())),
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
                ty == rhs_extra.type_ && limbs.as_slice() == rhs_limbs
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
            self.constant_limbs.extend_from_slice(&limbs);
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

    pub(crate) fn struct_const_assume_capacity(&mut self, ty: Type, vals: &[Constant]) -> Constant {
        todo!("port: Builder.zig:12644 structConstAssumeCapacity")
    }

    pub(crate) fn array_const_assume_capacity(&mut self, ty: Type, vals: &[Constant]) -> Constant {
        todo!("port: Builder.zig:12674 arrayConstAssumeCapacity")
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

    pub(crate) fn vector_const_assume_capacity(&mut self, ty: Type, vals: &[Constant]) -> Constant {
        todo!("port: Builder.zig:12708 vectorConstAssumeCapacity")
    }

    pub(crate) fn splat_const_assume_capacity(&mut self, ty: Type, val: Constant) -> Constant {
        todo!("port: Builder.zig:12724 splatConstAssumeCapacity")
    }

    pub(crate) fn zero_init_const_assume_capacity(&mut self, ty: Type) -> Constant {
        todo!("port: Builder.zig:12758 zeroInitConstAssumeCapacity")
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

    pub(crate) fn conv_tag(
        &mut self,
        val_signedness: ConstantCastSignedness,
        val_ty: Type,
        ty_signedness: ConstantCastSignedness,
        ty: Type,
    ) -> FunctionInstructionTag {
        todo!("port: Builder.zig:12875 convTag")
    }

    pub(crate) fn conv_const_tag(&mut self, val_ty: Type, ty: Type) -> ConstantTag {
        todo!("port: Builder.zig:12931 convConstTag")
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
    pub(crate) fn gep_const_assume_capacity(
        &mut self,
        kind: ConstantGetElementPtrKind,
        ty: Type,
        base: Constant,
        inrange: Option<u16>,
        indices: &[Constant],
    ) -> Constant {
        todo!("port: Builder.zig:12995 gepConstAssumeCapacity")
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
            | ConstantTag::Shl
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
            inrange: ConstantGetElementPtrInRangeIndex(0xabcd),
        };
        assert_eq!(ConstantGetElementPtrInfo::BITS, 32);
        assert_eq!(info.to_bits(), 0xabcd_1234);
        assert_eq!(ConstantGetElementPtrInfo::from_bits(0xabcd_1234), info);
        assert_eq!(info.to_word(), 0xabcd_1234);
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
        assert_eq!(ConstantTag::ALL.len(), 54);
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
                inrange: ConstantGetElementPtrInRangeIndex::NONE,
            },
        }
        .to_extra(&mut extra);
        ConstantCast {
            val: Constant(4),
            type_: Type(5),
        }
        .to_extra(&mut extra);
        assert_eq!(extra, [1, 2, 0xffff_0003, 4, 5]);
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
}
