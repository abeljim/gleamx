//! Bitcode output: `Producer` and `toBitcode` (Builder.zig 14602-16674).
//!
//! Ported from the Zig compiler's `lib/std/zig/llvm/Builder.zig` (Zig 0.17.1),
//! https://codeberg.org/ziglang/zig, MIT licensed. See `UPSTREAM.md`.

use super::*;

use crate::intern::IndexSet;

use crate::bitcode_writer::{
    AbbrevOp, Adapter, BitcodeWriter, BlockAbbrev, BlockWriter, WidthType,
};
use crate::ir;
use crate::ir::{
    FixedMetadataKind, IdentificationBlock, IdentificationBlockEpoch, IdentificationBlockVersion,
    ModuleBlock, ModuleBlockAlias, ModuleBlockComdat, ModuleBlockConstantsBlock,
    ModuleBlockConstantsBlockAggregate, ModuleBlockConstantsBlockBinary,
    ModuleBlockConstantsBlockBlockAddress, ModuleBlockConstantsBlockCString,
    ModuleBlockConstantsBlockCast, ModuleBlockConstantsBlockCode, ModuleBlockConstantsBlockDouble,
    ModuleBlockConstantsBlockDsoLocalEquivalentOrNoCfi, ModuleBlockConstantsBlockFloat,
    ModuleBlockConstantsBlockFp80, ModuleBlockConstantsBlockFp128, ModuleBlockConstantsBlockHalf,
    ModuleBlockConstantsBlockInteger, ModuleBlockConstantsBlockNull,
    ModuleBlockConstantsBlockPoison, ModuleBlockConstantsBlockSetType,
    ModuleBlockConstantsBlockString, ModuleBlockConstantsBlockUndef, ModuleBlockFunction,
    ModuleBlockFunctionBlock, ModuleBlockFunctionBlockAlloca, ModuleBlockFunctionBlockAllocaFlags,
    ModuleBlockFunctionBlockAtomicRmw, ModuleBlockFunctionBlockBinary,
    ModuleBlockFunctionBlockBinaryExact, ModuleBlockFunctionBlockBinaryFast,
    ModuleBlockFunctionBlockBinaryNoWrap, ModuleBlockFunctionBlockBinaryNoWrapFlags,
    ModuleBlockFunctionBlockBrConditional, ModuleBlockFunctionBlockBrUnconditional,
    ModuleBlockFunctionBlockCall, ModuleBlockFunctionBlockCallCallType,
    ModuleBlockFunctionBlockCallFast, ModuleBlockFunctionBlockCallFastCallType,
    ModuleBlockFunctionBlockCast, ModuleBlockFunctionBlockCmp, ModuleBlockFunctionBlockCmpFast,
    ModuleBlockFunctionBlockCmpXchg, ModuleBlockFunctionBlockColdOperandBundle,
    ModuleBlockFunctionBlockDebugLoc, ModuleBlockFunctionBlockDebugLocAgain,
    ModuleBlockFunctionBlockDeclareBlocks, ModuleBlockFunctionBlockExtractElement,
    ModuleBlockFunctionBlockExtractValue, ModuleBlockFunctionBlockFNeg,
    ModuleBlockFunctionBlockFNegFast, ModuleBlockFunctionBlockFence,
    ModuleBlockFunctionBlockGetElementPtr, ModuleBlockFunctionBlockIndirectBr,
    ModuleBlockFunctionBlockInsertElement, ModuleBlockFunctionBlockInsertValue,
    ModuleBlockFunctionBlockLoad, ModuleBlockFunctionBlockLoadAtomic,
    ModuleBlockFunctionBlockMetadataAttachmentBlock,
    ModuleBlockFunctionBlockMetadataAttachmentBlockAttachmentGlobalSingle,
    ModuleBlockFunctionBlockMetadataAttachmentBlockAttachmentInstructionSingle,
    ModuleBlockFunctionBlockMetadataBlock, ModuleBlockFunctionBlockMetadataBlockValue,
    ModuleBlockFunctionBlockRet, ModuleBlockFunctionBlockRetVoid, ModuleBlockFunctionBlockSelect,
    ModuleBlockFunctionBlockSelectFast, ModuleBlockFunctionBlockShuffleVector,
    ModuleBlockFunctionBlockStore, ModuleBlockFunctionBlockStoreAtomic,
    ModuleBlockFunctionBlockTruncNoWrap, ModuleBlockFunctionBlockTruncNoWrapFlags,
    ModuleBlockFunctionBlockUnreachable, ModuleBlockFunctionBlockVaArg,
    ModuleBlockFunctionBlockValueSymtabBlock, ModuleBlockFunctionBlockValueSymtabBlockBlockEntry,
    ModuleBlockFunctionBlockValueSymtabBlockEntry, ModuleBlockMetadataBlock,
    ModuleBlockMetadataBlockBasicType, ModuleBlockMetadataBlockCode,
    ModuleBlockMetadataBlockCompileUnit, ModuleBlockMetadataBlockCompositeType,
    ModuleBlockMetadataBlockConstant, ModuleBlockMetadataBlockDerivedType,
    ModuleBlockMetadataBlockEnumerator, ModuleBlockMetadataBlockEnumeratorFlags,
    ModuleBlockMetadataBlockExpression, ModuleBlockMetadataBlockFile,
    ModuleBlockMetadataBlockGlobalDeclAttachment, ModuleBlockMetadataBlockGlobalVar,
    ModuleBlockMetadataBlockGlobalVarExpression, ModuleBlockMetadataBlockLexicalBlock,
    ModuleBlockMetadataBlockLocalVar, ModuleBlockMetadataBlockLocation,
    ModuleBlockMetadataBlockName, ModuleBlockMetadataBlockNamedNode, ModuleBlockMetadataBlockNode,
    ModuleBlockMetadataBlockParameter, ModuleBlockMetadataBlockStrings,
    ModuleBlockMetadataBlockSubprogram, ModuleBlockMetadataBlockSubrange,
    ModuleBlockMetadataBlockSubroutineType, ModuleBlockMetadataKindBlock,
    ModuleBlockMetadataKindBlockKind, ModuleBlockOperandBundleTagsBlock,
    ModuleBlockOperandBundleTagsBlockOperandBundleTag, ModuleBlockParamattrBlock,
    ModuleBlockParamattrBlockEntry, ModuleBlockParamattrGroupBlock, ModuleBlockString,
    ModuleBlockTypeBlock, ModuleBlockTypeBlockArray, ModuleBlockTypeBlockCode,
    ModuleBlockTypeBlockFunction, ModuleBlockTypeBlockInteger, ModuleBlockTypeBlockNumEntry,
    ModuleBlockTypeBlockOpaque, ModuleBlockTypeBlockPointer, ModuleBlockTypeBlockSimple,
    ModuleBlockTypeBlockStructAnon, ModuleBlockTypeBlockStructName,
    ModuleBlockTypeBlockStructNamed, ModuleBlockTypeBlockTarget, ModuleBlockTypeBlockVector,
    ModuleBlockVariable, ModuleBlockVariableAddrSpaceAndIsConst, ModuleBlockVersion, StrtabBlock,
    StrtabBlockBlob,
};

/// `Producer`: the IDENTIFICATION block's producer name and version.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Producer<'a> {
    pub name: &'a [u8],
    /// `std.SemanticVersion`; `toBitcode` reads only the numeric part.
    pub version: SemanticVersion,
}

/// `std.dwarf.ATE` values written by `toBitcode`.
mod dw_ate {
    pub const BOOLEAN: u32 = 0x02;
    pub const FLOAT: u32 = 0x04;
    pub const SIGNED: u32 = 0x05;
    pub const UNSIGNED: u32 = 0x07;
}

/// `std.dwarf.TAG` values written by `toBitcode`.
mod dw_tag {
    pub const ARRAY_TYPE: u32 = 0x01;
    pub const ENUMERATION_TYPE: u32 = 0x04;
    pub const MEMBER: u32 = 0x0d;
    pub const POINTER_TYPE: u32 = 0x0f;
    pub const STRUCTURE_TYPE: u32 = 0x13;
    pub const TYPEDEF: u32 = 0x16;
    pub const UNION_TYPE: u32 = 0x17;
}

/// `ConstantAdapter`, a type local to upstream's `toBitcode`: maps constants
/// to their value ids (globals first, then `constant_items`).
#[derive(Clone, Copy)]
struct ConstantAdapter<'a> {
    builder: &'a Builder,
    globals: &'a IndexSet<GlobalIndex>,
}

impl ConstantAdapter<'_> {
    /// Upstream (local to `toBitcode`): `ConstantAdapter.getConstantIndex`.
    fn get_constant_index(&self, constant: Constant) -> u32 {
        match constant.unwrap() {
            ConstantUnwrapResult::Constant(c) => c + self.num_globals(),
            ConstantUnwrapResult::Global(global) => {
                let index = self
                    .globals
                    .get_index_of(&global.unwrap(self.builder))
                    .unwrap();
                u32::try_from(index).unwrap()
            }
        }
    }

    /// Upstream (local to `toBitcode`): `ConstantAdapter.numConstants`.
    fn num_constants(&self) -> u32 {
        u32::try_from(self.globals.len() + self.builder.constant_items.len()).unwrap()
    }

    /// Upstream (local to `toBitcode`): `ConstantAdapter.numGlobals`.
    fn num_globals(&self) -> u32 {
        u32::try_from(self.globals.len()).unwrap()
    }
}

/// Upstream (local to `toBitcode`): `ConstantAdapter.get`.
impl Adapter for ConstantAdapter<'_> {
    fn constant(&self, constant: Constant) -> u32 {
        self.get_constant_index(constant)
    }
}

/// `MetadataAdapter`, a type local to upstream's `toBitcode`: maps metadata
/// to its id in the module-level METADATA block (strings first, then nodes),
/// and constants as [`ConstantAdapter`] does.
#[derive(Clone, Copy)]
struct MetadataAdapter<'a> {
    constant_adapter: ConstantAdapter<'a>,
}

impl MetadataAdapter<'_> {
    /// Upstream (local to `toBitcode`): `MetadataAdapter.getMetadataIndex`.
    fn get_metadata_index(&self, metadata: Metadata) -> u32 {
        let builder = self.constant_adapter.builder;
        let unwrapped_metadata = metadata.unwrap(builder);
        match unwrapped_metadata.kind {
            MetadataKind::String => unwrapped_metadata.index,
            MetadataKind::Node => {
                u32::try_from(builder.metadata_string_map.count()).unwrap()
                    + unwrapped_metadata.index
            }
            MetadataKind::Forward | MetadataKind::Local => unreachable!(),
        }
    }

    /// Upstream (local to `toBitcode`): `MetadataAdapter.getOptionalMetadataIndex`.
    fn get_optional_metadata_index(&self, metadata: MetadataOptional) -> u32 {
        match metadata.unwrap() {
            Some(m) => 1 + self.get_metadata_index(m),
            None => 0,
        }
    }
}

/// Upstream (local to `toBitcode`): `MetadataAdapter.get`.
impl Adapter for MetadataAdapter<'_> {
    fn metadata(&self, metadata: Metadata) -> u32 {
        self.get_metadata_index(metadata)
    }
    fn metadata_optional(&self, metadata: MetadataOptional) -> u32 {
        self.get_optional_metadata_index(metadata)
    }
    fn metadata_string(&self, metadata: MetadataString) -> u32 {
        self.get_metadata_index(metadata.to_metadata())
    }
    fn metadata_string_optional(&self, metadata: MetadataStringOptional) -> u32 {
        self.get_optional_metadata_index(metadata.to_metadata())
    }
    fn constant(&self, constant: Constant) -> u32 {
        self.constant_adapter.get_constant_index(constant)
    }
}

/// `FunctionAdapter`, a type local to upstream's `toBitcode`: maps values to
/// relative value ids within a function block.
#[derive(Clone, Copy)]
struct FunctionAdapter<'a> {
    metadata_adapter: MetadataAdapter<'a>,
    func: &'a Function,
    instruction_index: FunctionInstructionIndex,
}

impl FunctionAdapter<'_> {
    /// Upstream (local to `toBitcode`): `FunctionAdapter.getValueIndex`.
    fn get_value_index(&self, value: Value) -> u32 {
        match value.unwrap() {
            ValueUnwrapResult::Instruction(instruction) => {
                instruction.value_index(self.func) + self.first_instr()
            }
            ValueUnwrapResult::Constant(constant) => self
                .metadata_adapter
                .constant_adapter
                .get_constant_index(constant),
            ValueUnwrapResult::Metadata(metadata) => {
                let builder = self.metadata_adapter.constant_adapter.builder;
                let unwrapped_metadata = metadata.unwrap(builder);
                match unwrapped_metadata.kind {
                    MetadataKind::String | MetadataKind::Node => {
                        self.metadata_adapter.get_metadata_index(unwrapped_metadata)
                    }
                    MetadataKind::Forward => unreachable!(),
                    MetadataKind::Local => u32::try_from(
                        builder.metadata_string_map.count()
                            + builder.metadata_map.count()
                            + unwrapped_metadata.index as usize,
                    )
                    .unwrap(),
                }
            }
        }
    }

    /// Upstream (local to `toBitcode`): `FunctionAdapter.getOffsetValueIndex`.
    fn get_offset_value_index(&self, value: Value) -> u32 {
        self.offset().wrapping_sub(self.get_value_index(value))
    }

    /// gleamx fix (local to `toBitcode`): `FunctionAdapter.isForwardReference`,
    /// whether `value` is a forward reference: LLVM 22's `ValID >= InstID` in
    /// `pushValueAndType`.
    fn is_forward_reference(&self, value: Value) -> bool {
        self.get_value_index(value) >= self.offset()
    }

    /// gleamx fix (local to `toBitcode`): `FunctionAdapter.hasForwardReference`,
    /// whether any of `values` is a forward reference.
    fn has_forward_reference(&self, values: &[Value]) -> bool {
        for &value in values {
            if self.is_forward_reference(value) {
                return true;
            }
        }
        false
    }

    /// Upstream (local to `toBitcode`): `FunctionAdapter.getOffsetValueSignedIndex`.
    fn get_offset_value_signed_index(&self, value: Value) -> i32 {
        let signed_offset = i32::try_from(self.offset()).unwrap();
        let signed_value = i32::try_from(self.get_value_index(value)).unwrap();
        signed_offset - signed_value
    }

    /// Upstream (local to `toBitcode`): `FunctionAdapter.getOffsetConstantIndex`.
    /// Upstream's body reads `adapter.constant_adapter`, a field
    /// `FunctionAdapter` does not have; Zig never compiles it because no
    /// function block record has a `Constant` field. This is the evident
    /// intent: the constant adapter inside `metadata_adapter`.
    fn get_offset_constant_index(&self, constant: Constant) -> u32 {
        self.offset()
            - self
                .metadata_adapter
                .constant_adapter
                .get_constant_index(constant)
    }

    /// Upstream (local to `toBitcode`): `FunctionAdapter.offset`.
    fn offset(&self) -> u32 {
        self.instruction_index.value_index(self.func) + self.first_instr()
    }

    /// Upstream (local to `toBitcode`): `FunctionAdapter.firstInstr`.
    fn first_instr(&self) -> u32 {
        self.metadata_adapter.constant_adapter.num_constants()
    }
}

/// Upstream (local to `toBitcode`): `FunctionAdapter.get`.
impl Adapter for FunctionAdapter<'_> {
    fn value(&self, value: Value) -> u32 {
        self.get_offset_value_index(value)
    }
    fn constant(&self, constant: Constant) -> u32 {
        self.get_offset_constant_index(constant)
    }
    fn function_attributes(&self, function_attributes: FunctionAttributes) -> u32 {
        match function_attributes {
            FunctionAttributes::NONE => 0,
            _ => {
                let builder = self.metadata_adapter.constant_adapter.builder;
                u32::try_from(
                    1 + builder
                        .function_attributes_set
                        .get_index_of(&function_attributes)
                        .unwrap(),
                )
                .unwrap()
            }
        }
    }
}

/// LLVM's signed VBR rotation (`emitSignedInt64`), written upstream as
/// `@bitCast(if (val >= 0) val << 1 | 0 else -%val << 1 | 1)`.
fn rotate_signed(val: i64) -> u64 {
    (if val >= 0 {
        val << 1
    } else {
        val.wrapping_neg() << 1 | 1
    }) as u64
}

/// gleamx fix: LLVM's emitSignedInt64, the sign-rotated form of a 64-bit word.
// zig: reference/Builder.zig:15411 emitSignedInt64 (gleamx fix)
fn emit_signed_int64(word: u64) -> u64 {
    rotate_signed(word as i64)
}

/// A `std.math.big.int.Const` view: little-endian magnitude limbs and a sign.
#[derive(Clone, Copy)]
struct BigIntConst<'a> {
    limbs: &'a [u64],
    positive: bool,
}

impl BigIntConst<'_> {
    /// `eqlZero`.
    fn eql_zero(self) -> bool {
        self.limbs.iter().all(|&limb| limb == 0)
    }

    /// The number of significant bits of the magnitude (`bitCountAbs`).
    fn bit_count_abs(self) -> usize {
        match self.limbs.iter().rposition(|&limb| limb != 0) {
            Some(i) => i * 64 + (64 - self.limbs[i].leading_zeros() as usize),
            None => 0,
        }
    }

    /// Whether the magnitude is a power of two.
    fn is_power_of_two_abs(self) -> bool {
        self.limbs.iter().map(|limb| limb.count_ones()).sum::<u32>() == 1
    }

    /// `fitsInTwosComp`.
    fn fits_in_twos_comp(self, signed: bool, bit_count: usize) -> bool {
        if self.eql_zero() {
            return true;
        }
        if !signed && !self.positive {
            return false;
        }
        let abs_bits = self.bit_count_abs();
        if !signed {
            abs_bits <= bit_count
        } else if self.positive {
            abs_bits < bit_count
        } else {
            abs_bits < bit_count || (abs_bits == bit_count && self.is_power_of_two_abs())
        }
    }

    /// The magnitude's low 64 bits.
    fn low_limb(self) -> u64 {
        self.limbs.first().copied().unwrap_or(0)
    }

    /// `toInt(i64)`.
    fn to_i64(self) -> Option<i64> {
        if self.eql_zero() {
            return Some(0);
        }
        if !self.fits_in_twos_comp(true, 64) {
            return None;
        }
        let magnitude = self.low_limb();
        Some(if self.positive {
            magnitude as i64
        } else {
            (magnitude as i64).wrapping_neg()
        })
    }

    /// `toInt(u64)`.
    fn to_u64(self) -> Option<u64> {
        if self.eql_zero() {
            return Some(0);
        }
        if !self.fits_in_twos_comp(false, 64) {
            return None;
        }
        Some(self.low_limb())
    }

    /// `toInt(u63)`.
    fn to_u63(self) -> Option<u64> {
        if self.eql_zero() {
            return Some(0);
        }
        if !self.fits_in_twos_comp(false, 63) {
            return None;
        }
        Some(self.low_limb())
    }

    /// `writeTwosComplement` into `out.len()` little-endian 64-bit limbs.
    /// Asserts that the value fits, like upstream.
    fn write_twos_complement(self, out: &mut [u64]) {
        assert!(self.fits_in_twos_comp(!self.positive, out.len() * 64));
        let mut carry = true;
        for (limb_index, out_limb) in out.iter_mut().enumerate() {
            let mut limb = self.limbs.get(limb_index).copied().unwrap_or(0);
            if !self.positive {
                let (sum, overflow) = (!limb).overflowing_add(carry as u64);
                limb = sum;
                carry = overflow;
            }
            *out_limb = limb;
        }
    }
}

/// The width of `ops[index]`, which must be an `array_fixed` op
/// (`ops[index].array_fixed`).
const fn array_fixed_width(ops: &[AbbrevOp], index: usize) -> u16 {
    match ops[index] {
        AbbrevOp::ArrayFixed(width) => width,
        _ => panic!("not an array_fixed op"),
    }
}

/// gleamx fix: the operands of the record `params` (without its code, but with
/// the values of its literal operands), to write it unabbreviated with
/// operands its abbreviation lacks appended. `bitcode` is the writer, which
/// renumbers types (`BitcodeWriter.id`).
// zig: reference/Builder.zig:15499 abbrevOperands (gleamx fix)
fn abbrev_operands<A: crate::bitcode_writer::Abbrev>(
    bitcode: &BitcodeWriter,
    params: &A,
) -> Vec<u64> {
    /// Collects every field's scalar.
    struct Scalars<'a>(Vec<u64>, TypeIdAdapter<'a>);
    impl crate::bitcode_writer::AbbrevFieldVisitor for Scalars<'_> {
        fn visit<F: crate::bitcode_writer::AbbrevField>(&mut self, field: &F) {
            // gleamx fix: a `Type` operand is its bitcode id
            // (`typeBitcodeIds`), as `writeAbbrev` writes it.
            let value = field.scalar(&self.1);
            self.0.push(value);
        }
    }
    let mut scalars = Scalars(Vec::with_capacity(A::FIELD_COUNT), TypeIdAdapter(bitcode));
    params.visit_fields(&mut scalars);
    let mut fields = scalars.0.into_iter();
    A::OPS[1..]
        .iter()
        .map(|op| match *op {
            AbbrevOp::Literal(value) => value as u64,
            AbbrevOp::Fixed(_) | AbbrevOp::FixedRuntime(_) | AbbrevOp::Vbr(_) => {
                fields.next().unwrap()
            }
            _ => unreachable!(),
        })
        .collect()
}

/// gleamx fix (Rust only): the identity adapter, except that types are
/// renumbered by `bitcode` (`@backingInt(bitcode.id(param))` in
/// `abbrevOperands`).
struct TypeIdAdapter<'a>(&'a BitcodeWriter);

impl Adapter for TypeIdAdapter<'_> {
    fn type_(&self, ty: Type) -> u32 {
        self.0.id(ty).0
    }
}

/// gleamx fix: the type of `value`, a forward reference, from the types the
/// function block loop computed before its adapter borrowed the builder
/// (`forward_types`, see `value_and_type_operands`).
fn forward_type(forward_types: &[(Value, Type)], value: Value) -> Type {
    forward_types
        .iter()
        .find(|&&(forward, _)| forward == value)
        .expect("a forward reference LLVM writes with pushValueAndType")
        .1
}

/// gleamx fix: LLVM 22's `pushValueAndType` (`BitcodeWriter.cpp`): appends the
/// id of `value` relative to the instruction (`InstID - ValID`, wrapping) and,
/// when it is a forward reference (`ValID >= InstID`), its type, which the
/// reader needs to create the value (`getValueTypePair`). Upstream's `self`
/// (for `typeOf`) is `forward_types`, the types computed before `adapter`
/// borrowed the builder. `function_block` is the function block's writer.
// zig: reference/Builder.zig:15530 pushValueAndType (gleamx fix)
fn push_value_and_type(
    function_block: &BlockWriter<'_, ModuleBlockFunctionBlock>,
    record: &mut Vec<u64>,
    adapter: &FunctionAdapter<'_>,
    forward_types: &[(Value, Type)],
    value: Value,
) {
    record.push(adapter.get_offset_value_index(value) as u64);
    if adapter.is_forward_reference(value) {
        let ty = forward_type(forward_types, value);
        record.push(function_block.bitcode.id(ty).0 as u64);
    }
}

/// gleamx fix: writes the function block record `params` with its
/// abbreviation, unless an operand LLVM 22 writes with `pushValueAndType` is a
/// forward reference. Then the record is written unabbreviated (as LLVM does)
/// with that operand's type after it (see `pushValueAndType`). `typed` holds,
/// for each operand of `abbrevOperands(Abbrev, params)`, the value of a
/// `pushValueAndType` operand, or null for the other operands (including those
/// LLVM writes with `pushValue`, which never adds a type). `record` is empty.
/// Upstream's `self` is `forward_types` (see `push_value_and_type`).
// zig: reference/Builder.zig:15550 writeFunctionRecord (gleamx fix)
fn write_function_record<A: BlockAbbrev<ModuleBlockFunctionBlock>>(
    function_block: &mut BlockWriter<'_, ModuleBlockFunctionBlock>,
    record: &mut Vec<u64>,
    adapter: &FunctionAdapter<'_>,
    forward_types: &[(Value, Type)],
    params: &A,
    typed: &[Option<Value>],
) {
    assert_eq!(typed.len(), A::OPS.len() - 1);
    if !typed
        .iter()
        .flatten()
        .any(|&forward| adapter.is_forward_reference(forward))
    {
        return function_block.write_abbrev(params);
    }
    for (operand, value) in abbrev_operands(function_block.bitcode, params)
        .into_iter()
        .zip(typed)
    {
        record.push(operand);
        if let Some(forward) = *value
            && adapter.is_forward_reference(forward)
        {
            let ty = forward_type(forward_types, forward);
            record.push(function_block.bitcode.id(ty).0 as u64);
        }
    }
    let AbbrevOp::Literal(code) = A::OPS[0] else {
        unreachable!()
    };
    function_block.write_unabbrev(code, record);
}

/// The fields `writeCallRecord` reads from its `params`, a `FunctionBlock.Call`
/// or a `FunctionBlock.CallFast` (Zig reads them by name, and `fast_math` only
/// when the abbreviation has it).
trait CallAbbrev: BlockAbbrev<ModuleBlockFunctionBlock> {
    fn attributes(&self) -> FunctionAttributes;
    fn call_type_bits(&self) -> u64;
    fn fast_math(&self) -> Option<FastMath>;
    fn type_id(&self) -> Type;
    fn callee(&self) -> Value;
    fn args(&self) -> &[Value];
}

impl CallAbbrev for ModuleBlockFunctionBlockCall<'_> {
    fn attributes(&self) -> FunctionAttributes {
        self.attributes
    }
    fn call_type_bits(&self) -> u64 {
        self.call_type.to_bits() as u64
    }
    fn fast_math(&self) -> Option<FastMath> {
        None
    }
    fn type_id(&self) -> Type {
        self.type_id
    }
    fn callee(&self) -> Value {
        self.callee
    }
    fn args(&self) -> &[Value] {
        self.args
    }
}

impl CallAbbrev for ModuleBlockFunctionBlockCallFast<'_> {
    fn attributes(&self) -> FunctionAttributes {
        self.attributes
    }
    fn call_type_bits(&self) -> u64 {
        self.call_type.to_bits() as u64
    }
    fn fast_math(&self) -> Option<FastMath> {
        Some(self.fast_math)
    }
    fn type_id(&self) -> Type {
        self.type_id
    }
    fn callee(&self) -> Value {
        self.callee
    }
    fn args(&self) -> &[Value] {
        self.args
    }
}

/// gleamx fix: writes the call record `params`, a `FunctionBlock.Call` or
/// `FunctionBlock.CallFast`. LLVM 22 writes the callee and the variadic
/// arguments with `pushValueAndType` and the fixed arguments with `pushValue`:
/// `[paramattrs, cc, fmf, fnty, callee, args...]`. When the callee or a
/// variadic argument is a forward reference, the record is written
/// unabbreviated with the types (see `writeFunctionRecord`). `record` is empty.
/// Upstream's `self` is `forward_types` (see `push_value_and_type`) and the
/// adapter's builder.
// zig: reference/Builder.zig:15577 writeCallRecord (gleamx fix)
fn write_call_record<A: CallAbbrev>(
    function_block: &mut BlockWriter<'_, ModuleBlockFunctionBlock>,
    record: &mut Vec<u64>,
    adapter: &FunctionAdapter<'_>,
    forward_types: &[(Value, Type)],
    params: &A,
) {
    let builder = adapter.metadata_adapter.constant_adapter.builder;
    let (fixed_args, varargs) = params
        .args()
        .split_at(params.type_id().function_parameters_len(builder));
    if !adapter.is_forward_reference(params.callee()) && !adapter.has_forward_reference(varargs) {
        return function_block.write_abbrev_adapted(params, adapter);
    }
    record.push(adapter.function_attributes(params.attributes()) as u64);
    record.push(params.call_type_bits());
    if let Some(fast_math) = params.fast_math() {
        record.push(fast_math.to_bits() as u64);
    }
    record.push(function_block.bitcode.id(params.type_id()).0 as u64);
    push_value_and_type(
        function_block,
        record,
        adapter,
        forward_types,
        params.callee(),
    );
    for &arg in fixed_args {
        record.push(adapter.get_offset_value_index(arg) as u64);
    }
    for &arg in varargs {
        push_value_and_type(function_block, record, adapter, forward_types, arg);
    }
    function_block.write_unabbrev(ir::ModuleBlockFunctionBlockCode::InstCall as u32, record);
}

/// gleamx fix (Rust only): the operands of the instruction `tag`/`data` that
/// LLVM 22 writes with `pushValueAndType`, in record order (the `typed`
/// operands of `writeFunctionRecord` and the `pushValueAndType` operands of
/// `toBitcode`'s function block loop). The loop computes the types of the
/// forward references among them before its adapter borrows the builder,
/// since `typeOf` takes `&mut Builder`.
fn value_and_type_operands(
    tag: FunctionInstructionTag,
    data: u32,
    func: &Function,
    builder: &Builder,
    operands: &mut Vec<Value>,
) {
    use FunctionInstructionTag as T;
    operands.clear();
    match tag {
        T::Call
        | T::MusttailCall
        | T::NotailCall
        | T::TailCall
        | T::CallFast
        | T::MusttailCallFast
        | T::NotailCallFast
        | T::TailCallFast => {
            let mut extra = func.extra_data_trail::<FunctionInstructionCall>(data);
            extra
                .trail
                .next_into::<Value>(extra.data.args_len, func, operands);
            let params_len = extra.data.ty.function_parameters_len(builder);
            operands.drain(..params_len);
            operands.insert(0, extra.data.callee);
        }
        T::Add
        | T::AddNsw
        | T::AddNuw
        | T::AddNuwNsw
        | T::And
        | T::Ashr
        | T::AshrExact
        | T::Fadd
        | T::FaddFast
        | T::Fdiv
        | T::FdivFast
        | T::Fmul
        | T::FmulFast
        | T::Frem
        | T::FremFast
        | T::Fsub
        | T::FsubFast
        | T::Lshr
        | T::LshrExact
        | T::Mul
        | T::MulNsw
        | T::MulNuw
        | T::MulNuwNsw
        | T::Or
        | T::Sdiv
        | T::SdivExact
        | T::Shl
        | T::ShlNsw
        | T::ShlNuw
        | T::ShlNuwNsw
        | T::Srem
        | T::Sub
        | T::SubNsw
        | T::SubNuw
        | T::SubNuwNsw
        | T::Udiv
        | T::UdivExact
        | T::Urem
        | T::Xor
        | T::FcmpFalse
        | T::FcmpOeq
        | T::FcmpOge
        | T::FcmpOgt
        | T::FcmpOle
        | T::FcmpOlt
        | T::FcmpOne
        | T::FcmpOrd
        | T::FcmpTrue
        | T::FcmpUeq
        | T::FcmpUge
        | T::FcmpUgt
        | T::FcmpUle
        | T::FcmpUlt
        | T::FcmpUne
        | T::FcmpUno
        | T::FcmpFastFalse
        | T::FcmpFastOeq
        | T::FcmpFastOge
        | T::FcmpFastOgt
        | T::FcmpFastOle
        | T::FcmpFastOlt
        | T::FcmpFastOne
        | T::FcmpFastOrd
        | T::FcmpFastTrue
        | T::FcmpFastUeq
        | T::FcmpFastUge
        | T::FcmpFastUgt
        | T::FcmpFastUle
        | T::FcmpFastUlt
        | T::FcmpFastUne
        | T::FcmpFastUno
        | T::IcmpEq
        | T::IcmpNe
        | T::IcmpSge
        | T::IcmpSgt
        | T::IcmpSle
        | T::IcmpSlt
        | T::IcmpUge
        | T::IcmpUgt
        | T::IcmpUle
        | T::IcmpUlt => operands.extend([func.extra_data::<FunctionInstructionBinary>(data).lhs]),
        T::Addrspacecast
        | T::Bitcast
        | T::Fpext
        | T::Fptosi
        | T::Fptoui
        | T::Fptrunc
        | T::Inttoptr
        | T::Ptrtoint
        | T::Sext
        | T::Sitofp
        | T::Trunc
        | T::TruncNuw
        | T::TruncNsw
        | T::TruncNuwNsw
        | T::Uitofp
        | T::Zext => operands.extend([func.extra_data::<FunctionInstructionCast>(data).val]),
        T::Freeze | T::Fneg | T::FnegFast | T::Ret => operands.extend([Value(data)]),
        T::Extractvalue => operands.extend([func
            .extra_data_trail::<FunctionInstructionExtractValue>(data)
            .data
            .val]),
        T::Insertvalue => {
            let extra = func
                .extra_data_trail::<FunctionInstructionInsertValue>(data)
                .data;
            operands.extend([extra.val, extra.elem])
        }
        T::Extractelement => {
            let extra = func.extra_data::<FunctionInstructionExtractElement>(data);
            operands.extend([extra.val, extra.index])
        }
        T::Insertelement => {
            let extra = func.extra_data::<FunctionInstructionInsertElement>(data);
            operands.extend([extra.val, extra.index])
        }
        T::Select | T::SelectFast => {
            let extra = func.extra_data::<FunctionInstructionSelect>(data);
            operands.extend([extra.lhs, extra.cond])
        }
        T::Shufflevector => operands.extend([func
            .extra_data::<FunctionInstructionShuffleVector>(data)
            .lhs]),
        T::Getelementptr | T::GetelementptrInbounds => {
            let mut extra = func.extra_data_trail::<FunctionInstructionGetElementPtr>(data);
            extra
                .trail
                .next_into::<Value>(extra.data.indices_len, func, operands);
            operands.insert(0, extra.data.base);
        }
        T::Load | T::LoadAtomic => {
            operands.extend([func.extra_data::<FunctionInstructionLoad>(data).ptr])
        }
        T::Store | T::StoreAtomic => {
            let extra = func.extra_data::<FunctionInstructionStore>(data);
            operands.extend([extra.ptr, extra.val])
        }
        T::Atomicrmw => {
            let extra = func.extra_data::<FunctionInstructionAtomicRmw>(data);
            operands.extend([extra.ptr, extra.val])
        }
        T::Cmpxchg | T::CmpxchgWeak => {
            let extra = func.extra_data::<FunctionInstructionCmpXchg>(data);
            operands.extend([extra.ptr, extra.cmp])
        }
        T::Arg
        | T::Block
        | T::Alloca
        | T::AllocaInalloca
        | T::Br
        | T::BrCond
        | T::Switch
        | T::Indirectbr
        | T::Phi
        | T::PhiFast
        | T::RetVoid
        | T::Unreachable
        | T::VaArg
        | T::Fence => {}
    }
}

impl Builder {
    /// gleamx fix: the strtab offset and size of a global's partition name,
    /// which LLVM 22 writes into the string table
    /// (`addToStrtab(GV.getPartition())`).
    // zig: reference/Builder.zig:15489 partitionStrtab (gleamx fix)
    fn partition_strtab(&mut self, partition: String) -> [u64; 2] {
        let bytes = partition.slice(self).unwrap().to_vec();
        let index = self.strtab_string(&bytes).to_index().unwrap();
        let start = self.strtab_string_indices[index];
        [
            start as u64,
            (self.strtab_string_indices[index + 1] - start) as u64,
        ]
    }

    /// gleamx fix: LLVM's emitConstantRange with the bit width, for a `range`
    /// attribute. Up to 64 bits, the bounds are sign-extended and
    /// sign-rotated. Wider bounds are written as their words up to the last
    /// non-zero one ("active words"), after a word holding both counts.
    // zig: reference/Builder.zig:15419 appendConstantRange (gleamx fix)
    fn append_constant_range(&self, record: &mut Vec<u64>, range: [Constant; 2]) {
        let bits = Attribute::range_bound(range[0], self)
            .type_
            .scalar_bits(self);
        let words_len = bits.div_ceil(64) as usize;
        let mut bounds = [vec![0u64; words_len], vec![0u64; words_len]];
        for (bound_words, bound) in bounds.iter_mut().zip(range) {
            let bound = Attribute::range_bound(bound, self);
            BigIntConst {
                limbs: bound.limbs,
                positive: bound.positive,
            }
            .write_twos_complement(bound_words);
            // An APInt's bits above its width are zero.
            if !bits.is_multiple_of(64) {
                bound_words[words_len - 1] &= (1u64 << (bits % 64)) - 1;
            }
        }

        self.append_constant_range_words(record, bits, [&bounds[0], &bounds[1]]);
    }

    /// gleamx fix: an `inrange` range of a GEP constant: LLVM's
    /// emitConstantRange with the bit width, `bits` being the index width. The
    /// bounds are sign-extended to `bits`.
    // zig: reference/Builder.zig:15439 appendInRange (gleamx fix)
    fn append_in_range(
        &self,
        record: &mut Vec<u64>,
        bits: u32,
        range: ConstantGetElementPtrInRange,
    ) {
        let words_len = bits.div_ceil(64) as usize;
        let mut bounds = [vec![0u64; words_len], vec![0u64; words_len]];
        for (bound_words, bound) in bounds.iter_mut().zip([range.start, range.end]) {
            bound_words.fill(if bound < 0 { u64::MAX } else { 0 });
            bound_words[0] = bound as u64;
            if !bits.is_multiple_of(64) {
                bound_words[words_len - 1] &= (1u64 << (bits % 64)) - 1;
            }
        }
        self.append_constant_range_words(record, bits, [&bounds[0], &bounds[1]]);
    }

    /// gleamx fix: the part of LLVM's emitConstantRange shared by
    /// `append_constant_range` and `append_in_range`: the bit width and the two
    /// bounds, given as the words of `bits`-bit integers.
    // zig: reference/Builder.zig:15460 appendConstantRangeWords (gleamx fix)
    fn append_constant_range_words(&self, record: &mut Vec<u64>, bits: u32, bounds: [&[u64]; 2]) {
        let words_len = bounds[0].len();
        record.push(bits as u64);
        if bits <= 64 {
            let shift = 64 - bits;
            for bound_words in bounds {
                let value = ((bound_words[0] << shift) as i64) >> shift;
                record.push(emit_signed_int64(value as u64));
            }
        } else {
            let active = bounds.map(|bound_words| {
                let mut active = words_len;
                while active > 1 && bound_words[active - 1] == 0 {
                    active -= 1;
                }
                active
            });
            record.push(active[0] as u64 | (active[1] as u64) << 32);
            for (bound_words, active) in bounds.into_iter().zip(active) {
                for &word in &bound_words[..active] {
                    record.push(emit_signed_int64(word));
                }
            }
        }
    }

    /// A global's bitcode COMDAT field: the group's 1-based id, or 0 for none.
    // zig: reference/Builder.zig:15406 comdatId (Roc addition)
    pub(crate) fn comdat_id(comdat: ComdatIndex) -> u32 {
        if comdat == ComdatIndex::NONE {
            0
        } else {
            comdat.0 + 1
        }
    }

    /// gleamx fix: numbers the types for the bitcode: `ids[ty.0]` is the id of
    /// `ty`, and `order[id]` the type with that id, the order of the TYPE
    /// block. LLVM's reader only accepts a reference to a later TYPE record if
    /// it defines a named struct ("Only named structs can be forward
    /// referenced"), so, as with LLVM's `ValueEnumerator::EnumerateType`, every
    /// other type must be defined before its first use. Interning creates every
    /// type after the types it refers to, except a named struct, whose body
    /// (`namedTypeSetBody`) can refer to types interned after it. So types keep
    /// their interning order, except that a type is preceded by the types it
    /// refers to that have no id yet, recursively, other than named structs,
    /// which can stay forward references. A module in which no named struct
    /// refers to a later type keeps its interning order.
    // zig: reference/Builder.zig:15612 typeBitcodeIds (gleamx fix)
    fn type_bitcode_ids(&self, ids: &mut [u32], order: &mut [Type]) {
        ids.fill(u32::MAX);
        let mut next_id: u32 = 0;
        for index in 0..ids.len() {
            let ty = Type(u32::try_from(index).unwrap());
            self.number_bitcode_type(ids, order, &mut next_id, ty);
        }
        assert!(next_id as usize == ids.len());
    }

    /// gleamx fix: gives `ty`, unless it has one, the next bitcode id after the
    /// types it refers to (see `typeBitcodeIds`).
    // zig: reference/Builder.zig:15621 numberBitcodeType (gleamx fix)
    fn number_bitcode_type(
        &self,
        ids: &mut [u32],
        order: &mut [Type],
        next_id: &mut u32,
        ty: Type,
    ) {
        if ids[ty.0 as usize] != u32::MAX {
            return;
        }
        let item = self.type_items[ty.0 as usize];
        match item.tag {
            TypeTag::Simple | TypeTag::Integer | TypeTag::Pointer => {}
            TypeTag::Function | TypeTag::VarargFunction => {
                let mut extra = self.type_extra_data_trail::<TypeFunction>(item.data);
                self.number_bitcode_type_operands(ids, order, next_id, &[extra.data.ret]);
                let params = extra.trail.next::<Type>(extra.data.params_len, self);
                self.number_bitcode_type_operands(ids, order, next_id, &params);
            }
            TypeTag::Target => {
                let mut extra = self.type_extra_data_trail::<TypeTarget>(item.data);
                let types = extra.trail.next::<Type>(extra.data.types_len, self);
                self.number_bitcode_type_operands(ids, order, next_id, &types);
            }
            TypeTag::Vector | TypeTag::ScalableVector | TypeTag::SmallArray | TypeTag::Array => {
                self.number_bitcode_type_operands(ids, order, next_id, &[ty.child_type(self)])
            }
            TypeTag::Structure | TypeTag::PackedStructure => {
                let mut extra = self.type_extra_data_trail::<TypeStructure>(item.data);
                let fields = extra.trail.next::<Type>(extra.data.fields_len, self);
                self.number_bitcode_type_operands(ids, order, next_id, &fields);
            }
            TypeTag::NamedStructure => {
                let body = self.type_extra_data::<TypeNamedStructure>(item.data).body;
                if body != Type::NONE {
                    let mut extra = self.type_extra_data_trail::<TypeStructure>(
                        self.type_items[body.0 as usize].data,
                    );
                    let fields = extra.trail.next::<Type>(extra.data.fields_len, self);
                    self.number_bitcode_type_operands(ids, order, next_id, &fields);
                }
            }
        }
        ids[ty.0 as usize] = *next_id;
        order[*next_id as usize] = ty;
        *next_id += 1;
    }

    /// gleamx fix: numbers `operands`, the types a type refers to, except named
    /// structs (see `typeBitcodeIds`).
    // zig: reference/Builder.zig:15655 numberBitcodeTypeOperands (gleamx fix)
    fn number_bitcode_type_operands(
        &self,
        ids: &mut [u32],
        order: &mut [Type],
        next_id: &mut u32,
        operands: &[Type],
    ) {
        for &operand in operands {
            match self.type_items[operand.0 as usize].tag {
                TypeTag::NamedStructure => {}
                _ => self.number_bitcode_type(ids, order, next_id, operand),
            }
        }
    }

    /// `toBitcode`: serializes the module as LLVM bitcode, returned as
    /// little-endian 32-bit words. Upstream's `allocator` parameter is dropped
    /// and `bitcode_writer.Error` (only OutOfMemory) cannot occur.
    ///
    /// Upstream writes through `bitcode` directly while a block is open; in
    /// Rust that is `block.bitcode`, since the block writer borrows the
    /// `BitcodeWriter`.
    // zig: Builder.zig:14607 toBitcode
    pub fn to_bitcode(&mut self, producer: Producer<'_>) -> Vec<u32> {
        let mut bitcode = BitcodeWriter::init([
            crate::bitcode_writer::log2_int_ceil(self.type_items.len()) as u16,
            crate::bitcode_writer::log2_int_ceil(1 + self.function_attributes_set.len()) as u16,
        ]);

        // gleamx fix: the TYPE block defines the types in `type_order`, and every
        // record refers to a type by its bitcode id, `type_ids` (see
        // `typeBitcodeIds`): the writer renumbers the types in abbreviated records,
        // and the unabbreviated ones use `BitcodeWriter.id`.
        let mut type_ids = vec![0; self.type_items.len()];
        let mut type_order = vec![Type::NONE; self.type_items.len()];
        self.type_bitcode_ids(&mut type_ids, &mut type_order);
        bitcode.ids[WidthType::Type.index()] = type_ids;

        // Write LLVM IR magic
        bitcode.write_bits(ir::MAGIC as u64, 32);

        let mut record: Vec<u64> = Vec::new();

        // IDENTIFICATION_BLOCK
        {
            let mut identification_block = bitcode.enter_top_block::<IdentificationBlock>();

            let mut producer_str = producer.name.to_vec();
            producer_str.extend_from_slice(
                format!(
                    " {}.{}.{}",
                    producer.version.major, producer.version.minor, producer.version.patch
                )
                .as_bytes(),
            );

            identification_block.write_abbrev(&IdentificationBlockVersion {
                string: &producer_str,
            });
            identification_block.write_abbrev(&IdentificationBlockEpoch { epoch: 0 });

            identification_block.end();
        }

        // MODULE_BLOCK
        {
            let mut module_block = bitcode.enter_top_block::<ModuleBlock>();

            module_block.write_abbrev(&ModuleBlockVersion {});

            if let Some(triple) = self.target_triple.slice(self) {
                module_block.write_abbrev(&ModuleBlockString {
                    code: 2,
                    string: triple,
                });
            }

            if let Some(data_layout) = self.data_layout.string_repr.slice(self) {
                module_block.write_abbrev(&ModuleBlockString {
                    code: 3,
                    string: data_layout,
                });
            }

            if let Some(source_filename) = self.source_filename.slice(self) {
                module_block.write_abbrev(&ModuleBlockString {
                    code: 16,
                    string: source_filename,
                });
            }

            if !self.module_asm.is_empty() {
                module_block.write_abbrev(&ModuleBlockString {
                    code: 4,
                    string: &self.module_asm,
                });
            }

            // TYPE_BLOCK
            {
                let mut type_block = module_block.enter_sub_block::<ModuleBlockTypeBlock>(true);

                type_block.write_abbrev(&ModuleBlockTypeBlockNumEntry {
                    num: u32::try_from(self.type_items.len()).unwrap(),
                });

                // gleamx fix: in bitcode id order (`typeBitcodeIds`), not interning order.
                for &ty in &type_order {
                    let item = self.type_items[ty.0 as usize];

                    match item.tag {
                        TypeTag::Simple => type_block.write_abbrev(&ModuleBlockTypeBlockSimple {
                            code: ModuleBlockTypeBlockCode::from_raw(
                                u8::try_from(item.data).unwrap(),
                            ),
                        }),
                        TypeTag::Integer => type_block
                            .write_abbrev(&ModuleBlockTypeBlockInteger { width: item.data }),
                        kind @ (TypeTag::Structure | TypeTag::PackedStructure) => {
                            let is_packed = match kind {
                                TypeTag::Structure => false,
                                TypeTag::PackedStructure => true,
                                _ => unreachable!(),
                            };
                            let mut extra = self.type_extra_data_trail::<TypeStructure>(item.data);
                            let types = extra.trail.next::<Type>(extra.data.fields_len, self);
                            type_block.write_abbrev(&ModuleBlockTypeBlockStructAnon {
                                is_packed,
                                types: &types,
                            });
                        }
                        TypeTag::NamedStructure => {
                            let extra = self.type_extra_data::<TypeNamedStructure>(item.data);
                            // gleamx fix: an unnamed identified struct (`%0 = type ...`)
                            // has a numbered id and no STRUCT_NAME record, as in LLVM's
                            // writer.
                            if let Some(name) = extra.id.slice(self) {
                                type_block
                                    .write_abbrev(&ModuleBlockTypeBlockStructName { string: name });
                            }

                            match extra.body {
                                Type::NONE => {
                                    type_block.write_abbrev(&ModuleBlockTypeBlockOpaque {})
                                }
                                _ => {
                                    let real_struct = self.type_items[extra.body.0 as usize];
                                    let is_packed = match real_struct.tag {
                                        TypeTag::Structure => false,
                                        TypeTag::PackedStructure => true,
                                        _ => unreachable!(),
                                    };

                                    let mut real_extra = self
                                        .type_extra_data_trail::<TypeStructure>(real_struct.data);
                                    let types = real_extra
                                        .trail
                                        .next::<Type>(real_extra.data.fields_len, self);
                                    type_block.write_abbrev(&ModuleBlockTypeBlockStructNamed {
                                        is_packed,
                                        types: &types,
                                    });
                                }
                            }
                        }
                        TypeTag::Array | TypeTag::SmallArray => {
                            type_block.write_abbrev(&ModuleBlockTypeBlockArray {
                                len: ty.aggregate_len_u64(self),
                                child: ty.child_type(self),
                            })
                        }
                        TypeTag::Vector => type_block.write_abbrev(&ModuleBlockTypeBlockVector {
                            len: ty.aggregate_len_u64(self),
                            child: ty.child_type(self),
                        }),
                        // gleamx fix: a scalable vector is VECTOR: [numelts, eltty, 1];
                        // LLVM reads a record without the third operand as a fixed vector.
                        TypeTag::ScalableVector => type_block.write_unabbrev(
                            ModuleBlockTypeBlockCode::Vector as u32,
                            &[
                                ty.aggregate_len_u64(self),
                                type_block.bitcode.id(ty.child_type(self)).0 as u64,
                                1,
                            ],
                        ),
                        TypeTag::Pointer => type_block.write_abbrev(&ModuleBlockTypeBlockPointer {
                            addr_space: ty.pointer_addr_space(self),
                        }),
                        TypeTag::Target => {
                            let mut extra = self.type_extra_data_trail::<TypeTarget>(item.data);
                            type_block.write_abbrev(&ModuleBlockTypeBlockStructName {
                                string: extra.data.name.slice(self).unwrap(),
                            });

                            let types = extra.trail.next::<Type>(extra.data.types_len, self);
                            let ints = extra.trail.next::<u32>(extra.data.ints_len, self);

                            type_block.write_abbrev(&ModuleBlockTypeBlockTarget {
                                num_types: extra.data.types_len,
                                types: &types,
                                ints: &ints,
                            });
                        }
                        kind @ (TypeTag::Function | TypeTag::VarargFunction) => {
                            let is_vararg = match kind {
                                TypeTag::Function => false,
                                TypeTag::VarargFunction => true,
                                _ => unreachable!(),
                            };
                            let mut extra = self.type_extra_data_trail::<TypeFunction>(item.data);
                            let param_types = extra.trail.next::<Type>(extra.data.params_len, self);
                            type_block.write_abbrev(&ModuleBlockTypeBlockFunction {
                                is_vararg,
                                return_type: extra.data.ret,
                                param_types: &param_types,
                            });
                        }
                    }
                }

                type_block.end();
            }

            // `attributes_set`: (attributes, index) pairs, in group id order.
            let mut attributes_set: IndexSet<(Attributes, u32)> = IndexSet::default();

            // PARAMATTR_GROUP_BLOCK
            {
                let mut paramattr_group_block =
                    module_block.enter_sub_block::<ModuleBlockParamattrGroupBlock>(true);

                for &func_attributes in self.function_attributes_set.keys() {
                    for (i, attributes) in func_attributes.slice(self).into_iter().enumerate() {
                        let attributes_slice = attributes.slice(self);
                        if attributes_slice.is_empty() {
                            continue;
                        }

                        let (attr_gop_index, inserted) =
                            attributes_set.insert_full((attributes, u32::try_from(i).unwrap()));

                        if !inserted {
                            continue;
                        }

                        record.clear();
                        record.reserve(2);

                        record.push(attr_gop_index as u64);
                        record.push(match i {
                            0 => 0xffffffff,
                            _ => i as u64 - 1,
                        });

                        for attr_index in attributes_slice {
                            let kind = attr_index.get_kind(self);
                            match attr_index.to_attribute(self) {
                                Attribute::Zeroext
                                | Attribute::Signext
                                | Attribute::Noext
                                | Attribute::Inreg
                                | Attribute::Noalias
                                | Attribute::Nocapture
                                | Attribute::Nofree
                                | Attribute::Nest
                                | Attribute::Returned
                                | Attribute::Nonnull
                                | Attribute::Swiftself
                                | Attribute::Swiftasync
                                | Attribute::Swifterror
                                | Attribute::Immarg
                                | Attribute::Noundef
                                | Attribute::Allocalign
                                | Attribute::Allocptr
                                | Attribute::Readnone
                                | Attribute::Readonly
                                | Attribute::Writeonly
                                | Attribute::Writable
                                | Attribute::DeadOnUnwind
                                | Attribute::Alwaysinline
                                | Attribute::Builtin
                                | Attribute::Cold
                                | Attribute::Convergent
                                | Attribute::DisableSanitizerInstrumentation
                                | Attribute::FnRetThunkExtern
                                | Attribute::Hot
                                | Attribute::Inlinehint
                                | Attribute::Jumptable
                                | Attribute::Minsize
                                | Attribute::Naked
                                | Attribute::Nobuiltin
                                | Attribute::Nocallback
                                | Attribute::Nodivergencesource
                                | Attribute::Noduplicate
                                | Attribute::Noimplicitfloat
                                | Attribute::Noinline
                                | Attribute::Nomerge
                                | Attribute::Nonlazybind
                                | Attribute::Noprofile
                                | Attribute::Skipprofile
                                | Attribute::Noredzone
                                | Attribute::Noreturn
                                | Attribute::Norecurse
                                | Attribute::Willreturn
                                | Attribute::Nosync
                                | Attribute::Nounwind
                                | Attribute::NosanitizeBounds
                                | Attribute::NosanitizeCoverage
                                | Attribute::NullPointerIsValid
                                | Attribute::Optdebug
                                | Attribute::Optforfuzzing
                                | Attribute::Optnone
                                | Attribute::Optsize
                                | Attribute::ReturnsTwice
                                | Attribute::Safestack
                                | Attribute::SanitizeAddress
                                | Attribute::SanitizeMemory
                                | Attribute::SanitizeThread
                                | Attribute::SanitizeHwaddress
                                | Attribute::SanitizeMemtag
                                | Attribute::SanitizeRealtime
                                | Attribute::SanitizeRealtimeBlocking
                                | Attribute::SanitizeAllocToken
                                | Attribute::SpeculativeLoadHardening
                                | Attribute::Speculatable
                                | Attribute::Ssp
                                | Attribute::Sspstrong
                                | Attribute::Sspreq
                                | Attribute::Strictfp
                                | Attribute::DenormalFpenv
                                | Attribute::NocfCheck
                                | Attribute::Shadowcallstack
                                | Attribute::Mustprogress
                                | Attribute::Nocreateundeforpoison => {
                                    record.reserve(2);
                                    record.push(0);
                                    record.push(kind.0 as u64);
                                }
                                // gleamx fix: LLVM 22 has no ATTR_KIND_NOOUTLINE
                                // (107, LLVM 23); write the string attribute
                                // "nooutline" it uses instead (kind 3: key only).
                                Attribute::Nooutline => {
                                    let key = b"nooutline";
                                    record.reserve(2 + key.len());
                                    record.push(3);
                                    for &c in key {
                                        record.push(c as u64);
                                    }
                                    record.push(0);
                                }
                                Attribute::Byval(ty)
                                | Attribute::Byref(ty)
                                | Attribute::Preallocated(ty)
                                | Attribute::Inalloca(ty)
                                | Attribute::Sret(ty)
                                | Attribute::Elementtype(ty) => {
                                    record.reserve(3);
                                    record.push(6);
                                    record.push(kind.0 as u64);
                                    // gleamx fix: the bitcode id (`typeBitcodeIds`).
                                    record.push(paramattr_group_block.bitcode.id(ty).0 as u64);
                                }
                                Attribute::Align(alignment) | Attribute::Alignstack(alignment) => {
                                    record.reserve(3);
                                    record.push(1);
                                    record.push(kind.0 as u64);
                                    record
                                        .push(alignment.resolve(self).to_byte_units().unwrap_or(0));
                                }
                                Attribute::Captures(captures) => {
                                    record.reserve(3);
                                    record.push(1);
                                    record.push(kind.0 as u64);
                                    // gleamx fix: LLVM's encoding has `other` in the high
                                    // nibble; the packed struct has it in the low one.
                                    record.push(captures.to_llvm() as u64);
                                }
                                Attribute::Dereferenceable(size)
                                | Attribute::DereferenceableOrNull(size) => {
                                    record.reserve(3);
                                    record.push(1);
                                    record.push(kind.0 as u64);
                                    record.push(size as u64);
                                }
                                Attribute::Nofpclass(fpclass) => {
                                    record.reserve(3);
                                    record.push(1);
                                    record.push(kind.0 as u64);
                                    record.push(fpclass.to_bits() as u64);
                                }
                                // gleamx fix: a constant range list attribute:
                                // [8, kind, count, bit width, (lower, upper) x count].
                                Attribute::Initializes(initializes) => {
                                    let len = initializes.len(self);
                                    record.reserve(4 + 2 * len);
                                    record.push(8);
                                    record.push(kind.0 as u64);
                                    record.push(len as u64);
                                    record.push(64);
                                    for index in 0..len {
                                        for bound in initializes.get(index, self) {
                                            record.push(emit_signed_int64(bound as u64));
                                        }
                                    }
                                }
                                // gleamx fix: an enum attribute in LLVM 22.
                                Attribute::DeadOnReturn(_) => {
                                    record.reserve(2);
                                    record.push(0);
                                    record.push(kind.0 as u64);
                                }
                                // gleamx fix: a constant range attribute:
                                // [7, kind, bit width, lower, upper].
                                Attribute::Range(range) => {
                                    record.reserve(2);
                                    record.push(7);
                                    record.push(kind.0 as u64);
                                    self.append_constant_range(&mut record, range);
                                }
                                Attribute::Allockind(allockind) => {
                                    record.reserve(3);
                                    record.push(1);
                                    record.push(kind.0 as u64);
                                    record.push(allockind.to_bits() as u64);
                                }

                                Attribute::Allocsize(allocsize) => {
                                    record.reserve(3);
                                    record.push(1);
                                    record.push(kind.0 as u64);
                                    record.push(allocsize.to_llvm().to_bits());
                                }
                                Attribute::Memory(memory) => {
                                    record.reserve(3);
                                    record.push(1);
                                    record.push(kind.0 as u64);
                                    // gleamx fix: LLVM 22's encoding (see `AttributeMemory::to_llvm`).
                                    record.push(memory.to_llvm());
                                }
                                Attribute::Uwtable(uwtable) => {
                                    if uwtable != AttributeUwTable::None {
                                        record.reserve(3);
                                        record.push(1);
                                        record.push(kind.0 as u64);
                                        record.push(uwtable as u64);
                                    }
                                }
                                Attribute::VscaleRange(vscale_range) => {
                                    record.reserve(3);
                                    record.push(1);
                                    record.push(kind.0 as u64);
                                    record.push(vscale_range.to_llvm().to_bits());
                                }
                                Attribute::String(string_attr) => {
                                    let string_attr_kind_slice =
                                        string_attr.kind.slice(self).unwrap();
                                    let string_attr_value_slice =
                                        if string_attr.value != String::NONE {
                                            Some(string_attr.value.slice(self).unwrap())
                                        } else {
                                            None
                                        };

                                    record.reserve(
                                        2 + string_attr_kind_slice.len()
                                            + match string_attr_value_slice {
                                                Some(slice) => slice.len() + 1,
                                                None => 0,
                                            },
                                    );
                                    record.push(if string_attr.value == String::NONE {
                                        3
                                    } else {
                                        4
                                    });
                                    for &c in string_attr.kind.slice(self).unwrap() {
                                        record.push(c as u64);
                                    }
                                    record.push(0);
                                    if let Some(slice) = string_attr_value_slice {
                                        for &c in slice {
                                            record.push(c as u64);
                                        }
                                        record.push(0);
                                    }
                                }
                                Attribute::None(never) => match never {},
                            }
                        }

                        paramattr_group_block.write_unabbrev(3, &record);
                    }
                }

                paramattr_group_block.end();
            }

            // PARAMATTR_BLOCK
            {
                let mut paramattr_block =
                    module_block.enter_sub_block::<ModuleBlockParamattrBlock>(true);

                for &func_attributes in self.function_attributes_set.keys() {
                    let func_attributes_slice = func_attributes.slice(self);
                    record.clear();
                    record.reserve(func_attributes_slice.len());
                    for (i, &attributes) in func_attributes_slice.iter().enumerate() {
                        let attributes_slice = attributes.slice(self);
                        if attributes_slice.is_empty() {
                            continue;
                        }

                        let group_index = attributes_set
                            .get_index_of(&(attributes, u32::try_from(i).unwrap()))
                            .unwrap();
                        record.push(group_index as u64);
                    }

                    paramattr_block.write_abbrev(&ModuleBlockParamattrBlockEntry {
                        group_indices: &record,
                    });
                }

                paramattr_block.end();
            }

            let mut globals: IndexSet<GlobalIndex> = IndexSet::default();
            globals.reserve(self.variables.len() + self.functions.len() + self.aliases.len());

            for (variable_i, variable) in self.variables.iter().enumerate() {
                // Skip the variable if its global has been repurposed for something else.
                match variable.global.ptr_const(self).kind {
                    GlobalKind::Variable(v) => {
                        if v.0 as usize != variable_i {
                            continue;
                        }
                    }
                    _ => continue,
                }

                globals.insert(variable.global);
            }

            for (function_i, function) in self.functions.iter().enumerate() {
                // Skip the function if its global has been repurposed for something else.
                match function.global.ptr_const(self).kind {
                    GlobalKind::Function(f) => {
                        if f.0 as usize != function_i {
                            continue;
                        }
                    }
                    _ => continue,
                }

                globals.insert(function.global);
            }

            for (alias_i, alias) in self.aliases.iter().enumerate() {
                // Skip the alias if its global has been repurposed for something else.
                match alias.global.ptr_const(self).kind {
                    GlobalKind::Alias(a) => {
                        if a.0 as usize != alias_i {
                            continue;
                        }
                    }
                    _ => continue,
                }

                globals.insert(alias.global);
            }

            // zig: reference/Builder.zig:16209 toBitcode (Roc addition)
            // Comdats
            for comdat in &self.comdats {
                let name_index = comdat.name.to_index().unwrap();
                module_block.write_abbrev(&ModuleBlockComdat {
                    strtab_offset: self.strtab_string_indices[name_index] as usize,
                    strtab_size: (self.strtab_string_indices[name_index + 1]
                        - self.strtab_string_indices[name_index])
                        as usize,
                    selection_kind: comdat.selection_kind,
                });
            }

            // Globals
            {
                let mut section_map: IndexSet<String> = IndexSet::default();
                section_map.reserve(globals.len());

                // Indexed loops: the partition interns a strtab string.
                for variable_i in 0..self.variables.len() {
                    let variable = self.variables[variable_i];
                    // Skip the variable if its global has been repurposed for something else.
                    match variable.global.ptr_const(self).kind {
                        GlobalKind::Variable(v) => {
                            if v.0 as usize != variable_i {
                                continue;
                            }
                        }
                        _ => continue,
                    }

                    let section = 'blk: {
                        if variable.section == String::NONE {
                            break 'blk 0;
                        }
                        let (gop_index, inserted) = section_map.insert_full(variable.section);
                        if inserted {
                            module_block.write_abbrev(&ModuleBlockString {
                                code: 5,
                                string: variable.section.slice(self).unwrap(),
                            });
                        }
                        gop_index + 1
                    };

                    let constant_adapter = ConstantAdapter {
                        builder: self,
                        globals: &globals,
                    };
                    let initid = if variable.init == Constant::NO_INIT {
                        0
                    } else {
                        constant_adapter.get_constant_index(variable.init) + 1
                    };

                    let strtab = variable.global.strtab(self);

                    let global = *variable.global.ptr_const(self);
                    let abbrev = ModuleBlockVariable {
                        strtab_offset: strtab.offset as usize,
                        strtab_size: strtab.size as usize,
                        type_index: global.type_,
                        is_const: ModuleBlockVariableAddrSpaceAndIsConst {
                            is_const: match variable.mutability {
                                Mutability::Global => false,
                                Mutability::Constant => true,
                            },
                            one: 1,
                            addr_space: global.addr_space,
                        },
                        initid,
                        linkage: global.linkage,
                        alignment: variable.alignment.to_llvm(),
                        section,
                        visibility: global.visibility,
                        thread_local: variable.thread_local,
                        unnamed_addr: global.unnamed_addr,
                        externally_initialized: global.externally_initialized,
                        dllstorageclass: global.dll_storage_class,
                        // zig: reference/Builder.zig:16273 toBitcode (Roc addition)
                        comdat: Builder::comdat_id(variable.comdat),
                        preemption: global.preemption,
                    };
                    // gleamx fix: upstream never wrote the partition. LLVM 22 writes
                    // its strtab offset and size after DSO_Local; the abbreviation
                    // has no such operands, so the record is unabbreviated.
                    if global.partition == String::NONE {
                        module_block.write_abbrev(&abbrev);
                    } else {
                        let partition = self.partition_strtab(global.partition);
                        let mut operands = abbrev_operands(module_block.bitcode, &abbrev);
                        operands.extend(partition);
                        module_block
                            .write_unabbrev(ir::ModuleBlockCode::Globalvar as u32, &operands);
                    }
                }

                for func_i in 0..self.functions.len() {
                    let func = &self.functions[func_i];
                    // Skip the function if its global has been repurposed for something else.
                    match func.global.ptr_const(self).kind {
                        GlobalKind::Function(f) => {
                            if f.0 as usize != func_i {
                                continue;
                            }
                        }
                        _ => continue,
                    }

                    let section = 'blk: {
                        if func.section == String::NONE {
                            break 'blk 0;
                        }
                        let (gop_index, inserted) = section_map.insert_full(func.section);
                        if inserted {
                            module_block.write_abbrev(&ModuleBlockString {
                                code: 5,
                                string: func.section.slice(self).unwrap(),
                            });
                        }
                        gop_index + 1
                    };

                    let paramattr_index =
                        match self.function_attributes_set.get_index_of(&func.attributes) {
                            Some(index) => index + 1,
                            None => 0,
                        };

                    let strtab = func.global.strtab(self);

                    let global = *func.global.ptr_const(self);
                    let abbrev = ModuleBlockFunction {
                        strtab_offset: strtab.offset as usize,
                        strtab_size: strtab.size as usize,
                        type_index: global.type_,
                        call_conv: func.call_conv,
                        is_proto: func.instructions.is_empty(),
                        linkage: global.linkage,
                        paramattr: paramattr_index,
                        alignment: func.alignment.to_llvm(),
                        section,
                        visibility: global.visibility,
                        unnamed_addr: global.unnamed_addr,
                        dllstorageclass: global.dll_storage_class,
                        // zig: reference/Builder.zig:16328 toBitcode (Roc addition)
                        comdat: Builder::comdat_id(func.comdat),
                        preemption: global.preemption,
                        addr_space: global.addr_space,
                    };
                    // gleamx fix: the partition, after the address space (see variables).
                    if global.partition == String::NONE {
                        module_block.write_abbrev(&abbrev);
                    } else {
                        let partition = self.partition_strtab(global.partition);
                        let mut operands = abbrev_operands(module_block.bitcode, &abbrev);
                        operands.extend(partition);
                        module_block
                            .write_unabbrev(ir::ModuleBlockCode::Function as u32, &operands);
                    }
                }

                for alias_i in 0..self.aliases.len() {
                    let alias = self.aliases[alias_i];
                    // Skip the alias if its global has been repurposed for something else.
                    match alias.global.ptr_const(self).kind {
                        GlobalKind::Alias(a) => {
                            if a.0 as usize != alias_i {
                                continue;
                            }
                        }
                        _ => continue,
                    }

                    let strtab = alias.global.strtab(self);

                    // LLVM requires the types to match
                    let aliasee_addr_space = alias.aliasee.type_of(self).pointer_addr_space(self);
                    let global = alias.global.ptr_const(self);
                    assert!(global.addr_space == aliasee_addr_space);

                    let constant_adapter = ConstantAdapter {
                        builder: self,
                        globals: &globals,
                    };
                    let abbrev = ModuleBlockAlias {
                        strtab_offset: strtab.offset as usize,
                        strtab_size: strtab.size as usize,
                        type_index: global.type_,
                        addr_space: global.addr_space,
                        aliasee: constant_adapter.get_constant_index(alias.aliasee),
                        linkage: global.linkage,
                        visibility: global.visibility,
                        thread_local: alias.thread_local,
                        unnamed_addr: global.unnamed_addr,
                        dllstorageclass: global.dll_storage_class,
                        preemption: global.preemption,
                    };
                    // gleamx fix: the partition, after DSO_Local (see variables).
                    let partition_name = global.partition;
                    if partition_name == String::NONE {
                        module_block.write_abbrev(&abbrev);
                    } else {
                        let partition = self.partition_strtab(partition_name);
                        let mut operands = abbrev_operands(module_block.bitcode, &abbrev);
                        operands.extend(partition);
                        module_block.write_unabbrev(ir::ModuleBlockCode::Alias as u32, &operands);
                    }
                }
            }

            // CONSTANTS_BLOCK
            {
                let mut constants_block =
                    module_block.enter_sub_block::<ModuleBlockConstantsBlock>(true);

                let mut current_type = Type::NONE;
                for index in 0..self.constant_items.len() {
                    record.clear();
                    let constant = Constant(u32::try_from(index).unwrap());
                    let constant_type = constant.type_of(self);
                    if constant_type != current_type {
                        constants_block.write_abbrev(&ModuleBlockConstantsBlockSetType {
                            type_id: constant_type,
                        });
                        current_type = constant_type;
                    }
                    let ConstantItem { tag, data } = self.constant_items[index];
                    match tag {
                        ConstantTag::Null | ConstantTag::Zeroinitializer | ConstantTag::None => {
                            constants_block.write_abbrev(&ModuleBlockConstantsBlockNull {})
                        }
                        ConstantTag::Undef => {
                            constants_block.write_abbrev(&ModuleBlockConstantsBlockUndef {})
                        }
                        ConstantTag::Poison => {
                            constants_block.write_abbrev(&ModuleBlockConstantsBlockPoison {})
                        }
                        ConstantTag::PositiveInteger | ConstantTag::NegativeInteger => {
                            let extra =
                                ConstantInteger::from_bits(self.constant_limbs[data as usize]);
                            let limbs_start = data as usize + ConstantInteger::LIMBS;
                            let bigint = BigIntConst {
                                limbs: &self.constant_limbs
                                    [limbs_start..limbs_start + extra.limbs_len as usize],
                                positive: match tag {
                                    ConstantTag::PositiveInteger => true,
                                    ConstantTag::NegativeInteger => false,
                                    _ => unreachable!(),
                                },
                            };
                            let bit_count = extra.type_.scalar_bits(self);
                            let val: i64 = if bit_count <= 64 {
                                bigint.to_i64().unwrap()
                            } else if let Some(val) = bigint.to_u63() {
                                val as i64
                            } else {
                                let limbs_len = bit_count.div_ceil(64) as usize;
                                record.resize(limbs_len, 0);
                                bigint.write_twos_complement(&mut record);
                                for limb in record.iter_mut() {
                                    *limb = rotate_signed(*limb as i64);
                                }
                                constants_block.write_unabbrev(5, &record);
                                continue;
                            };
                            constants_block.write_abbrev(&ModuleBlockConstantsBlockInteger {
                                value: rotate_signed(val),
                            });
                        }
                        ConstantTag::Half => constants_block
                            .write_abbrev(&ModuleBlockConstantsBlockHalf { value: data as u16 }),
                        // gleamx fix: a bfloat constant is stored as the bits of an f32
                        // whose low half is zero; the bfloat is the high half.
                        ConstantTag::Bfloat => {
                            constants_block.write_abbrev(&ModuleBlockConstantsBlockHalf {
                                value: (data >> 16) as u16,
                            })
                        }
                        ConstantTag::Float => constants_block
                            .write_abbrev(&ModuleBlockConstantsBlockFloat { value: data }),
                        ConstantTag::Double => {
                            let extra = self.constant_extra_data::<ConstantDouble>(data);
                            constants_block.write_abbrev(&ModuleBlockConstantsBlockDouble {
                                value: (extra.hi as u64) << 32 | extra.lo as u64,
                            });
                        }
                        ConstantTag::X86Fp80 => {
                            let extra = self.constant_extra_data::<ConstantFp80>(data);
                            constants_block.write_abbrev(&ModuleBlockConstantsBlockFp80 {
                                hi: (extra.hi as u64) << 48
                                    | (extra.lo_hi as u64) << 16
                                    | (extra.lo_lo >> 16) as u64,
                                lo: extra.lo_lo as u16,
                            });
                        }
                        ConstantTag::Fp128 | ConstantTag::PpcFp128 => {
                            let extra = self.constant_extra_data::<ConstantFp128>(data);
                            constants_block.write_abbrev(&ModuleBlockConstantsBlockFp128 {
                                lo: (extra.lo_hi as u64) << 32 | extra.lo_lo as u64,
                                hi: (extra.hi_hi as u64) << 32 | extra.hi_lo as u64,
                            });
                        }
                        ConstantTag::Array
                        | ConstantTag::Vector
                        | ConstantTag::Structure
                        | ConstantTag::PackedStructure => {
                            let mut extra =
                                self.constant_extra_data_trail::<ConstantAggregate>(data);
                            let len = u32::try_from(extra.data.type_.aggregate_len(self)).unwrap();
                            let values = extra.trail.next::<Constant>(len, self);

                            let constant_adapter = ConstantAdapter {
                                builder: self,
                                globals: &globals,
                            };
                            constants_block.write_abbrev_adapted(
                                &ModuleBlockConstantsBlockAggregate { values: &values },
                                &constant_adapter,
                            );
                        }
                        ConstantTag::Splat => {
                            let extra = self.constant_extra_data::<ConstantSplat>(data);
                            let vector_len = extra.type_.vector_len(self);
                            let constant_adapter = ConstantAdapter {
                                builder: self,
                                globals: &globals,
                            };
                            let c = constant_adapter.get_constant_index(extra.value);

                            constants_block.bitcode.write_bits(
                                BlockWriter::<ModuleBlockConstantsBlock>::abbrev_id::<
                                    ModuleBlockConstantsBlockAggregate<'_>,
                                >() as u64,
                                BlockWriter::<ModuleBlockConstantsBlock>::ABBREV_LEN as u16,
                            );
                            constants_block.bitcode.write_vbr(vector_len as u64, 6);
                            for _ in 0..vector_len {
                                constants_block.bitcode.write_bits(
                                    c as u64,
                                    const {
                                        array_fixed_width(
                                            ModuleBlockConstantsBlockAggregate::OPS,
                                            1,
                                        )
                                    },
                                );
                            }
                        }
                        ConstantTag::String => {
                            let str = String(data);
                            if str == String::NONE {
                                constants_block.write_abbrev(&ModuleBlockConstantsBlockNull {});
                            } else {
                                let slice = str.slice(self).unwrap();
                                if !slice.is_empty() && slice[slice.len() - 1] == 0 {
                                    constants_block.write_abbrev(
                                        &ModuleBlockConstantsBlockCString {
                                            string: &slice[0..slice.len() - 1],
                                        },
                                    )
                                } else {
                                    constants_block.write_abbrev(&ModuleBlockConstantsBlockString {
                                        string: slice,
                                    })
                                }
                            }
                        }
                        ConstantTag::Bitcast
                        | ConstantTag::Inttoptr
                        | ConstantTag::Ptrtoint
                        | ConstantTag::Addrspacecast
                        | ConstantTag::Trunc => {
                            let extra = self.constant_extra_data::<ConstantCast>(data);
                            let constant_adapter = ConstantAdapter {
                                builder: self,
                                globals: &globals,
                            };
                            constants_block.write_abbrev_adapted(
                                &ModuleBlockConstantsBlockCast {
                                    type_index: extra.type_,
                                    val: extra.val,
                                    opcode: tag.to_cast_opcode(),
                                },
                                &constant_adapter,
                            );
                        }
                        // gleamx fix: `shl` constant expressions are gone (LLVM 19
                        // removed them).
                        ConstantTag::Add | ConstantTag::Sub | ConstantTag::Xor => {
                            let extra = self.constant_extra_data::<ConstantBinary>(data);
                            let constant_adapter = ConstantAdapter {
                                builder: self,
                                globals: &globals,
                            };
                            constants_block.write_abbrev_adapted(
                                &ModuleBlockConstantsBlockBinary {
                                    opcode: tag.to_binary_opcode(),
                                    lhs: extra.lhs,
                                    rhs: extra.rhs,
                                },
                                &constant_adapter,
                            );
                        }
                        // gleamx fix: CE_BINOP: [opcode, lhs, rhs, flags]. The `Binary`
                        // abbreviation has no flags operand, so these were written as
                        // plain `add`/`sub`. The flags are OBO_NO_UNSIGNED_WRAP (bit 0)
                        // and OBO_NO_SIGNED_WRAP (bit 1), as for INST_BINOP.
                        ConstantTag::AddNsw
                        | ConstantTag::AddNuw
                        | ConstantTag::SubNsw
                        | ConstantTag::SubNuw => {
                            let extra = self.constant_extra_data::<ConstantBinary>(data);
                            let constant_adapter = ConstantAdapter {
                                builder: self,
                                globals: &globals,
                            };
                            constants_block.write_unabbrev(
                                ModuleBlockConstantsBlockCode::CeBinop as u32,
                                &[
                                    tag.to_binary_opcode() as u64,
                                    constant_adapter.get_constant_index(extra.lhs) as u64,
                                    constant_adapter.get_constant_index(extra.rhs) as u64,
                                    match tag {
                                        ConstantTag::AddNuw | ConstantTag::SubNuw => 1 << 0,
                                        ConstantTag::AddNsw | ConstantTag::SubNsw => 1 << 1,
                                        _ => unreachable!(),
                                    },
                                ],
                            );
                        }
                        ConstantTag::Getelementptr | ConstantTag::GetelementptrInbounds => {
                            let mut extra =
                                self.constant_extra_data_trail::<ConstantGetElementPtr>(data);
                            let indices = extra
                                .trail
                                .next::<Constant>(extra.data.info.indices_len as u32, self);
                            record.reserve(1 + 2 + 2 * indices.len());

                            // gleamx fix: types are written as their bitcode ids
                            // (`typeBitcodeIds`), here and below.
                            record.push(constants_block.bitcode.id(extra.data.type_).0 as u64);

                            // gleamx fix: a GEP with `inrange` is a CE_GEP_WITH_INRANGE
                            // record, `[ty, flags, bitwidth, start, end, n x (ty, val)]`,
                            // as LLVM 22 writes it (flags: GEP_INBOUNDS and GEP_NUSW,
                            // which `inbounds` implies). The range is a constant range
                            // in the index type of the base's address space.
                            let inrange = ConstantGetElementPtr::in_range(data, self);
                            if let Some(range) = inrange {
                                record.push(match tag {
                                    ConstantTag::Getelementptr => 0,
                                    ConstantTag::GetelementptrInbounds => 1 << 0 | 1 << 1,
                                    _ => unreachable!(),
                                });
                                let base_ty = extra.data.base.type_of(self);
                                let bits = self
                                    .data_layout
                                    .get_pointer_spec(
                                        base_ty.scalar_type(self).pointer_addr_space(self),
                                    )
                                    .index_bit_width;
                                self.append_in_range(&mut record, bits, range);
                                record.reserve(2 + 2 * indices.len());
                            }

                            let base_type = extra.data.base.type_of(self);
                            record.push(constants_block.bitcode.id(base_type).0 as u64);
                            record.push(
                                ConstantAdapter {
                                    builder: self,
                                    globals: &globals,
                                }
                                .get_constant_index(extra.data.base)
                                    as u64,
                            );

                            for &i in &indices {
                                let i_type = i.type_of(self);
                                record.push(constants_block.bitcode.id(i_type).0 as u64);
                                record.push(
                                    ConstantAdapter {
                                        builder: self,
                                        globals: &globals,
                                    }
                                    .get_constant_index(i)
                                        as u64,
                                );
                            }

                            constants_block.write_unabbrev(
                                if inrange.is_some() {
                                    31
                                } else {
                                    match tag {
                                        ConstantTag::Getelementptr => 12,
                                        ConstantTag::GetelementptrInbounds => 20,
                                        _ => unreachable!(),
                                    }
                                },
                                &record,
                            );
                        }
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
                        | ConstantTag::AsmSideeffectAlignstackInteldialectUnwind => {
                            let extra = self.constant_extra_data::<ConstantAssembly>(data);

                            let assembly_slice = extra.assembly.slice(self).unwrap();
                            let constraints_slice = extra.constraints.slice(self).unwrap();

                            record.reserve(4 + assembly_slice.len() + constraints_slice.len());

                            // gleamx fix: the bitcode id (`typeBitcodeIds`).
                            record.push(constants_block.bitcode.id(extra.type_).0 as u64);
                            record.push(match tag {
                                ConstantTag::Asm => 0,
                                ConstantTag::AsmSideeffect => 0b0001,
                                ConstantTag::AsmSideeffectAlignstack => 0b0011,
                                ConstantTag::AsmSideeffectInteldialect => 0b0101,
                                ConstantTag::AsmSideeffectAlignstackInteldialect => 0b0111,
                                ConstantTag::AsmSideeffectUnwind => 0b1001,
                                ConstantTag::AsmSideeffectAlignstackUnwind => 0b1011,
                                ConstantTag::AsmSideeffectInteldialectUnwind => 0b1101,
                                ConstantTag::AsmSideeffectAlignstackInteldialectUnwind => 0b1111,
                                ConstantTag::AsmAlignstack => 0b0010,
                                ConstantTag::AsmInteldialect => 0b0100,
                                ConstantTag::AsmAlignstackInteldialect => 0b0110,
                                ConstantTag::AsmUnwind => 0b1000,
                                ConstantTag::AsmAlignstackUnwind => 0b1010,
                                ConstantTag::AsmInteldialectUnwind => 0b1100,
                                ConstantTag::AsmAlignstackInteldialectUnwind => 0b1110,
                                _ => unreachable!(),
                            });

                            record.push(assembly_slice.len() as u64);
                            for &c in assembly_slice {
                                record.push(c as u64);
                            }

                            record.push(constraints_slice.len() as u64);
                            for &c in constraints_slice {
                                record.push(c as u64);
                            }

                            constants_block.write_unabbrev(30, &record);
                        }
                        ConstantTag::Blockaddress => {
                            let extra = self.constant_extra_data::<ConstantBlockAddress>(data);
                            let constant_adapter = ConstantAdapter {
                                builder: self,
                                globals: &globals,
                            };
                            constants_block.write_abbrev(&ModuleBlockConstantsBlockBlockAddress {
                                type_id: extra.function.type_of(self),
                                function: constant_adapter
                                    .get_constant_index(extra.function.to_const(self)),
                                block: extra.block.0,
                            });
                        }
                        ConstantTag::DsoLocalEquivalent | ConstantTag::NoCfi => {
                            let function = FunctionIndex(data);
                            let constant_adapter = ConstantAdapter {
                                builder: self,
                                globals: &globals,
                            };
                            constants_block.write_abbrev(
                                &ModuleBlockConstantsBlockDsoLocalEquivalentOrNoCfi {
                                    code: match tag {
                                        ConstantTag::DsoLocalEquivalent => {
                                            ModuleBlockConstantsBlockCode::DsoLocalEquivalent
                                        }
                                        ConstantTag::NoCfi => {
                                            ModuleBlockConstantsBlockCode::NoCfiValue
                                        }
                                        _ => unreachable!(),
                                    },
                                    type_id: function.type_of(self),
                                    function: constant_adapter
                                        .get_constant_index(function.to_const(self)),
                                },
                            );
                        }
                    }
                }

                constants_block.end();
            }

            // METADATA_KIND_BLOCK
            {
                let mut metadata_kind_block =
                    module_block.enter_sub_block::<ModuleBlockMetadataKindBlock>(true);

                for &field in FixedMetadataKind::ALL {
                    let field_name = field.name();
                    // don't include `dbg` in stripped functions
                    if !(self.strip && field_name == "dbg") {
                        metadata_kind_block.write_abbrev(&ModuleBlockMetadataKindBlockKind {
                            id: field as u32,
                            name: field_name.as_bytes(),
                        });
                    }
                }

                metadata_kind_block.end();
            }

            // METADATA_BLOCK
            {
                let mut metadata_block =
                    module_block.enter_sub_block::<ModuleBlockMetadataBlock>(true);

                type MetadataBlockWriter<'w> = BlockWriter<'w, ModuleBlockMetadataBlock>;

                // Emit all Metadata.Strings
                let strings_len = u32::try_from(self.metadata_string_map.count()).unwrap();
                if strings_len > 0 {
                    let string_bytes_offset = {
                        let mut string_bytes_bit_offset: u32 = 0;
                        for (start, end) in self.metadata_string_indices[0..strings_len as usize]
                            .iter()
                            .zip(&self.metadata_string_indices[1..])
                        {
                            string_bytes_bit_offset +=
                                BitcodeWriter::bits_vbr((end - start) as u64, 6) as u32;
                        }
                        let aligned = string_bytes_bit_offset.next_multiple_of(32);
                        // `@divExact`
                        assert!(aligned.is_multiple_of(8));
                        aligned / 8
                    };
                    let string_bytes_len = u32::try_from(self.metadata_string_bytes.len())
                        .unwrap()
                        .next_multiple_of(4);

                    metadata_block.bitcode.write_bits(
                        MetadataBlockWriter::abbrev_id::<ModuleBlockMetadataBlockStrings<'_>>()
                            as u64,
                        MetadataBlockWriter::ABBREV_LEN as u16,
                    );

                    metadata_block.bitcode.write_vbr(strings_len as u64, 6);
                    metadata_block
                        .bitcode
                        .write_vbr(string_bytes_offset as u64, 6);

                    metadata_block
                        .bitcode
                        .write_vbr((string_bytes_offset + string_bytes_len) as u64, 6);

                    metadata_block.bitcode.align_to_32();

                    for (start, end) in self.metadata_string_indices[0..strings_len as usize]
                        .iter()
                        .zip(&self.metadata_string_indices[1..])
                    {
                        metadata_block.bitcode.write_vbr((end - start) as u64, 6);
                    }

                    metadata_block
                        .bitcode
                        .write_blob(&self.metadata_string_bytes);
                }

                for item_index in 0..self.metadata_items.len() {
                    let MetadataItem { tag, data } = self.metadata_items[item_index];
                    record.clear();
                    if tag == MetadataTag::Constant {
                        let constant = Constant(data);
                        let ty = constant.type_of(self);
                        let metadata_adapter = MetadataAdapter {
                            constant_adapter: ConstantAdapter {
                                builder: self,
                                globals: &globals,
                            },
                        };
                        metadata_block.write_abbrev_adapted(
                            &ModuleBlockMetadataBlockConstant { ty, constant },
                            &metadata_adapter,
                        );
                        continue;
                    }
                    let metadata_adapter = MetadataAdapter {
                        constant_adapter: ConstantAdapter {
                            builder: self,
                            globals: &globals,
                        },
                    };
                    match tag {
                        MetadataTag::File => {
                            let extra = self.metadata_extra_data::<MetadataFile>(data);

                            metadata_block.write_abbrev_adapted(
                                &ModuleBlockMetadataBlockFile {
                                    filename: extra.filename,
                                    directory: extra.directory,
                                },
                                &metadata_adapter,
                            );
                        }
                        kind @ (MetadataTag::CompileUnit | MetadataTag::CompileUnitOptimized) => {
                            let extra = self.metadata_extra_data::<MetadataCompileUnit>(data);
                            metadata_block.write_abbrev_adapted(
                                &ModuleBlockMetadataBlockCompileUnit {
                                    // zig: reference/Builder.zig:16799 toBitcode (Roc addition)
                                    source_language: self.dwarf_source_language,
                                    file: extra.file,
                                    producer: extra.producer,
                                    is_optimized: match kind {
                                        MetadataTag::CompileUnit => false,
                                        MetadataTag::CompileUnitOptimized => true,
                                        _ => unreachable!(),
                                    },
                                    enums: extra.enums,
                                    globals: extra.globals,
                                },
                                &metadata_adapter,
                            );
                        }
                        kind @ (MetadataTag::Subprogram
                        | MetadataTag::SubprogramLocal
                        | MetadataTag::SubprogramDefinition
                        | MetadataTag::SubprogramLocalDefinition
                        | MetadataTag::SubprogramOptimized
                        | MetadataTag::SubprogramOptimizedLocal
                        | MetadataTag::SubprogramOptimizedDefinition
                        | MetadataTag::SubprogramOptimizedLocalDefinition) => {
                            let extra = self.metadata_extra_data::<MetadataSubprogram>(data);

                            let sp_flags_bits = kind as u32 - MetadataTag::Subprogram as u32;
                            assert!(sp_flags_bits < 1 << 3);
                            metadata_block.write_abbrev_adapted(
                                &ModuleBlockMetadataBlockSubprogram {
                                    scope: extra.file,
                                    name: extra.name,
                                    linkage_name: extra.linkage_name,
                                    file: extra.file,
                                    line: extra.line,
                                    ty: extra.ty,
                                    scope_line: extra.scope_line,
                                    sp_flags: MetadataSubprogramDISPFlags::from_bits(
                                        sp_flags_bits << 2,
                                    ),
                                    flags: extra.di_flags,
                                    compile_unit: extra.compile_unit,
                                },
                                &metadata_adapter,
                            );
                        }
                        MetadataTag::LexicalBlock => {
                            let extra = self.metadata_extra_data::<MetadataLexicalBlock>(data);
                            metadata_block.write_abbrev_adapted(
                                &ModuleBlockMetadataBlockLexicalBlock {
                                    scope: extra.scope,
                                    file: extra.file,
                                    line: extra.line,
                                    column: extra.column,
                                },
                                &metadata_adapter,
                            );
                        }
                        MetadataTag::Location => {
                            let extra = self.metadata_extra_data::<MetadataLocation>(data);
                            metadata_block.write_abbrev_adapted(
                                &ModuleBlockMetadataBlockLocation {
                                    line: extra.line,
                                    column: extra.column,
                                    scope: extra.scope,
                                    inlined_at: extra.inlined_at,
                                },
                                &metadata_adapter,
                            );
                        }
                        kind @ (MetadataTag::BasicBoolType
                        | MetadataTag::BasicUnsignedType
                        | MetadataTag::BasicSignedType
                        | MetadataTag::BasicFloatType) => {
                            let extra = self.metadata_extra_data::<MetadataBasicType>(data);
                            metadata_block.write_abbrev_adapted(
                                &ModuleBlockMetadataBlockBasicType {
                                    name: extra.name,
                                    size_in_bits: extra.bit_size(),
                                    encoding: match kind {
                                        MetadataTag::BasicBoolType => dw_ate::BOOLEAN,
                                        MetadataTag::BasicUnsignedType => dw_ate::UNSIGNED,
                                        MetadataTag::BasicSignedType => dw_ate::SIGNED,
                                        MetadataTag::BasicFloatType => dw_ate::FLOAT,
                                        _ => unreachable!(),
                                    },
                                },
                                &metadata_adapter,
                            );
                        }
                        kind @ (MetadataTag::CompositeStructType
                        | MetadataTag::CompositeUnionType
                        | MetadataTag::CompositeEnumerationType
                        | MetadataTag::CompositeArrayType
                        | MetadataTag::CompositeVectorType) => {
                            let extra = self.metadata_extra_data::<MetadataCompositeType>(data);

                            metadata_block.write_abbrev_adapted(
                                &ModuleBlockMetadataBlockCompositeType {
                                    tag: match kind {
                                        MetadataTag::CompositeStructType => dw_tag::STRUCTURE_TYPE,
                                        MetadataTag::CompositeUnionType => dw_tag::UNION_TYPE,
                                        MetadataTag::CompositeEnumerationType => {
                                            dw_tag::ENUMERATION_TYPE
                                        }
                                        MetadataTag::CompositeArrayType
                                        | MetadataTag::CompositeVectorType => dw_tag::ARRAY_TYPE,
                                        _ => unreachable!(),
                                    },
                                    name: extra.name,
                                    file: extra.file,
                                    line: extra.line,
                                    scope: extra.scope,
                                    underlying_type: extra.underlying_type,
                                    size_in_bits: extra.bit_size(),
                                    align_in_bits: extra.bit_align(),
                                    flags: if kind == MetadataTag::CompositeVectorType {
                                        MetadataDIFlags {
                                            vector: true,
                                            ..Default::default()
                                        }
                                    } else {
                                        MetadataDIFlags::default()
                                    },
                                    elements: extra.fields_tuple,
                                },
                                &metadata_adapter,
                            );
                        }
                        kind @ (MetadataTag::DerivedPointerType
                        | MetadataTag::DerivedMemberType
                        | MetadataTag::DerivedTypedefType) => {
                            let extra = self.metadata_extra_data::<MetadataDerivedType>(data);
                            metadata_block.write_abbrev_adapted(
                                &ModuleBlockMetadataBlockDerivedType {
                                    tag: match kind {
                                        MetadataTag::DerivedPointerType => dw_tag::POINTER_TYPE,
                                        MetadataTag::DerivedMemberType => dw_tag::MEMBER,
                                        MetadataTag::DerivedTypedefType => dw_tag::TYPEDEF,
                                        _ => unreachable!(),
                                    },
                                    name: extra.name,
                                    file: extra.file,
                                    line: extra.line,
                                    scope: extra.scope,
                                    underlying_type: extra.underlying_type,
                                    size_in_bits: extra.bit_size(),
                                    align_in_bits: extra.bit_align(),
                                    offset_in_bits: extra.bit_offset(),
                                },
                                &metadata_adapter,
                            );
                        }
                        MetadataTag::SubroutineType => {
                            let extra = self.metadata_extra_data::<MetadataSubroutineType>(data);

                            metadata_block.write_abbrev_adapted(
                                &ModuleBlockMetadataBlockSubroutineType {
                                    types: extra.types_tuple,
                                },
                                &metadata_adapter,
                            );
                        }
                        kind @ (MetadataTag::EnumeratorUnsigned
                        | MetadataTag::EnumeratorSignedPositive
                        | MetadataTag::EnumeratorSignedNegative) => {
                            let extra = self.metadata_extra_data::<MetadataEnumerator>(data);
                            let limbs_start = extra.limbs_index as usize;
                            let bigint = BigIntConst {
                                limbs: &self.metadata_limbs
                                    [limbs_start..limbs_start + extra.limbs_len as usize],
                                positive: match kind {
                                    MetadataTag::EnumeratorUnsigned
                                    | MetadataTag::EnumeratorSignedPositive => true,
                                    MetadataTag::EnumeratorSignedNegative => false,
                                    _ => unreachable!(),
                                },
                            };
                            let flags = ModuleBlockMetadataBlockEnumeratorFlags {
                                distinct: false,
                                unsigned: match kind {
                                    MetadataTag::EnumeratorUnsigned => true,
                                    MetadataTag::EnumeratorSignedPositive
                                    | MetadataTag::EnumeratorSignedNegative => false,
                                    _ => unreachable!(),
                                },
                                bigint: true,
                            };
                            let val: i64 = if let Some(val) = bigint.to_i64() {
                                val
                            } else if let Some(val) = bigint.to_u64() {
                                val as i64
                            } else {
                                let limbs_len = extra.bit_width.div_ceil(64) as usize;
                                record.reserve(3 + limbs_len);
                                record.push(flags.to_bits() as u64);
                                record.push(extra.bit_width as u64);
                                record.push(
                                    metadata_adapter
                                        .get_optional_metadata_index(extra.name.to_metadata())
                                        as u64,
                                );
                                let limbs_offset = record.len();
                                record.resize(limbs_offset + limbs_len, 0);
                                let limbs = &mut record[limbs_offset..];
                                bigint.write_twos_complement(limbs);
                                for limb in limbs.iter_mut() {
                                    *limb = rotate_signed(*limb as i64);
                                }
                                metadata_block.write_unabbrev(
                                    ModuleBlockMetadataBlockCode::Enumerator as u32,
                                    &record,
                                );
                                continue;
                            };
                            metadata_block.write_abbrev_adapted(
                                &ModuleBlockMetadataBlockEnumerator {
                                    flags,
                                    bit_width: extra.bit_width,
                                    name: extra.name,
                                    value: rotate_signed(val),
                                },
                                &metadata_adapter,
                            );
                        }
                        MetadataTag::Subrange => {
                            let extra = self.metadata_extra_data::<MetadataSubrange>(data);
                            metadata_block.write_abbrev_adapted(
                                &ModuleBlockMetadataBlockSubrange {
                                    count: extra.count,
                                    lower_bound: extra.lower_bound,
                                },
                                &metadata_adapter,
                            );
                        }
                        MetadataTag::Expression => {
                            let mut extra =
                                self.metadata_extra_data_trail::<MetadataExpression>(data);
                            let elements = extra.trail.next::<u32>(extra.data.elements_len, self);
                            metadata_block.write_abbrev_adapted(
                                &ModuleBlockMetadataBlockExpression {
                                    elements: &elements,
                                },
                                &metadata_adapter,
                            );
                        }
                        MetadataTag::Tuple => {
                            let mut extra = self.metadata_extra_data_trail::<MetadataTuple>(data);
                            let elements = extra
                                .trail
                                .next::<MetadataOptional>(extra.data.elements_len, self);
                            metadata_block.write_abbrev_adapted(
                                &ModuleBlockMetadataBlockNode {
                                    elements: &elements,
                                },
                                &metadata_adapter,
                            );
                        }
                        MetadataTag::LocalVar => {
                            let extra = self.metadata_extra_data::<MetadataLocalVar>(data);
                            metadata_block.write_abbrev_adapted(
                                &ModuleBlockMetadataBlockLocalVar {
                                    scope: extra.scope,
                                    name: extra.name,
                                    file: extra.file,
                                    line: extra.line,
                                    ty: extra.ty,
                                },
                                &metadata_adapter,
                            );
                        }
                        MetadataTag::Parameter => {
                            let extra = self.metadata_extra_data::<MetadataParameter>(data);
                            metadata_block.write_abbrev_adapted(
                                &ModuleBlockMetadataBlockParameter {
                                    scope: extra.scope,
                                    name: extra.name,
                                    file: extra.file,
                                    line: extra.line,
                                    ty: extra.ty,
                                    arg: extra.arg_no,
                                },
                                &metadata_adapter,
                            );
                        }
                        kind @ (MetadataTag::GlobalVar | MetadataTag::GlobalVarLocal) => {
                            let extra = self.metadata_extra_data::<MetadataGlobalVar>(data);
                            metadata_block.write_abbrev_adapted(
                                &ModuleBlockMetadataBlockGlobalVar {
                                    scope: extra.scope,
                                    name: extra.name,
                                    linkage_name: extra.linkage_name,
                                    file: extra.file,
                                    line: extra.line,
                                    ty: extra.ty,
                                    local: kind == MetadataTag::GlobalVarLocal,
                                },
                                &metadata_adapter,
                            );
                        }
                        MetadataTag::GlobalVarExpression => {
                            let extra =
                                self.metadata_extra_data::<MetadataGlobalVarExpression>(data);
                            metadata_block.write_abbrev_adapted(
                                &ModuleBlockMetadataBlockGlobalVarExpression {
                                    variable: extra.variable,
                                    expression: extra.expression,
                                },
                                &metadata_adapter,
                            );
                        }
                        // Written above, before the adapter borrows the builder:
                        // `typeOf` needs `&mut Builder`.
                        MetadataTag::Constant => unreachable!(),
                    }
                }

                let metadata_adapter = MetadataAdapter {
                    constant_adapter: ConstantAdapter {
                        builder: self,
                        globals: &globals,
                    },
                };

                // Write named metadata
                for (name, operands) in &self.metadata_named {
                    metadata_block.write_abbrev(&ModuleBlockMetadataBlockName {
                        name: name.slice(self).unwrap(),
                    });
                    let start = operands.index as usize;
                    let elements: Vec<Metadata> = self.metadata_extra
                        [start..start + operands.len as usize]
                        .iter()
                        .map(|&word| Metadata::from_bits(word))
                        .collect();
                    metadata_block.write_abbrev_adapted(
                        &ModuleBlockMetadataBlockNamedNode {
                            elements: &elements,
                        },
                        &metadata_adapter,
                    );
                }

                // Write global attached metadata
                {
                    for &global_index in &globals {
                        let global = global_index.ptr_const(self);
                        if let Some(dbg) = global.dbg.unwrap() {
                            if let GlobalKind::Function(f) = global.kind
                                && !f.ptr_const(self).instructions.is_empty()
                            {
                                continue;
                            }

                            metadata_block.write_abbrev_adapted(
                                &ModuleBlockMetadataBlockGlobalDeclAttachment {
                                    value: global_index.to_const(),
                                    kind: FixedMetadataKind::Dbg,
                                    metadata: dbg,
                                },
                                &metadata_adapter,
                            );
                        }
                    }
                }

                metadata_block.end();
            }

            // OPERAND_BUNDLE_TAGS_BLOCK
            {
                let mut operand_bundle_tags_block =
                    module_block.enter_sub_block::<ModuleBlockOperandBundleTagsBlock>(true);

                operand_bundle_tags_block.write_abbrev(
                    &ModuleBlockOperandBundleTagsBlockOperandBundleTag { tag: b"cold" },
                );

                operand_bundle_tags_block.end();
            }

            // Block info
            {
                use crate::bitcode_writer::Block;

                let mut block_info_block = module_block.enter_sub_block::<ir::BlockInfoBlock>(true);

                block_info_block.write_unabbrev(
                    ir::BlockInfoBlock::SET_BLOCK_ID,
                    &[ModuleBlockFunctionBlock::ID as u64],
                );
                for abbrev in ModuleBlockFunctionBlock::ABBREVS {
                    block_info_block.define_abbrev(abbrev);
                }

                block_info_block.write_unabbrev(
                    ir::BlockInfoBlock::SET_BLOCK_ID,
                    &[ModuleBlockFunctionBlockValueSymtabBlock::ID as u64],
                );
                for abbrev in ModuleBlockFunctionBlockValueSymtabBlock::ABBREVS {
                    block_info_block.define_abbrev(abbrev);
                }

                block_info_block.write_unabbrev(
                    ir::BlockInfoBlock::SET_BLOCK_ID,
                    &[ModuleBlockFunctionBlockMetadataBlock::ID as u64],
                );
                for abbrev in ModuleBlockFunctionBlockMetadataBlock::ABBREVS {
                    block_info_block.define_abbrev(abbrev);
                }

                block_info_block.write_unabbrev(
                    ir::BlockInfoBlock::SET_BLOCK_ID,
                    &[ModuleBlockFunctionBlockMetadataAttachmentBlock::ID as u64],
                );
                for abbrev in ModuleBlockFunctionBlockMetadataAttachmentBlock::ABBREVS {
                    block_info_block.define_abbrev(abbrev);
                }

                block_info_block.end();
            }

            // FUNCTION_BLOCKS
            {
                for func_index in 0..self.functions.len() {
                    let function_index = FunctionIndex(u32::try_from(func_index).unwrap());

                    // Skip the function if its global has been repurposed for something else.
                    match self.functions[func_index].global.ptr_const(self).kind {
                        GlobalKind::Function(f) => {
                            if f.0 as usize != func_index {
                                continue;
                            }
                        }
                        _ => continue,
                    }

                    if self.functions[func_index].instructions.is_empty() {
                        continue;
                    }

                    // Upstream iterates over copies of the `Function` structs
                    // (sharing their slices); a clone lets the loop call
                    // `typeOf`, which takes `&mut Builder`.
                    let func = self.functions[func_index].clone();

                    let mut function_block =
                        module_block.enter_sub_block::<ModuleBlockFunctionBlock>(false);

                    function_block.write_abbrev(&ModuleBlockFunctionBlockDeclareBlocks {
                        num_blocks: func.blocks.len(),
                    });

                    // Emit function level metadata block
                    if !func.strip && !func.debug_values.is_empty() {
                        let mut metadata_block =
                            function_block
                                .enter_sub_block::<ModuleBlockFunctionBlockMetadataBlock>(false);

                        for &value in &func.debug_values {
                            let ty = value.type_of(function_index, self);
                            let adapter = FunctionAdapter {
                                metadata_adapter: MetadataAdapter {
                                    constant_adapter: ConstantAdapter {
                                        builder: self,
                                        globals: &globals,
                                    },
                                },
                                func: &func,
                                instruction_index: FunctionInstructionIndex(0),
                            };
                            metadata_block.write_abbrev(
                                &ModuleBlockFunctionBlockMetadataBlockValue {
                                    ty,
                                    value: Value(adapter.get_value_index(value.to_value())),
                                },
                            );
                        }

                        metadata_block.end();
                    }

                    let mut has_location = false;

                    // Buffers reused by every instruction (upstream reads
                    // slices of `extra` and keeps the rest on the stack).
                    let mut forward_operands: Vec<Value> = Vec::new();
                    let mut forward_types: Vec<(Value, Type)> = Vec::new();
                    let mut trail_values: Vec<Value> = Vec::new();
                    let mut trail_blocks: Vec<FunctionBlockIndex> = Vec::new();

                    let mut block_incoming_len: u32 = 0;
                    for (instr_index, &FunctionInstruction { tag, data }) in
                        func.instructions.iter().enumerate()
                    {
                        let instruction_index =
                            FunctionInstructionIndex(u32::try_from(instr_index).unwrap());
                        record.clear();

                        // The operand types upstream computes with `typeOf`
                        // inside the switch below. `typeOf` takes
                        // `&mut Builder`, so they are computed before the
                        // adapter borrows the builder.
                        let operand_type = match tag {
                            FunctionInstructionTag::Alloca
                            | FunctionInstructionTag::AllocaInalloca => {
                                let extra = func.extra_data::<FunctionInstructionAlloca>(data);
                                extra.len.type_of(function_index, self)
                            }
                            FunctionInstructionTag::Indirectbr => {
                                let extra = func.extra_data::<FunctionInstructionIndirectBr>(data);
                                extra.addr.type_of(function_index, self)
                            }
                            FunctionInstructionTag::Switch => {
                                let extra = func.extra_data::<FunctionInstructionSwitch>(data);
                                extra.val.type_of(function_index, self)
                            }
                            FunctionInstructionTag::VaArg => {
                                let extra = func.extra_data::<FunctionInstructionVaArg>(data);
                                extra.list.type_of(function_index, self)
                            }
                            _ => Type::NONE,
                        };

                        // gleamx fix: the types of the operands LLVM 22 writes with
                        // `pushValueAndType` that are forward references, which
                        // upstream computes with `typeOf` inside the switch below
                        // (`pushValueAndType`, `writeFunctionRecord`,
                        // `writeCallRecord`), in the same order.
                        {
                            let adapter = FunctionAdapter {
                                metadata_adapter: MetadataAdapter {
                                    constant_adapter: ConstantAdapter {
                                        builder: self,
                                        globals: &globals,
                                    },
                                },
                                func: &func,
                                instruction_index,
                            };
                            value_and_type_operands(tag, data, &func, self, &mut forward_operands);
                            // A constant's id is below `firstInstr`, so it is
                            // never a forward reference; skipping it avoids a
                            // global lookup.
                            forward_operands.retain(|&value| {
                                !matches!(value.unwrap(), ValueUnwrapResult::Constant(_))
                                    && adapter.is_forward_reference(value)
                            });
                        }
                        forward_types.clear();
                        for &value in &forward_operands {
                            forward_types.push((value, value.type_of(function_index, self)));
                        }

                        let adapter = FunctionAdapter {
                            metadata_adapter: MetadataAdapter {
                                constant_adapter: ConstantAdapter {
                                    builder: self,
                                    globals: &globals,
                                },
                            },
                            func: &func,
                            instruction_index,
                        };

                        use FunctionInstructionTag as T;
                        match tag {
                            T::Arg => continue,
                            T::Block => {
                                block_incoming_len = data;
                                continue;
                            }
                            T::Unreachable => {
                                function_block.write_abbrev(&ModuleBlockFunctionBlockUnreachable {})
                            }
                            kind @ (T::Call | T::MusttailCall | T::NotailCall | T::TailCall) => {
                                let mut extra =
                                    func.extra_data_trail::<FunctionInstructionCall>(data);

                                if extra.data.info.has_op_bundle_cold {
                                    function_block.write_abbrev(
                                        &ModuleBlockFunctionBlockColdOperandBundle {},
                                    );
                                }

                                let call_conv = extra.data.info.call_conv;
                                extra.trail.next_into(
                                    extra.data.args_len,
                                    &func,
                                    &mut trail_values,
                                );
                                let args = &trail_values;
                                let (tail, must_tail, no_tail) = match kind {
                                    T::Call => (false, false, false),
                                    T::TailCall => (true, false, false),
                                    T::MusttailCall => (false, true, false),
                                    T::NotailCall => (false, false, true),
                                    _ => unreachable!(),
                                };
                                // gleamx fix: with the types of forward references (`writeCallRecord`).
                                write_call_record(
                                    &mut function_block,
                                    &mut record,
                                    &adapter,
                                    &forward_types,
                                    &ModuleBlockFunctionBlockCall {
                                        attributes: extra.data.attributes,
                                        call_type: ModuleBlockFunctionBlockCallCallType {
                                            tail,
                                            call_conv,
                                            reserved: 0,
                                            must_tail,
                                            explicit_type: true,
                                            no_tail,
                                        },
                                        type_id: extra.data.ty,
                                        callee: extra.data.callee,
                                        args,
                                    },
                                );
                            }
                            kind @ (T::CallFast
                            | T::MusttailCallFast
                            | T::NotailCallFast
                            | T::TailCallFast) => {
                                let mut extra =
                                    func.extra_data_trail::<FunctionInstructionCall>(data);

                                if extra.data.info.has_op_bundle_cold {
                                    function_block.write_abbrev(
                                        &ModuleBlockFunctionBlockColdOperandBundle {},
                                    );
                                }

                                let call_conv = extra.data.info.call_conv;
                                extra.trail.next_into(
                                    extra.data.args_len,
                                    &func,
                                    &mut trail_values,
                                );
                                let args = &trail_values;
                                let (tail, must_tail, no_tail) = match kind {
                                    T::CallFast => (false, false, false),
                                    T::TailCallFast => (true, false, false),
                                    T::MusttailCallFast => (false, true, false),
                                    T::NotailCallFast => (false, false, true),
                                    _ => unreachable!(),
                                };
                                // gleamx fix: with the types of forward references (`writeCallRecord`).
                                write_call_record(
                                    &mut function_block,
                                    &mut record,
                                    &adapter,
                                    &forward_types,
                                    &ModuleBlockFunctionBlockCallFast {
                                        attributes: extra.data.attributes,
                                        call_type: ModuleBlockFunctionBlockCallFastCallType {
                                            tail,
                                            call_conv,
                                            reserved: 0,
                                            must_tail,
                                            explicit_type: true,
                                            no_tail,
                                            fast: true,
                                        },
                                        fast_math: FastMath::FAST,
                                        type_id: extra.data.ty,
                                        callee: extra.data.callee,
                                        args,
                                    },
                                );
                            }
                            kind @ (T::Add
                            | T::And
                            | T::Fadd
                            | T::Fdiv
                            | T::Fmul
                            | T::Mul
                            | T::Frem
                            | T::Fsub
                            | T::Sdiv
                            | T::Sub
                            | T::Udiv
                            | T::Xor
                            | T::Shl
                            | T::Lshr
                            | T::Or
                            | T::Urem
                            | T::Srem
                            | T::Ashr) => {
                                let extra = func.extra_data::<FunctionInstructionBinary>(data);
                                // gleamx fix: with the types of forward references (`writeFunctionRecord`).
                                write_function_record(
                                    &mut function_block,
                                    &mut record,
                                    &adapter,
                                    &forward_types,
                                    &ModuleBlockFunctionBlockBinary {
                                        opcode: kind.to_binary_opcode(),
                                        lhs: adapter.get_offset_value_index(extra.lhs),
                                        rhs: adapter.get_offset_value_index(extra.rhs),
                                    },
                                    &[Some(extra.lhs), None, None],
                                );
                            }
                            kind @ (T::SdivExact | T::UdivExact | T::LshrExact | T::AshrExact) => {
                                let extra = func.extra_data::<FunctionInstructionBinary>(data);
                                // gleamx fix: with the types of forward references (`writeFunctionRecord`).
                                write_function_record(
                                    &mut function_block,
                                    &mut record,
                                    &adapter,
                                    &forward_types,
                                    &ModuleBlockFunctionBlockBinaryExact {
                                        opcode: kind.to_binary_opcode(),
                                        lhs: adapter.get_offset_value_index(extra.lhs),
                                        rhs: adapter.get_offset_value_index(extra.rhs),
                                    },
                                    &[Some(extra.lhs), None, None, None],
                                );
                            }
                            kind @ (T::AddNsw
                            | T::AddNuw
                            | T::AddNuwNsw
                            | T::MulNsw
                            | T::MulNuw
                            | T::MulNuwNsw
                            | T::SubNsw
                            | T::SubNuw
                            | T::SubNuwNsw
                            | T::ShlNsw
                            | T::ShlNuw
                            | T::ShlNuwNsw) => {
                                let extra = func.extra_data::<FunctionInstructionBinary>(data);
                                // gleamx fix: with the types of forward references (`writeFunctionRecord`).
                                write_function_record(
                                    &mut function_block,
                                    &mut record,
                                    &adapter,
                                    &forward_types,
                                    &ModuleBlockFunctionBlockBinaryNoWrap {
                                        opcode: kind.to_binary_opcode(),
                                        lhs: adapter.get_offset_value_index(extra.lhs),
                                        rhs: adapter.get_offset_value_index(extra.rhs),
                                        flags: match kind {
                                            T::AddNsw | T::MulNsw | T::SubNsw | T::ShlNsw => {
                                                ModuleBlockFunctionBlockBinaryNoWrapFlags {
                                                    no_unsigned_wrap: false,
                                                    no_signed_wrap: true,
                                                }
                                            }
                                            T::AddNuw | T::MulNuw | T::SubNuw | T::ShlNuw => {
                                                ModuleBlockFunctionBlockBinaryNoWrapFlags {
                                                    no_unsigned_wrap: true,
                                                    no_signed_wrap: false,
                                                }
                                            }
                                            T::AddNuwNsw
                                            | T::MulNuwNsw
                                            | T::SubNuwNsw
                                            | T::ShlNuwNsw => {
                                                ModuleBlockFunctionBlockBinaryNoWrapFlags {
                                                    no_unsigned_wrap: true,
                                                    no_signed_wrap: true,
                                                }
                                            }
                                            _ => unreachable!(),
                                        },
                                    },
                                    &[Some(extra.lhs), None, None, None],
                                );
                            }
                            kind @ (T::FaddFast
                            | T::FdivFast
                            | T::FmulFast
                            | T::FremFast
                            | T::FsubFast) => {
                                let extra = func.extra_data::<FunctionInstructionBinary>(data);
                                // gleamx fix: with the types of forward references (`writeFunctionRecord`).
                                write_function_record(
                                    &mut function_block,
                                    &mut record,
                                    &adapter,
                                    &forward_types,
                                    &ModuleBlockFunctionBlockBinaryFast {
                                        opcode: kind.to_binary_opcode(),
                                        lhs: adapter.get_offset_value_index(extra.lhs),
                                        rhs: adapter.get_offset_value_index(extra.rhs),
                                        fast_math: FastMath::FAST,
                                    },
                                    &[Some(extra.lhs), None, None, None],
                                );
                            }
                            kind @ (T::Alloca | T::AllocaInalloca) => {
                                let extra = func.extra_data::<FunctionInstructionAlloca>(data);
                                let alignment = extra.info.alignment.to_llvm();
                                function_block.write_abbrev(&ModuleBlockFunctionBlockAlloca {
                                    inst_type: extra.type_,
                                    len_type: operand_type,
                                    len_value: adapter.get_value_index(extra.len),
                                    flags: ModuleBlockFunctionBlockAllocaFlags {
                                        align_lower: alignment & 0x1f,
                                        inalloca: kind == T::AllocaInalloca,
                                        explicit_type: true,
                                        swift_error: false,
                                        // Upstream: `@truncate(alignment << 5)` on
                                        // the `u6` alignment, which keeps only
                                        // the low three (always zero) bits.
                                        align_upper: ((alignment << 5) & 0x3f) & 0x7,
                                    },
                                });
                            }
                            kind @ (T::Bitcast
                            | T::Inttoptr
                            | T::Ptrtoint
                            | T::Fptosi
                            | T::Fptoui
                            | T::Sitofp
                            | T::Uitofp
                            | T::Addrspacecast
                            | T::Fptrunc
                            | T::Trunc
                            | T::Fpext
                            | T::Sext
                            | T::Zext) => {
                                let extra = func.extra_data::<FunctionInstructionCast>(data);
                                // gleamx fix: with the types of forward references (`writeFunctionRecord`).
                                write_function_record(
                                    &mut function_block,
                                    &mut record,
                                    &adapter,
                                    &forward_types,
                                    &ModuleBlockFunctionBlockCast {
                                        val: adapter.get_offset_value_index(extra.val),
                                        type_index: extra.type_,
                                        opcode: kind.to_cast_opcode(),
                                    },
                                    &[Some(extra.val), None, None],
                                );
                            }
                            kind @ (T::TruncNuw | T::TruncNsw | T::TruncNuwNsw) => {
                                let extra = func.extra_data::<FunctionInstructionCast>(data);
                                // gleamx fix: with the types of forward references (`writeFunctionRecord`).
                                write_function_record(
                                    &mut function_block,
                                    &mut record,
                                    &adapter,
                                    &forward_types,
                                    &ModuleBlockFunctionBlockTruncNoWrap {
                                        val: adapter.get_offset_value_index(extra.val),
                                        type_index: extra.type_,
                                        flags: ModuleBlockFunctionBlockTruncNoWrapFlags {
                                            no_unsigned_wrap: kind == T::TruncNuw
                                                || kind == T::TruncNuwNsw,
                                            no_signed_wrap: kind == T::TruncNsw
                                                || kind == T::TruncNuwNsw,
                                        },
                                    },
                                    &[Some(extra.val), None, None, None],
                                );
                            }
                            kind @ (T::FcmpFalse
                            | T::FcmpOeq
                            | T::FcmpOge
                            | T::FcmpOgt
                            | T::FcmpOle
                            | T::FcmpOlt
                            | T::FcmpOne
                            | T::FcmpOrd
                            | T::FcmpTrue
                            | T::FcmpUeq
                            | T::FcmpUge
                            | T::FcmpUgt
                            | T::FcmpUle
                            | T::FcmpUlt
                            | T::FcmpUne
                            | T::FcmpUno
                            | T::IcmpEq
                            | T::IcmpNe
                            | T::IcmpSge
                            | T::IcmpSgt
                            | T::IcmpSle
                            | T::IcmpSlt
                            | T::IcmpUge
                            | T::IcmpUgt
                            | T::IcmpUle
                            | T::IcmpUlt) => {
                                let extra = func.extra_data::<FunctionInstructionBinary>(data);
                                // gleamx fix: with the types of forward references (`writeFunctionRecord`).
                                write_function_record(
                                    &mut function_block,
                                    &mut record,
                                    &adapter,
                                    &forward_types,
                                    &ModuleBlockFunctionBlockCmp {
                                        lhs: adapter.get_offset_value_index(extra.lhs),
                                        rhs: adapter.get_offset_value_index(extra.rhs),
                                        pred: kind.to_cmp_predicate(),
                                    },
                                    &[Some(extra.lhs), None, None],
                                );
                            }
                            kind @ (T::FcmpFastFalse
                            | T::FcmpFastOeq
                            | T::FcmpFastOge
                            | T::FcmpFastOgt
                            | T::FcmpFastOle
                            | T::FcmpFastOlt
                            | T::FcmpFastOne
                            | T::FcmpFastOrd
                            | T::FcmpFastTrue
                            | T::FcmpFastUeq
                            | T::FcmpFastUge
                            | T::FcmpFastUgt
                            | T::FcmpFastUle
                            | T::FcmpFastUlt
                            | T::FcmpFastUne
                            | T::FcmpFastUno) => {
                                let extra = func.extra_data::<FunctionInstructionBinary>(data);
                                // gleamx fix: with the types of forward references (`writeFunctionRecord`).
                                write_function_record(
                                    &mut function_block,
                                    &mut record,
                                    &adapter,
                                    &forward_types,
                                    &ModuleBlockFunctionBlockCmpFast {
                                        lhs: adapter.get_offset_value_index(extra.lhs),
                                        rhs: adapter.get_offset_value_index(extra.rhs),
                                        pred: kind.to_cmp_predicate(),
                                        fast_math: FastMath::FAST,
                                    },
                                    &[Some(extra.lhs), None, None, None],
                                );
                            }
                            // gleamx fix: FUNC_CODE_INST_FREEZE, `[opty, opval]`: LLVM 22's
                            // pushValueAndType, the relative operand id and, for a forward
                            // reference only, its type.
                            T::Freeze => {
                                push_value_and_type(
                                    &function_block,
                                    &mut record,
                                    &adapter,
                                    &forward_types,
                                    Value(data),
                                );
                                function_block.write_unabbrev(
                                    ir::ModuleBlockFunctionBlockCode::InstFreeze as u32,
                                    &record,
                                );
                            }
                            // gleamx fix: with the types of forward references (`writeFunctionRecord`).
                            T::Fneg => write_function_record(
                                &mut function_block,
                                &mut record,
                                &adapter,
                                &forward_types,
                                &ModuleBlockFunctionBlockFNeg {
                                    val: adapter.get_offset_value_index(Value(data)),
                                },
                                &[Some(Value(data)), None],
                            ),
                            T::FnegFast => {
                                // gleamx fix: with the types of forward references (`writeFunctionRecord`).
                                write_function_record(
                                    &mut function_block,
                                    &mut record,
                                    &adapter,
                                    &forward_types,
                                    &ModuleBlockFunctionBlockFNegFast {
                                        val: adapter.get_offset_value_index(Value(data)),
                                        fast_math: FastMath::FAST,
                                    },
                                    &[Some(Value(data)), None, None],
                                )
                            }
                            T::Extractvalue => {
                                let mut extra =
                                    func.extra_data_trail::<FunctionInstructionExtractValue>(data);
                                let indices =
                                    extra.trail.next::<u32>(extra.data.indices_len, &func);
                                // gleamx fix: `[val, indices...]`, the aggregate written with
                                // LLVM 22's `pushValueAndType`, so a forward reference has its
                                // type.
                                if adapter.is_forward_reference(extra.data.val) {
                                    push_value_and_type(
                                        &function_block,
                                        &mut record,
                                        &adapter,
                                        &forward_types,
                                        extra.data.val,
                                    );
                                    record.extend(indices.iter().map(|&index| index as u64));
                                    function_block.write_unabbrev(
                                        ir::ModuleBlockFunctionBlockCode::InstExtractval as u32,
                                        &record,
                                    );
                                } else {
                                    function_block.write_abbrev(
                                        &ModuleBlockFunctionBlockExtractValue {
                                            val: adapter.get_offset_value_index(extra.data.val),
                                            indices: &indices,
                                        },
                                    );
                                }
                            }
                            T::Extractelement => {
                                let extra =
                                    func.extra_data::<FunctionInstructionExtractElement>(data);
                                // gleamx fix: with the types of forward references (`writeFunctionRecord`).
                                write_function_record(
                                    &mut function_block,
                                    &mut record,
                                    &adapter,
                                    &forward_types,
                                    &ModuleBlockFunctionBlockExtractElement {
                                        val: adapter.get_offset_value_index(extra.val),
                                        index: adapter.get_offset_value_index(extra.index),
                                    },
                                    &[Some(extra.val), Some(extra.index)],
                                );
                            }
                            T::Indirectbr => {
                                let mut extra = func
                                    .extra_data_trail::<FunctionInstructionIndirectBr>(
                                        func.instructions[instr_index].data,
                                    );
                                let targets = extra
                                    .trail
                                    .next::<FunctionBlockIndex>(extra.data.targets_len, &func);
                                function_block.write_abbrev_adapted(
                                    &ModuleBlockFunctionBlockIndirectBr {
                                        ty: operand_type,
                                        addr: extra.data.addr,
                                        targets: &targets,
                                    },
                                    &adapter,
                                );
                            }
                            T::Insertelement => {
                                let extra =
                                    func.extra_data::<FunctionInstructionInsertElement>(data);
                                // gleamx fix: with the types of forward references (`writeFunctionRecord`).
                                write_function_record(
                                    &mut function_block,
                                    &mut record,
                                    &adapter,
                                    &forward_types,
                                    &ModuleBlockFunctionBlockInsertElement {
                                        val: adapter.get_offset_value_index(extra.val),
                                        elem: adapter.get_offset_value_index(extra.elem),
                                        index: adapter.get_offset_value_index(extra.index),
                                    },
                                    &[Some(extra.val), None, Some(extra.index)],
                                );
                            }
                            T::Insertvalue => {
                                let mut extra = func
                                    .extra_data_trail::<FunctionInstructionInsertValue>(
                                        func.instructions[instr_index].data,
                                    );
                                let indices =
                                    extra.trail.next::<u32>(extra.data.indices_len, &func);
                                // gleamx fix: `[val, elem, indices...]`, both values written
                                // with LLVM 22's `pushValueAndType`, so a forward reference has
                                // its type.
                                if adapter.is_forward_reference(extra.data.val)
                                    || adapter.is_forward_reference(extra.data.elem)
                                {
                                    push_value_and_type(
                                        &function_block,
                                        &mut record,
                                        &adapter,
                                        &forward_types,
                                        extra.data.val,
                                    );
                                    push_value_and_type(
                                        &function_block,
                                        &mut record,
                                        &adapter,
                                        &forward_types,
                                        extra.data.elem,
                                    );
                                    record.extend(indices.iter().map(|&index| index as u64));
                                    function_block.write_unabbrev(
                                        ir::ModuleBlockFunctionBlockCode::InstInsertval as u32,
                                        &record,
                                    );
                                } else {
                                    function_block.write_abbrev(
                                        &ModuleBlockFunctionBlockInsertValue {
                                            val: adapter.get_offset_value_index(extra.data.val),
                                            elem: adapter.get_offset_value_index(extra.data.elem),
                                            indices: &indices,
                                        },
                                    );
                                }
                            }
                            T::Select => {
                                let extra = func.extra_data::<FunctionInstructionSelect>(data);
                                // gleamx fix: with the types of forward references (`writeFunctionRecord`).
                                write_function_record(
                                    &mut function_block,
                                    &mut record,
                                    &adapter,
                                    &forward_types,
                                    &ModuleBlockFunctionBlockSelect {
                                        lhs: adapter.get_offset_value_index(extra.lhs),
                                        rhs: adapter.get_offset_value_index(extra.rhs),
                                        cond: adapter.get_offset_value_index(extra.cond),
                                    },
                                    &[Some(extra.lhs), None, Some(extra.cond)],
                                );
                            }
                            T::SelectFast => {
                                let extra = func.extra_data::<FunctionInstructionSelect>(data);
                                // gleamx fix: with the types of forward references (`writeFunctionRecord`).
                                write_function_record(
                                    &mut function_block,
                                    &mut record,
                                    &adapter,
                                    &forward_types,
                                    &ModuleBlockFunctionBlockSelectFast {
                                        lhs: adapter.get_offset_value_index(extra.lhs),
                                        rhs: adapter.get_offset_value_index(extra.rhs),
                                        cond: adapter.get_offset_value_index(extra.cond),
                                        fast_math: FastMath::FAST,
                                    },
                                    &[Some(extra.lhs), None, Some(extra.cond), None],
                                );
                            }
                            T::Shufflevector => {
                                let extra =
                                    func.extra_data::<FunctionInstructionShuffleVector>(data);
                                // gleamx fix: with the types of forward references (`writeFunctionRecord`).
                                write_function_record(
                                    &mut function_block,
                                    &mut record,
                                    &adapter,
                                    &forward_types,
                                    &ModuleBlockFunctionBlockShuffleVector {
                                        lhs: adapter.get_offset_value_index(extra.lhs),
                                        rhs: adapter.get_offset_value_index(extra.rhs),
                                        mask: adapter.get_offset_value_index(extra.mask),
                                    },
                                    &[Some(extra.lhs), None, None],
                                );
                            }
                            kind @ (T::Getelementptr | T::GetelementptrInbounds) => {
                                let mut extra =
                                    func.extra_data_trail::<FunctionInstructionGetElementPtr>(data);
                                extra.trail.next_into(
                                    extra.data.indices_len,
                                    &func,
                                    &mut trail_values,
                                );
                                let indices = &trail_values;
                                // gleamx fix: `[flags, ty, base, indices...]`, the base and
                                // every index written with LLVM 22's `pushValueAndType`, so a
                                // forward reference has its type.
                                if adapter.is_forward_reference(extra.data.base)
                                    || adapter.has_forward_reference(indices)
                                {
                                    record.push((kind == T::GetelementptrInbounds) as u64);
                                    // gleamx fix: the bitcode id (`typeBitcodeIds`).
                                    record
                                        .push(function_block.bitcode.id(extra.data.type_).0 as u64);
                                    push_value_and_type(
                                        &function_block,
                                        &mut record,
                                        &adapter,
                                        &forward_types,
                                        extra.data.base,
                                    );
                                    for &index in indices {
                                        push_value_and_type(
                                            &function_block,
                                            &mut record,
                                            &adapter,
                                            &forward_types,
                                            index,
                                        );
                                    }
                                    function_block.write_unabbrev(
                                        ir::ModuleBlockFunctionBlockCode::InstGep as u32,
                                        &record,
                                    );
                                } else {
                                    function_block.write_abbrev_adapted(
                                        &ModuleBlockFunctionBlockGetElementPtr {
                                            is_inbounds: kind == T::GetelementptrInbounds,
                                            type_index: extra.data.type_,
                                            base: extra.data.base,
                                            indices,
                                        },
                                        &adapter,
                                    );
                                }
                            }
                            T::Load => {
                                let extra = func.extra_data::<FunctionInstructionLoad>(data);
                                // gleamx fix: with the types of forward references (`writeFunctionRecord`).
                                write_function_record(
                                    &mut function_block,
                                    &mut record,
                                    &adapter,
                                    &forward_types,
                                    &ModuleBlockFunctionBlockLoad {
                                        ptr: adapter.get_offset_value_index(extra.ptr),
                                        ty: extra.type_,
                                        alignment: extra.info.alignment.to_llvm(),
                                        is_volatile: extra.info.access_kind
                                            == MemoryAccessKind::Volatile,
                                    },
                                    &[Some(extra.ptr), None, None, None],
                                );
                            }
                            T::LoadAtomic => {
                                let extra = func.extra_data::<FunctionInstructionLoad>(data);
                                // gleamx fix: with the types of forward references (`writeFunctionRecord`).
                                write_function_record(
                                    &mut function_block,
                                    &mut record,
                                    &adapter,
                                    &forward_types,
                                    &ModuleBlockFunctionBlockLoadAtomic {
                                        ptr: adapter.get_offset_value_index(extra.ptr),
                                        ty: extra.type_,
                                        alignment: extra.info.alignment.to_llvm(),
                                        is_volatile: extra.info.access_kind
                                            == MemoryAccessKind::Volatile,
                                        success_ordering: extra.info.success_ordering,
                                        sync_scope: extra.info.sync_scope,
                                    },
                                    &[Some(extra.ptr), None, None, None, None, None],
                                );
                            }
                            T::Store => {
                                let extra = func.extra_data::<FunctionInstructionStore>(data);
                                // gleamx fix: with the types of forward references (`writeFunctionRecord`).
                                write_function_record(
                                    &mut function_block,
                                    &mut record,
                                    &adapter,
                                    &forward_types,
                                    &ModuleBlockFunctionBlockStore {
                                        ptr: adapter.get_offset_value_index(extra.ptr),
                                        val: adapter.get_offset_value_index(extra.val),
                                        alignment: extra.info.alignment.to_llvm(),
                                        is_volatile: extra.info.access_kind
                                            == MemoryAccessKind::Volatile,
                                    },
                                    &[Some(extra.ptr), Some(extra.val), None, None],
                                );
                            }
                            T::StoreAtomic => {
                                let extra = func.extra_data::<FunctionInstructionStore>(data);
                                // gleamx fix: with the types of forward references (`writeFunctionRecord`).
                                write_function_record(
                                    &mut function_block,
                                    &mut record,
                                    &adapter,
                                    &forward_types,
                                    &ModuleBlockFunctionBlockStoreAtomic {
                                        ptr: adapter.get_offset_value_index(extra.ptr),
                                        val: adapter.get_offset_value_index(extra.val),
                                        alignment: extra.info.alignment.to_llvm(),
                                        is_volatile: extra.info.access_kind
                                            == MemoryAccessKind::Volatile,
                                        success_ordering: extra.info.success_ordering,
                                        sync_scope: extra.info.sync_scope,
                                    },
                                    &[Some(extra.ptr), Some(extra.val), None, None, None, None],
                                );
                            }
                            T::Br => {
                                function_block.write_abbrev(
                                    &ModuleBlockFunctionBlockBrUnconditional { block: data },
                                );
                            }
                            T::BrCond => {
                                let extra = func.extra_data::<FunctionInstructionBrCond>(data);
                                function_block.write_abbrev(
                                    &ModuleBlockFunctionBlockBrConditional {
                                        then_block: extra.then.0,
                                        else_block: extra.else_.0,
                                        condition: adapter.get_offset_value_index(extra.cond),
                                    },
                                );
                            }
                            T::Switch => {
                                let mut extra =
                                    func.extra_data_trail::<FunctionInstructionSwitch>(data);

                                record.reserve(3 + extra.data.cases_len as usize * 2);

                                // Conditional type
                                // gleamx fix: the bitcode id (`typeBitcodeIds`).
                                record.push(function_block.bitcode.id(operand_type).0 as u64);

                                // Conditional
                                record.push(adapter.get_offset_value_index(extra.data.val) as u64);

                                // Default block
                                record.push(extra.data.default.0 as u64);

                                let vals =
                                    extra.trail.next::<Constant>(extra.data.cases_len, &func);
                                let blocks = extra
                                    .trail
                                    .next::<FunctionBlockIndex>(extra.data.cases_len, &func);
                                for (&val, &block) in vals.iter().zip(&blocks) {
                                    record.push(
                                        adapter
                                            .metadata_adapter
                                            .constant_adapter
                                            .get_constant_index(val)
                                            as u64,
                                    );
                                    record.push(block.0 as u64);
                                }

                                function_block.write_unabbrev(12, &record);
                            }
                            T::VaArg => {
                                let extra = func.extra_data::<FunctionInstructionVaArg>(data);
                                function_block.write_abbrev(&ModuleBlockFunctionBlockVaArg {
                                    list_type: operand_type,
                                    list: adapter.get_offset_value_index(extra.list),
                                    type_: extra.type_,
                                });
                            }
                            kind @ (T::Phi | T::PhiFast) => {
                                let mut extra =
                                    func.extra_data_trail::<FunctionInstructionPhi>(data);
                                extra
                                    .trail
                                    .next_into(block_incoming_len, &func, &mut trail_values);
                                extra
                                    .trail
                                    .next_into(block_incoming_len, &func, &mut trail_blocks);
                                let (vals, blocks) = (&trail_values, &trail_blocks);

                                record.reserve(
                                    1 + block_incoming_len as usize * 2
                                        + (kind == T::PhiFast) as usize,
                                );

                                // gleamx fix: the bitcode id (`typeBitcodeIds`).
                                record.push(function_block.bitcode.id(extra.data.type_).0 as u64);

                                for (&val, &block) in vals.iter().zip(blocks) {
                                    let offset_value = adapter.get_offset_value_signed_index(val);
                                    let abs_value = offset_value.unsigned_abs();
                                    // zig: reference/Builder.zig:17779 toBitcode (Roc addition)
                                    // A phi naming itself has offset zero, which sign rotation encodes
                                    // as 0: the encoding 1 means the most negative value.
                                    let signed_vbr = if offset_value >= 0 {
                                        abs_value << 1
                                    } else {
                                        (abs_value << 1) | 1
                                    };
                                    record.push(signed_vbr as u64);
                                    record.push(block.0 as u64);
                                }

                                // gleamx fix: `phi fast` carries every fast-math flag,
                                // not none.
                                if kind == T::PhiFast {
                                    record.push(FastMath::FAST.to_bits() as u64);
                                }

                                function_block.write_unabbrev(16, &record);
                            }
                            // gleamx fix: with the types of forward references (`writeFunctionRecord`).
                            T::Ret => write_function_record(
                                &mut function_block,
                                &mut record,
                                &adapter,
                                &forward_types,
                                &ModuleBlockFunctionBlockRet {
                                    val: adapter.get_offset_value_index(Value(data)),
                                },
                                &[Some(Value(data))],
                            ),
                            T::RetVoid => {
                                function_block.write_abbrev(&ModuleBlockFunctionBlockRetVoid {})
                            }
                            T::Atomicrmw => {
                                let extra = func.extra_data::<FunctionInstructionAtomicRmw>(data);
                                // gleamx fix: with the types of forward references (`writeFunctionRecord`).
                                write_function_record(
                                    &mut function_block,
                                    &mut record,
                                    &adapter,
                                    &forward_types,
                                    &ModuleBlockFunctionBlockAtomicRmw {
                                        ptr: adapter.get_offset_value_index(extra.ptr),
                                        val: adapter.get_offset_value_index(extra.val),
                                        operation: extra.info.atomic_rmw_operation,
                                        is_volatile: extra.info.access_kind
                                            == MemoryAccessKind::Volatile,
                                        success_ordering: extra.info.success_ordering,
                                        sync_scope: extra.info.sync_scope,
                                        alignment: extra.info.alignment.to_llvm(),
                                    },
                                    &[
                                        Some(extra.ptr),
                                        Some(extra.val),
                                        None,
                                        None,
                                        None,
                                        None,
                                        None,
                                    ],
                                );
                            }
                            kind @ (T::Cmpxchg | T::CmpxchgWeak) => {
                                let extra = func.extra_data::<FunctionInstructionCmpXchg>(data);

                                // gleamx fix: with the types of forward references (`writeFunctionRecord`).
                                write_function_record(
                                    &mut function_block,
                                    &mut record,
                                    &adapter,
                                    &forward_types,
                                    &ModuleBlockFunctionBlockCmpXchg {
                                        ptr: adapter.get_offset_value_index(extra.ptr),
                                        cmp: adapter.get_offset_value_index(extra.cmp),
                                        new: adapter.get_offset_value_index(extra.new),
                                        is_volatile: extra.info.access_kind
                                            == MemoryAccessKind::Volatile,
                                        success_ordering: extra.info.success_ordering,
                                        sync_scope: extra.info.sync_scope,
                                        failure_ordering: extra.info.failure_ordering,
                                        is_weak: kind == T::CmpxchgWeak,
                                        alignment: extra.info.alignment.to_llvm(),
                                    },
                                    &[
                                        Some(extra.ptr),
                                        Some(extra.cmp),
                                        None,
                                        None,
                                        None,
                                        None,
                                        None,
                                        None,
                                        None,
                                    ],
                                );
                            }
                            T::Fence => {
                                let info = MemoryAccessInfo::from_bits(data);
                                function_block.write_abbrev(&ModuleBlockFunctionBlockFence {
                                    ordering: info.success_ordering,
                                    sync_scope: info.sync_scope,
                                });
                            }
                        }

                        if !func.strip {
                            if let Some(&debug_location) =
                                func.debug_locations.get(&adapter.instruction_index)
                            {
                                match debug_location {
                                    DebugLocation::NoLocation => has_location = false,
                                    DebugLocation::Location(location) => {
                                        function_block.write_abbrev_adapted(
                                            &ModuleBlockFunctionBlockDebugLoc {
                                                line: location.line,
                                                column: location.column,
                                                scope: location.scope,
                                                inlined_at: location.inlined_at,
                                            },
                                            &adapter.metadata_adapter,
                                        );
                                        has_location = true;
                                    }
                                }
                            } else if has_location {
                                function_block
                                    .write_abbrev(&ModuleBlockFunctionBlockDebugLocAgain {});
                            }
                        }
                    }

                    let metadata_adapter = MetadataAdapter {
                        constant_adapter: ConstantAdapter {
                            builder: self,
                            globals: &globals,
                        },
                    };

                    // VALUE_SYMTAB
                    if !func.strip {
                        let mut value_symtab_block =
                            function_block
                                .enter_sub_block::<ModuleBlockFunctionBlockValueSymtabBlock>(false);

                        for (block_index, block) in func.blocks.iter().enumerate() {
                            let name = block.instruction.name(&func);

                            if name == String::NONE || name == String::EMPTY {
                                continue;
                            }

                            // gleamx fix: an unnamed block has a numbered name and no
                            // entry.
                            let Some(string) = name.slice(self) else {
                                continue;
                            };
                            value_symtab_block.write_abbrev(
                                &ModuleBlockFunctionBlockValueSymtabBlockBlockEntry {
                                    value_id: u32::try_from(block_index).unwrap(),
                                    string,
                                },
                            );
                        }

                        // gleamx fix: VST_ENTRY records name the arguments and
                        // instructions, which LLVM otherwise reads as unnamed. Their value
                        // IDs are absolute: the module-level values come first.
                        let adapter = FunctionAdapter {
                            metadata_adapter,
                            func: &func,
                            instruction_index: FunctionInstructionIndex(0),
                        };
                        for (instruction_index, instruction) in func.instructions.iter().enumerate()
                        {
                            if instruction.tag == FunctionInstructionTag::Block {
                                continue;
                            }
                            let instruction =
                                FunctionInstructionIndex(u32::try_from(instruction_index).unwrap());
                            let name = instruction.name(&func);
                            if name == String::NONE || name == String::EMPTY {
                                continue;
                            }
                            let Some(string) = name.slice(self) else {
                                continue;
                            };
                            value_symtab_block.write_abbrev(
                                &ModuleBlockFunctionBlockValueSymtabBlockEntry {
                                    value_id: adapter.get_value_index(instruction.to_value()),
                                    string,
                                },
                            );
                        }

                        value_symtab_block.end();
                    }

                    // METADATA_ATTACHMENT_BLOCK
                    {
                        let mut metadata_attach_block =
                            function_block
                                .enter_sub_block::<ModuleBlockFunctionBlockMetadataAttachmentBlock>(
                                    false,
                                );

                        if let Some(dbg) = func.global.ptr_const(self).dbg.unwrap() {
                            metadata_attach_block.write_abbrev_adapted(
                                &ModuleBlockFunctionBlockMetadataAttachmentBlockAttachmentGlobalSingle {
                                    kind: FixedMetadataKind::Dbg,
                                    metadata: dbg,
                                },
                                &metadata_adapter,
                            );
                        }

                        let mut instr_index: u32 = 0;
                        for &FunctionInstruction {
                            tag: instr_tag,
                            data,
                        } in &func.instructions
                        {
                            match instr_tag {
                                FunctionInstructionTag::Arg | FunctionInstructionTag::Block => {} // not an actual instruction
                                FunctionInstructionTag::BrCond | FunctionInstructionTag::Switch => {
                                    let weights = match instr_tag {
                                        FunctionInstructionTag::BrCond => {
                                            func.extra_data::<FunctionInstructionBrCond>(data)
                                                .weights
                                        }
                                        FunctionInstructionTag::Switch => {
                                            func.extra_data::<FunctionInstructionSwitch>(data)
                                                .weights
                                        }
                                        _ => unreachable!(),
                                    };
                                    match weights {
                                        FunctionInstructionBrCondWeights::NONE => {}
                                        FunctionInstructionBrCondWeights::UNPREDICTABLE => {
                                            metadata_attach_block.write_abbrev_adapted(
                                                &ModuleBlockFunctionBlockMetadataAttachmentBlockAttachmentInstructionSingle {
                                                    inst: instr_index,
                                                    kind: FixedMetadataKind::Unpredictable,
                                                    metadata: Metadata::EMPTY_TUPLE,
                                                },
                                                &metadata_adapter,
                                            )
                                        }
                                        _ => metadata_attach_block.write_abbrev_adapted(
                                            &ModuleBlockFunctionBlockMetadataAttachmentBlockAttachmentInstructionSingle {
                                                inst: instr_index,
                                                kind: FixedMetadataKind::Prof,
                                                metadata: weights.to_metadata(),
                                            },
                                            &metadata_adapter,
                                        ),
                                    }
                                    instr_index += 1;
                                }
                                _ => {
                                    instr_index += 1;
                                }
                            }
                        }

                        metadata_attach_block.end();
                    }

                    function_block.end();
                }
            }

            module_block.end();
        }

        // STRTAB_BLOCK
        {
            let mut strtab_block = bitcode.enter_top_block::<StrtabBlock>();

            strtab_block.write_abbrev(&StrtabBlockBlob {
                blob: &self.strtab_string_bytes,
            });

            strtab_block.end();
        }

        bitcode.to_owned_slice()
    }
}

/// A differential check against Zig: loads builder states dumped by a Zig
/// harness (each `<case>.dump` next to the `<case>.ll` and `<case>.bc` that
/// the reference builder's `print` and `toBitcode` wrote for it, see
/// `tests/golden_bitcode/harness/run.sh`), runs `print` and `to_bitcode` on
/// them and compares. This checks both outputs on every oracle case (the
/// text against `tests/golden/<case>.ll`), plus the harness's extra cases.
#[cfg(test)]
mod reference_dump {
    use super::*;

    use std::collections::HashMap;

    use crate::intern::InternMap;

    pub(super) const PRODUCER: Producer<'static> = Producer {
        name: b"gleam-llvm-ir-oracle",
        version: SemanticVersion {
            major: 1,
            minor: 0,
            patch: 0,
        },
    };

    struct DumpFunction {
        header: Vec<u64>,
        lines: HashMap<std::string::String, Vec<u64>>,
    }

    fn parse(text: &str) -> (HashMap<std::string::String, Vec<u64>>, Vec<DumpFunction>) {
        let mut lines = HashMap::new();
        let mut functions: Vec<DumpFunction> = Vec::new();
        for line in text.lines() {
            let mut parts = line.split(' ');
            let name = parts.next().unwrap().to_owned();
            let values: Vec<u64> = parts.map(|v| v.parse().unwrap()).collect();
            if name == "function" {
                functions.push(DumpFunction {
                    header: values,
                    lines: HashMap::new(),
                });
            } else if let Some(function) = functions.last_mut() {
                assert!(function.lines.insert(name, values).is_none());
            } else {
                assert!(lines.insert(name, values).is_none());
            }
        }
        (lines, functions)
    }

    fn table(indices: &[u64], bytes: &[u64]) -> Vec<Vec<u8>> {
        indices
            .windows(2)
            .map(|w| {
                bytes[w[0] as usize..w[1] as usize]
                    .iter()
                    .map(|&b| b as u8)
                    .collect()
            })
            .collect()
    }

    fn u32s(values: &[u64]) -> Vec<u32> {
        values.iter().map(|&v| u32::try_from(v).unwrap()).collect()
    }

    fn intern_map(count: u64) -> InternMap {
        let mut map = InternMap::new();
        for _ in 0..count {
            map.add_one_unindexed_assume_capacity();
        }
        map
    }

    /// Rebuilds the builder: strings, strtab strings and types are replayed
    /// through the builder API (so the interning maps stay consistent for the
    /// `typeOf` calls `toBitcode` makes); everything else is copied.
    pub(super) fn load(text: &str) -> Builder {
        let (d, functions) = parse(text);
        let get = |name: &str| d.get(name).unwrap_or_else(|| panic!("missing {name}"));
        let one = |name: &str| get(name)[0];

        let strings = table(get("string_indices"), get("string_bytes"));
        let source_filename = String(one("source_filename") as u32);
        let name = match source_filename.to_index() {
            Some(index) => strings[index].clone(),
            None => Vec::new(),
        };
        let target = Target::x86_64_linux_gnu();
        let mut b = Builder::init(Options {
            strip: one("strip") != 0,
            name: &name,
            dwarf_source_language: one("dwarf_source_language") as u16,
            ..Options::new(&target)
        });

        // Cases built for other targets intern a different triple and data
        // layout first, so the string table is rebuilt from scratch (as `init`
        // starts it).
        b.string_map = InternMap::new();
        b.string_indices = vec![0];
        b.string_bytes = Vec::new();
        for (index, bytes) in strings.iter().enumerate() {
            let string = b.string(bytes);
            assert_eq!(string.to_index(), Some(index), "string {index}");
        }
        b.source_filename = source_filename;
        b.target_triple = String(one("target_triple") as u32);
        b.data_layout.string_repr = String(one("data_layout") as u32);
        let strtab = table(get("strtab_string_indices"), get("strtab_string_bytes"));
        for (index, bytes) in strtab.iter().enumerate() {
            let string = b.strtab_string(bytes);
            assert_eq!(string.to_index(), Some(index), "strtab string {index}");
        }

        let type_items: Vec<TypeItem> = get("type_items")
            .iter()
            .map(|&v| TypeItem::from_bits(v as u32))
            .collect();
        let type_extra = u32s(get("type_extra"));
        let mut bodies = Vec::new();
        for (index, item) in type_items.iter().enumerate().skip(b.type_items.len()) {
            let extra = type_extra.get(item.data as usize..).unwrap_or(&[]);
            let ty = match item.tag {
                TypeTag::Integer => b.int_type(item.data),
                TypeTag::Pointer => b.ptr_type(AddrSpace(item.data)),
                TypeTag::Vector | TypeTag::ScalableVector => b.vector_type(
                    match item.tag {
                        TypeTag::Vector => TypeVectorKind::Normal,
                        _ => TypeVectorKind::Scalable,
                    },
                    extra[0],
                    Type(extra[1]),
                ),
                TypeTag::SmallArray => b.array_type(extra[0] as u64, Type(extra[1])),
                TypeTag::Array => {
                    b.array_type((extra[1] as u64) << 32 | extra[0] as u64, Type(extra[2]))
                }
                TypeTag::Structure | TypeTag::PackedStructure => {
                    let fields: Vec<Type> = extra[1..1 + extra[0] as usize]
                        .iter()
                        .map(|&t| Type(t))
                        .collect();
                    b.struct_type(
                        match item.tag {
                            TypeTag::Structure => TypeStructureKind::Normal,
                            _ => TypeStructureKind::Packed,
                        },
                        &fields,
                    )
                }
                TypeTag::Function | TypeTag::VarargFunction => {
                    let params: Vec<Type> = extra[2..2 + extra[1] as usize]
                        .iter()
                        .map(|&t| Type(t))
                        .collect();
                    b.fn_type(
                        Type(extra[0]),
                        &params,
                        match item.tag {
                            TypeTag::Function => TypeFunctionKind::Normal,
                            _ => TypeFunctionKind::Vararg,
                        },
                    )
                }
                TypeTag::NamedStructure => {
                    // gleamx fix: an unnamed identified struct has a numbered id,
                    // which replaying `opaqueType(.empty)` in order reproduces.
                    let id = String(extra[0]);
                    let ty = b.opaque_type(if id.is_anon() { String::EMPTY } else { id });
                    assert_eq!(
                        b.type_extra_data::<TypeNamedStructure>(b.type_items[ty.0 as usize].data)
                            .id,
                        id
                    );
                    if extra[1] != Type::NONE.0 {
                        bodies.push((ty, Type(extra[1])));
                    }
                    ty
                }
                TypeTag::Simple | TypeTag::Target => panic!("cannot replay {:?}", item.tag),
            };
            assert_eq!(ty, Type(index as u32), "type {index}");
        }
        for (named, body) in bodies {
            b.named_type_set_body(named, body);
        }
        assert_eq!(b.type_items, type_items);
        assert_eq!(b.type_extra, type_extra);

        b.module_asm = get("module_asm").iter().map(|&v| v as u8).collect();

        b.attributes = get("attributes")
            .chunks(2)
            .map(|kv| {
                (
                    AttributeStorage {
                        kind: AttributeKind(kv[0] as u32),
                        value: kv[1] as u32,
                    },
                    (),
                )
            })
            .collect();
        b.attributes_indices = u32s(get("attributes_indices"));
        b.attributes_extra = u32s(get("attributes_extra"));
        b.function_attributes_set = get("function_attributes_set")
            .iter()
            .map(|&v| (FunctionAttributes(v as u32), ()))
            .collect();

        b.constant_items = get("constant_tags")
            .iter()
            .zip(get("constant_datas"))
            .map(|(&tag, &data)| ConstantItem {
                tag: ConstantTag::from_raw(tag as u8),
                data: data as u32,
            })
            .collect();
        b.constant_extra = u32s(get("constant_extra"));
        b.constant_limbs = get("constant_limbs").clone();
        b.alignment_forward_references = get("alignment_forward_references")
            .iter()
            .map(|&v| Alignment(v as u8))
            .collect();

        b.metadata_map = intern_map(one("metadata_map_count"));
        b.metadata_items = get("metadata_tags")
            .iter()
            .zip(get("metadata_datas"))
            .map(|(&tag, &data)| MetadataItem {
                tag: MetadataTag::from_raw(tag as u8),
                data: data as u32,
            })
            .collect();
        b.metadata_extra = u32s(get("metadata_extra"));
        b.metadata_limbs = get("metadata_limbs").clone();
        b.metadata_forward_references = get("metadata_forward_references")
            .iter()
            .map(|&v| MetadataOptional::from_bits(v as u32))
            .collect();
        b.metadata_named = get("metadata_named")
            .chunks(3)
            .map(|v| {
                (
                    String(v[0] as u32),
                    MetadataNamedValue {
                        len: v[1] as u32,
                        index: v[2] as u32,
                    },
                )
            })
            .collect();
        b.metadata_string_map = intern_map(one("metadata_string_map_count"));
        b.metadata_string_indices = u32s(get("metadata_string_indices"));
        b.metadata_string_bytes = get("metadata_string_bytes")
            .iter()
            .map(|&v| v as u8)
            .collect();

        b.globals = get("globals")
            .chunks(13)
            .map(|g| {
                let global = Global {
                    linkage: Linkage::from_raw(g[1] as u8),
                    preemption: Preemption::from_raw(g[2] as u8),
                    visibility: Visibility::from_raw(g[3] as u8),
                    dll_storage_class: DllStorageClass::from_raw(g[4] as u8),
                    unnamed_addr: UnnamedAddr::from_raw(g[5] as u8),
                    addr_space: AddrSpace(g[6] as u32),
                    externally_initialized: ExternallyInitialized::from_raw(g[7] as u8),
                    type_: Type(g[8] as u32),
                    partition: String(g[9] as u32),
                    dbg: MetadataOptional::from_bits(g[10] as u32),
                    kind: match g[11] {
                        0 => GlobalKind::Alias(AliasIndex(g[12] as u32)),
                        1 => GlobalKind::Variable(VariableIndex(g[12] as u32)),
                        2 => GlobalKind::Function(FunctionIndex(g[12] as u32)),
                        _ => GlobalKind::Replaced(GlobalIndex(g[12] as u32)),
                    },
                };
                (StrtabString(g[0] as u32), global)
            })
            .collect();
        b.variables = get("variables")
            .chunks(7)
            .map(|v| Variable {
                global: GlobalIndex(v[0] as u32),
                thread_local: ThreadLocal::from_raw(v[1] as u8),
                mutability: Mutability::from_raw(v[2] as u8),
                init: Constant(v[3] as u32),
                section: String(v[4] as u32),
                comdat: ComdatIndex(v[5] as u32),
                alignment: Alignment(v[6] as u8),
            })
            .collect();
        b.comdats = get("comdats")
            .chunks(2)
            .map(|c| Comdat {
                name: StrtabString(c[0] as u32),
                selection_kind: ComdatSelectionKind::from_raw(c[1] as u8),
            })
            .collect();
        b.aliases = get("aliases")
            .chunks(3)
            .map(|a| Alias {
                global: GlobalIndex(a[0] as u32),
                thread_local: ThreadLocal::from_raw(a[1] as u8),
                aliasee: Constant(a[2] as u32),
            })
            .collect();
        b.functions = functions
            .iter()
            .map(|f| {
                let h = &f.header;
                let get = |name: &str| f.lines.get(name).unwrap();
                let mut function = Function::new(GlobalIndex(h[0] as u32), h[6] != 0);
                function.call_conv = CallConv(h[1] as u16);
                function.attributes = FunctionAttributes(h[2] as u32);
                function.section = String(h[3] as u32);
                function.comdat = ComdatIndex(h[4] as u32);
                function.alignment = Alignment(h[5] as u8);
                function.blocks = get("blocks")
                    .iter()
                    .map(|&i| FunctionBlock {
                        instruction: FunctionInstructionIndex(i as u32),
                    })
                    .collect();
                function.instructions = get("instruction_tags")
                    .iter()
                    .zip(get("instruction_datas"))
                    .map(|(&tag, &data)| FunctionInstruction {
                        tag: FunctionInstructionTag::from_raw(tag as u8),
                        data: data as u32,
                    })
                    .collect();
                function.names = get("names").iter().map(|&n| String(n as u32)).collect();
                function.value_indices = u32s(get("value_indices"));
                function.debug_locations = get("debug_locations")
                    .chunks(6)
                    .map(|l| {
                        let location = match l[1] {
                            0 => DebugLocation::NoLocation,
                            _ => DebugLocation::Location(DebugLocationLocation {
                                line: l[2] as u32,
                                column: l[3] as u32,
                                scope: MetadataOptional::from_bits(l[4] as u32),
                                inlined_at: MetadataOptional::from_bits(l[5] as u32),
                            }),
                        };
                        (FunctionInstructionIndex(l[0] as u32), location)
                    })
                    .collect();
                function.debug_values = get("debug_values")
                    .iter()
                    .map(|&i| FunctionInstructionIndex(i as u32))
                    .collect();
                function.extra = u32s(get("extra"));
                function
            })
            .collect();
        b
    }

    /// The line number (1-based) of the first line where `a` and `b` differ.
    fn first_differing_line(a: &str, b: &str) -> usize {
        let mut a_lines = a.split_inclusive('\n');
        let mut b_lines = b.split_inclusive('\n');
        let mut line = 1;
        while a_lines.next() == b_lines.next() {
            line += 1;
        }
        line
    }

    /// Runs every case listed in `$TOBITCODE_DIFF_DIR/cases.txt`: prints the
    /// loaded builder and then writes its bitcode, in `oracle/main.zig`'s
    /// order. The text is compared with `tests/golden/<case>.ll` when the case
    /// has a golden (every oracle case), otherwise with the harness's
    /// `<case>.ll`; the harness's `<case>.ll` must also match the golden.
    #[test]
    #[ignore = "needs TOBITCODE_DIFF_DIR (tests/golden_bitcode/harness/run.sh diff <dir>)"]
    fn reference_dumps() {
        let dir = std::env::var("TOBITCODE_DIFF_DIR").unwrap();
        let cases = std::fs::read_to_string(format!("{dir}/cases.txt")).unwrap();
        let mut failures = Vec::new();
        let mut count = 0;
        for case in cases.lines() {
            count += 1;
            let dump = std::fs::read_to_string(format!("{dir}/{case}.dump")).unwrap();
            let reference_text = std::fs::read_to_string(format!("{dir}/{case}.ll")).unwrap();
            let golden_text = std::fs::read_to_string(format!(
                "{}/tests/golden/{case}.ll",
                env!("CARGO_MANIFEST_DIR")
            ))
            .ok();
            let golden = std::fs::read(format!("{dir}/{case}.bc")).unwrap();
            let result = std::panic::catch_unwind(|| {
                let mut b = load(&dump);
                let mut text = std::string::String::new();
                b.print(&mut text).unwrap();
                (text, BitcodeWriter::to_le_bytes(&b.to_bitcode(PRODUCER)))
            });
            let bytes = match result {
                Ok((text, bytes)) => {
                    if let Some(golden_text) = &golden_text
                        && reference_text != *golden_text
                    {
                        failures.push(format!(
                            "{case}: harness .ll differs from tests/golden/{case}.ll at line {}",
                            first_differing_line(&reference_text, golden_text)
                        ));
                    }
                    let expected_text = golden_text.as_ref().unwrap_or(&reference_text);
                    if text != *expected_text {
                        std::fs::write(format!("{dir}/{case}.rust.ll"), &text).unwrap();
                        failures.push(format!(
                            "{case}: .ll first differing line {}",
                            first_differing_line(&text, expected_text)
                        ));
                    }
                    Ok(bytes)
                }
                Err(err) => Err(err),
            };
            match bytes {
                Ok(bytes) if bytes == golden => {}
                Ok(bytes) => {
                    let index = bytes
                        .chunks(4)
                        .zip(golden.chunks(4))
                        .position(|(a, b)| a != b)
                        .unwrap_or(bytes.len().min(golden.len()) / 4);
                    std::fs::write(format!("{dir}/{case}.rust.bc"), &bytes).unwrap();
                    failures.push(format!("{case}: .bc first differing word {index}"));
                }
                Err(_) => failures.push(format!("{case}: panicked")),
            }
        }
        assert!(
            failures.is_empty(),
            "{} of {count} cases failed:\n{}",
            failures.len(),
            failures.join("\n")
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use num_bigint::BigInt;

    /// The producer the goldens in `tests/golden_bitcode/` were written with.
    const PRODUCER: Producer<'static> = Producer {
        name: b"gleam-llvm-ir-test",
        version: SemanticVersion {
            major: 1,
            minor: 2,
            patch: 3,
        },
    };

    fn init(name: &[u8], strip: bool) -> Builder {
        let target = Target::x86_64_linux_gnu();
        Builder::init(Options {
            strip,
            name,
            ..Options::new(&target)
        })
    }

    /// Compares the words with a golden file's little-endian bytes, reporting
    /// the first differing word.
    fn assert_golden(words: &[u32], golden: &[u8]) {
        assert!(golden.len().is_multiple_of(4));
        let expected: Vec<u32> = golden
            .chunks(4)
            .map(|chunk| u32::from_le_bytes(chunk.try_into().unwrap()))
            .collect();
        if let Some(index) = words.iter().zip(&expected).position(|(a, b)| a != b) {
            panic!(
                "word {index} differs: got {:#010x}, expected {:#010x}",
                words[index], expected[index]
            );
        }
        assert_eq!(words.len(), expected.len(), "word count differs");
    }

    #[test]
    fn rotate_signed_matches_llvm_emit_signed_int64() {
        assert_eq!(rotate_signed(0), 0);
        assert_eq!(rotate_signed(1), 2);
        assert_eq!(rotate_signed(-1), 3);
        assert_eq!(rotate_signed(-5), 11);
        assert_eq!(rotate_signed(i64::MAX), u64::MAX - 1);
        // `-%minInt(i64) << 1` shifts the sign bit out, leaving just the flag.
        assert_eq!(rotate_signed(i64::MIN), 1);
    }

    #[test]
    fn big_int_const_conversions() {
        let positive = |limbs: &'static [u64]| BigIntConst {
            limbs,
            positive: true,
        };
        let negative = |limbs: &'static [u64]| BigIntConst {
            limbs,
            positive: false,
        };

        assert_eq!(positive(&[]).to_i64(), Some(0));
        assert_eq!(negative(&[0]).to_i64(), Some(0));
        assert_eq!(negative(&[0]).to_u63(), Some(0));
        assert_eq!(positive(&[5]).to_i64(), Some(5));
        assert_eq!(negative(&[5]).to_i64(), Some(-5));
        assert_eq!(positive(&[1 << 63]).to_i64(), None);
        assert_eq!(negative(&[1 << 63]).to_i64(), Some(i64::MIN));
        assert_eq!(negative(&[(1 << 63) + 1]).to_i64(), None);
        assert_eq!(positive(&[u64::MAX]).to_u64(), Some(u64::MAX));
        assert_eq!(negative(&[1]).to_u64(), None);
        assert_eq!(positive(&[0, 1]).to_u64(), None);
        assert_eq!(positive(&[u64::MAX, 0]).to_u64(), Some(u64::MAX));
        assert_eq!(positive(&[(1 << 63) - 1]).to_u63(), Some((1 << 63) - 1));
        assert_eq!(positive(&[1 << 63]).to_u63(), None);
        assert_eq!(negative(&[1]).to_u63(), None);

        let mut out = [0u64; 2];
        positive(&[7]).write_twos_complement(&mut out);
        assert_eq!(out, [7, 0]);
        negative(&[7]).write_twos_complement(&mut out);
        assert_eq!(out, [-7i64 as u64, u64::MAX]);
        negative(&[0, 1 << 63]).write_twos_complement(&mut out);
        assert_eq!(out, [0, 1 << 63]);
        negative(&[0]).write_twos_complement(&mut out);
        assert_eq!(out, [0, 0]);

        assert!(negative(&[0, 1 << 63]).fits_in_twos_comp(true, 128));
        assert!(!negative(&[1, 1 << 63]).fits_in_twos_comp(true, 128));
        assert!(!positive(&[0, 1 << 63]).fits_in_twos_comp(true, 128));
        assert!(positive(&[0, 1 << 63]).fits_in_twos_comp(false, 128));
    }

    #[test]
    fn array_fixed_width_reads_aggregate_op() {
        assert_eq!(
            array_fixed_width(ModuleBlockConstantsBlockAggregate::OPS, 1),
            32
        );
    }

    #[test]
    fn bc_empty() {
        let mut b = init(b"bc_empty", true);
        let words = b.to_bitcode(PRODUCER);
        assert_golden(
            &words,
            include_bytes!("../../tests/golden_bitcode/bc_empty.bc"),
        );
    }

    #[test]
    fn bc_empty_no_strip() {
        let mut b = init(b"", false);
        let words = b.to_bitcode(PRODUCER);
        assert_golden(
            &words,
            include_bytes!("../../tests/golden_bitcode/bc_empty_no_strip.bc"),
        );
    }

    #[test]
    fn bc_empty_header_words() {
        let mut b = init(b"bc_empty", true);
        let words = b.to_bitcode(PRODUCER);
        assert_eq!(words[0], ir::MAGIC);
        // IDENTIFICATION_BLOCK: ENTER_SUBBLOCK (abbrev id 1, width 2), block
        // id 13 (vbr8), abbrev width 3 (vbr4), aligned, then the length word.
        assert_eq!(words[1], 1 | 13 << 2 | 3 << 10);
        let len = words[2] as usize;
        // END_BLOCK (abbrev id 0) ends the block on a word boundary; MODULE
        // follows with id 8 and abbrev width 4.
        assert_eq!(words[3 + len], 1 | 8 << 2 | 4 << 10);
        // STRTAB (id 23, abbrev width 3) is the last block, holding an empty
        // blob: [length][abbrev 4, vbr6 length 0, aligned][END_BLOCK].
        let strtab = words.len() - 4;
        assert_eq!(words[strtab], 1 | 23 << 2 | 3 << 10);
        assert_eq!(words[strtab + 1], 2);
    }

    #[test]
    fn bc_types() {
        let mut b = init(b"bc_types", true);
        b.int_type(7);
        b.int_type(256);
        b.array_type(4, Type::I32);
        b.array_type(1 << 33, Type::I8);
        b.vector_type(TypeVectorKind::Normal, 4, Type::FLOAT);
        b.vector_type(TypeVectorKind::Scalable, 2, Type::I64);
        b.struct_type(TypeStructureKind::Normal, &[Type::I32, Type::PTR]);
        b.struct_type(TypeStructureKind::Packed, &[Type::I8, Type::I16]);
        b.fn_type(Type::I32, &[Type::I32, Type::PTR], TypeFunctionKind::Normal);
        b.fn_type(Type::VOID, &[Type::PTR], TypeFunctionKind::Vararg);
        b.ptr_type(AddrSpace(3));
        b.module_asm.extend_from_slice(b"nop\n");
        let words = b.to_bitcode(PRODUCER);
        assert_golden(
            &words,
            include_bytes!("../../tests/golden_bitcode/bc_types.bc"),
        );
    }

    #[test]
    fn bc_constants() {
        let mut b = init(b"bc_constants", true);
        b.int_const(Type::I8, -5);
        b.int_const(Type::I32, 42);
        b.int_const(Type::I64, i64::MIN);
        b.int_const(Type::I64, i64::MAX);
        b.int_const(Type::I16, -12345);
        let i7 = b.int_type(7);
        b.int_const(i7, 63);
        b.big_int_const(Type::I128, &BigInt::from(i128::MAX));
        b.big_int_const(Type::I128, &BigInt::from(i128::MIN));
        b.big_int_const(Type::I128, &BigInt::from(1u128 << 70));
        b.big_int_const(Type::I128, &BigInt::from(5));
        b.big_int_const(Type::I128, &BigInt::from(-7));
        let i256 = b.int_type(256);
        let value =
            -BigInt::parse_bytes(b"0123456789abcdeffedcba98765432100f1e2d3c4b5a6978", 16).unwrap();
        b.big_int_const(i256, &value);
        let i1024 = b.int_type(1024);
        b.big_int_const(i1024, &(BigInt::from(1) << 1000));
        b.half_const(0x3c00);
        b.bfloat_const(1.5);
        b.float_const(0.1);
        b.double_const(-0.1);
        b.fp128_const(0x4000_9234_5678_9abc_def0_1234_5678_9abc);
        b.x86_fp80_const(0x4000_c90f_daa2_2168_c235);
        b.ppc_fp128_const([1.0, 2f64.powi(-60)]);
        b.null_const(Type::PTR);
        b.undef_const(Type::I32);
        b.poison_const(Type::I64);
        let s = b.string(b"hi");
        b.string_const(s);
        let s = b.string(b"nul\0");
        b.string_const(s);
        let s = b.string(b"");
        b.string_const(s);
        let c = b.int_const(Type::I64, 4096);
        b.cast_const(ConstantTag::Inttoptr, c, Type::PTR);
        b.cast_const(ConstantTag::Trunc, c, Type::I32);
        let one = b.int_const(Type::I64, 1);
        b.bin_const(ConstantTag::Add, c, one);
        let two = b.int_const(Type::I64, 2);
        b.bin_const(ConstantTag::SubNsw, c, two);
        b.bin_const(ConstantTag::Xor, c, c);
        let void_fn = b.fn_type(Type::VOID, &[], TypeFunctionKind::Normal);
        let (nop, memory) = (b.string(b"nop"), b.string(b"~{memory}"));
        b.asm_const(
            void_fn,
            ConstantAssemblyInfo {
                sideeffect: true,
                alignstack: false,
                inteldialect: false,
                unwind: false,
            },
            nop,
            memory,
        );
        let i32_fn = b.fn_type(Type::I32, &[Type::I32], TypeFunctionKind::Normal);
        let (mov, constraints) = (b.string(b"mov $0, $1"), b.string(b"=r,r"));
        b.asm_const(
            i32_fn,
            ConstantAssemblyInfo {
                sideeffect: false,
                alignstack: true,
                inteldialect: true,
                unwind: false,
            },
            mov,
            constraints,
        );
        let words = b.to_bitcode(PRODUCER);
        assert_golden(
            &words,
            include_bytes!("../../tests/golden_bitcode/bc_constants.bc"),
        );
    }

    #[test]
    fn bc_globals() {
        let mut b = init(b"bc_globals", false);
        let one = b.int_const(Type::I32, 1);

        let name = b.strtab_string(b"a");
        let a = b.add_variable(name, Type::I32, AddrSpace::DEFAULT);
        a.set_initializer(one, &mut b);

        let name = b.strtab_string(b"s");
        let s = b.add_variable(name, Type::I64, AddrSpace::DEFAULT);
        let minus_three = b.int_const(Type::I64, -3);
        s.set_initializer(minus_three, &mut b);
        let section = b.string(b".data.s");
        s.set_section(section, &mut b);
        s.set_alignment(Alignment::from_byte_units(16), &mut b);
        s.set_mutability(Mutability::Constant, &mut b);
        let global = s.ptr_const(&b).global;
        global.set_linkage(Linkage::Internal, &mut b);
        global.set_unnamed_addr(UnnamedAddr::UnnamedAddr, &mut b);

        let name = b.strtab_string(b"t");
        let t = b.add_variable(name, Type::I8, AddrSpace::DEFAULT);
        t.set_thread_local(ThreadLocal::Generaldynamic, &mut b);
        let section = b.string(b".data.s");
        t.set_section(section, &mut b);
        let global = t.ptr_const(&b).global;
        global.set_visibility(Visibility::Hidden, &mut b);

        let name = b.strtab_string(b"p");
        let p = b.add_variable(name, Type::PTR, AddrSpace::DEFAULT);
        let a_const = a.to_const(&b);
        p.set_initializer(a_const, &mut b);

        let name = b.strtab_string(b"ext");
        let ext = b.add_variable(name, Type::I32, AddrSpace(1));
        let global = ext.ptr_const(&b).global;
        global.set_dll_storage_class(DllStorageClass::Dllimport, &mut b);

        let fn_ty = b.fn_type(Type::I32, &[Type::I32, Type::PTR], TypeFunctionKind::Normal);
        let name = b.strtab_string(b"f");
        let f = b.add_function(fn_ty, name, AddrSpace::DEFAULT);
        let frame_pointer = (b.string(b"frame-pointer"), b.string(b"all"));
        let no_value = b.string(b"no-value");
        let mut fn_attrs = [
            b.attr(Attribute::Nounwind),
            b.attr(Attribute::Uwtable(AttributeUwTable::Async)),
            b.attr(Attribute::Memory(AttributeMemory::all(
                AttributeMemoryEffect::Read,
            ))),
            b.attr(Attribute::String(AttributeString {
                kind: frame_pointer.0,
                value: frame_pointer.1,
            })),
            b.attr(Attribute::String(AttributeString {
                kind: no_value,
                value: String::NONE,
            })),
        ];
        let mut ret_attrs = [b.attr(Attribute::Noundef), b.attr(Attribute::Signext)];
        let mut p0_attrs = [b.attr(Attribute::Zeroext)];
        let mut p1_attrs = [
            b.attr(Attribute::Align(AlignmentLazy::wrap(
                Alignment::from_byte_units(8),
            ))),
            b.attr(Attribute::Dereferenceable(16)),
            b.attr(Attribute::Nonnull),
            b.attr(Attribute::Byval(Type::I32)),
        ];
        let attributes = [
            b.attrs(&mut fn_attrs),
            b.attrs(&mut ret_attrs),
            b.attrs(&mut p0_attrs),
            b.attrs(&mut p1_attrs),
        ];
        let fa = b.fn_attrs(&attributes);
        f.set_attributes(fa, &mut b);
        f.set_call_conv(CallConv::FASTCC, &mut b);
        let section = b.string(b".text.f");
        f.set_section(section, &mut b);
        f.set_alignment(Alignment::from_byte_units(4), &mut b);

        let g_ty = b.fn_type(Type::VOID, &[], TypeFunctionKind::Vararg);
        let name = b.strtab_string(b"g");
        let g = b.add_function(g_ty, name, AddrSpace::DEFAULT);
        let mut g_attrs = [b.attr(Attribute::Nounwind)];
        let g_fn_attrs = b.attrs(&mut g_attrs);
        let g_attributes = b.fn_attrs(&[g_fn_attrs]);
        g.set_attributes(g_attributes, &mut b);
        g.set_linkage(Linkage::ExternWeak, &mut b);

        let name = b.strtab_string(b"a_alias");
        let a_const = a.to_const(&b);
        b.add_alias(name, Type::I32, AddrSpace::DEFAULT, a_const);
        let name = b.strtab_string(b"f_alias");
        let f_const = f.to_const(&b);
        b.add_alias(name, fn_ty, AddrSpace::DEFAULT, f_const);

        let words = b.to_bitcode(PRODUCER);
        assert_golden(
            &words,
            include_bytes!("../../tests/golden_bitcode/bc_globals.bc"),
        );
    }

    #[test]
    fn bc_metadata() {
        let mut b = init(b"bc_metadata", false);
        let s = b.metadata_string(b"hello").to_metadata();
        let t1 = b.metadata_tuple(&[s]);
        let t2 = b.metadata_tuple(&[s, t1]);
        let name = b.string(b"my.named");
        b.add_named_metadata(name, &[t1, t2, Metadata::EMPTY_TUPLE]);
        let name = b.string(b"empty.named");
        b.add_named_metadata(name, &[]);
        let two = b.int_const(Type::I32, 2);
        let two = b.metadata_constant(two);
        let key = b.metadata_string(b"Debug Info Version").to_metadata();
        let three = b.int_const(Type::I32, 3);
        let three = b.metadata_constant(three);
        let flag = b.metadata_tuple(&[two, key, three]);
        let name = b.string(b"llvm.module.flags");
        b.add_named_metadata(name, &[flag]);
        let words = b.to_bitcode(PRODUCER);
        assert_golden(
            &words,
            include_bytes!("../../tests/golden_bitcode/bc_metadata.bc"),
        );
    }
}
