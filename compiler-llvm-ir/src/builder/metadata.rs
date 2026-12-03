//! Metadata and debug info: `Metadata` and its constructors (Builder.zig 9197-9949, 13323-14602).
//!
//! Ported from the Zig compiler's `lib/std/zig/llvm/Builder.zig` (Zig 0.17.1),
//! https://codeberg.org/ziglang/zig, MIT licensed. See `UPSTREAM.md`.

use super::*;

crate::packed_struct! {
    /// `Metadata`: a metadata string, node, forward reference or function-local
    /// value. Upstream's trailing `unused: enum(u1) { unused = 0 }` field is
    /// implicit: bit 31 is always zero.
    pub struct Metadata: u32 {
        pub index: u32 => 29,
        pub kind: MetadataKind,
    }
}

crate::impl_extra_word_packed!(Metadata);

impl Metadata {
    pub const EMPTY_TUPLE: Metadata = Metadata {
        kind: MetadataKind::Node,
        index: 0,
    };
}

crate::zig_enum! {
    /// `Metadata.Kind`.
    pub enum MetadataKind: u8, bits = 2 {
        String = 0 => "string",
        Node = 1 => "node",
        Forward = 2 => "forward",
        Local = 3 => "local",
    }
}

crate::packed_struct! {
    /// `Metadata.Optional`.
    pub struct MetadataOptional: u32 {
        pub index: u32 => 29,
        pub kind: MetadataKind,
        pub is_none: bool,
    }
}

crate::impl_extra_word_packed!(MetadataOptional);

impl MetadataOptional {
    pub const NONE: MetadataOptional = MetadataOptional {
        index: 0,
        kind: MetadataKind::String,
        is_none: true,
    };
    pub const EMPTY_TUPLE: MetadataOptional = MetadataOptional {
        index: Metadata::EMPTY_TUPLE.index,
        kind: Metadata::EMPTY_TUPLE.kind,
        is_none: false,
    };
}

/// `Metadata.String`: an index into `Builder.metadata_string_indices`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(transparent)]
pub struct MetadataString(pub u32);

crate::impl_extra_word_newtype!(MetadataString);
crate::impl_packed_newtype!(MetadataString => 32);

/// `Metadata.String.Optional`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(transparent)]
pub struct MetadataStringOptional(pub u32);

impl MetadataStringOptional {
    /// `@bitCast(Metadata.Optional.none)`.
    pub const NONE: MetadataStringOptional = MetadataStringOptional(0x8000_0000);
}

crate::impl_extra_word_newtype!(MetadataStringOptional);
crate::impl_packed_newtype!(MetadataStringOptional => 32);

use std::cell::{Cell, RefCell};

use indexmap::IndexMap;

use crate::intern::{ExtraData, ExtraDataTrail, ExtraDataTrailResult, ExtraWord};

impl MetadataOptional {
    // zig: Builder.zig:9219 wrap
    pub fn wrap(metadata: Option<Metadata>) -> MetadataOptional {
        match metadata {
            Some(metadata) => metadata.to_optional(),
            None => MetadataOptional::NONE,
        }
    }

    // zig: Builder.zig:9222 unwrap
    pub fn unwrap(self) -> Option<Metadata> {
        if self.is_none {
            None
        } else {
            Some(Metadata {
                index: self.index,
                kind: self.kind,
            })
        }
    }

    // zig: Builder.zig:9225 toValue
    pub fn to_value(self) -> Value {
        match self.unwrap() {
            Some(m) => m.to_value(),
            None => Value::NONE,
        }
    }

    // zig: Builder.zig:9228 toString
    pub fn to_string(self) -> MetadataStringOptional {
        match self.unwrap() {
            Some(m) => m.to_string().to_optional(),
            None => MetadataStringOptional::NONE,
        }
    }
}

impl Metadata {
    // zig: Builder.zig:9232 toOptional
    pub fn to_optional(self) -> MetadataOptional {
        MetadataOptional {
            index: self.index,
            kind: self.kind,
            is_none: false,
        }
    }

    // zig: Builder.zig:9235 toValue
    pub fn to_value(self) -> Value {
        Value(Value::FIRST_METADATA + self.to_bits())
    }

    // zig: Builder.zig:9295 toString
    #[allow(
        clippy::inherent_to_string_shadow_display,
        clippy::wrong_self_convention
    )]
    pub fn to_string(self) -> MetadataString {
        assert!(self.kind == MetadataKind::String);
        MetadataString(self.index)
    }

    // zig: Builder.zig:9386 tag
    pub fn tag(self, builder: &Builder) -> MetadataTag {
        assert!(self.kind == MetadataKind::Node);
        builder.metadata_items[self.index as usize].tag
    }

    // zig: Builder.zig:9391 item
    pub fn item(self, builder: &Builder) -> MetadataItem {
        assert!(self.kind == MetadataKind::Node);
        builder.metadata_items[self.index as usize]
    }

    // zig: Builder.zig:9396 isInline
    pub fn is_inline(self, builder: &Builder) -> bool {
        self.tag(builder).is_inline()
    }

    // zig: Builder.zig:9400 unwrap
    pub fn unwrap(self, builder: &Builder) -> Metadata {
        match self.kind {
            MetadataKind::String | MetadataKind::Node | MetadataKind::Local => self,
            MetadataKind::Forward => {
                let referenced = builder.metadata_forward_references[self.index as usize]
                    .unwrap()
                    .unwrap();
                match referenced.kind {
                    MetadataKind::String | MetadataKind::Node => referenced,
                    MetadataKind::Forward | MetadataKind::Local => unreachable!(),
                }
            }
        }
    }

    // zig: Builder.zig:9545 getSubprogram
    pub fn get_subprogram(self, builder: &Builder) -> MetadataSubprogram {
        let metadata_item = self.item(builder);
        match metadata_item.tag {
            MetadataTag::Subprogram
            | MetadataTag::SubprogramLocal
            | MetadataTag::SubprogramDefinition
            | MetadataTag::SubprogramLocalDefinition
            | MetadataTag::SubprogramOptimized
            | MetadataTag::SubprogramOptimizedLocal
            | MetadataTag::SubprogramOptimizedDefinition
            | MetadataTag::SubprogramOptimizedLocalDefinition => {
                builder.metadata_extra_data::<MetadataSubprogram>(metadata_item.data)
            }
            _ => unreachable!(),
        }
    }
}

impl MetadataStringOptional {
    // zig: Builder.zig:9246 wrap
    pub fn wrap(metadata: Option<MetadataString>) -> MetadataStringOptional {
        match metadata {
            Some(metadata) => metadata.to_optional(),
            None => MetadataStringOptional::NONE,
        }
    }

    // zig: Builder.zig:9249 unwrap
    pub fn unwrap(self) -> Option<MetadataString> {
        match self {
            MetadataStringOptional::NONE => None,
            _ => Some(MetadataString(self.0)),
        }
    }

    // zig: Builder.zig:9255 toMetadata
    pub fn to_metadata(self) -> MetadataOptional {
        match self.unwrap() {
            Some(m) => m.to_metadata().to_optional(),
            None => MetadataOptional::NONE,
        }
    }
}

impl MetadataString {
    // zig: Builder.zig:9259 toOptional
    pub fn to_optional(self) -> MetadataStringOptional {
        MetadataStringOptional(self.0)
    }

    // zig: Builder.zig:9262 toMetadata
    pub fn to_metadata(self) -> Metadata {
        Metadata {
            index: self.0,
            kind: MetadataKind::String,
        }
    }

    // zig: Builder.zig:9266 slice
    pub fn slice(self, builder: &Builder) -> &[u8] {
        let index = self.0 as usize;
        let start = builder.metadata_string_indices[index] as usize;
        let end = builder.metadata_string_indices[index + 1] as usize;
        &builder.metadata_string_bytes[start..end]
    }

    // zig: Builder.zig:9288 format
    pub(crate) fn format(
        data: &MetadataStringFormatData<'_>,
        w: &mut dyn std::fmt::Write,
    ) -> std::fmt::Result {
        Builder::print_escaped_string(
            data.metadata.slice(data.builder),
            QuoteBehavior::AlwaysQuote,
            w,
        )
    }

    // zig: Builder.zig:9291 fmt
    pub(crate) fn fmt(self, builder: &Builder) -> MetadataStringFormatData<'_> {
        MetadataStringFormatData {
            metadata: self,
            builder,
        }
    }
}

/// `Metadata.String.Adapter`: hashes and compares metadata string bytes for
/// `metadata_string_map` lookups. The hash is 64 bits (see `crate::intern`);
/// hash values never affect output.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MetadataStringAdapter<'a> {
    pub builder: &'a Builder,
}

impl MetadataStringAdapter<'_> {
    // zig: Builder.zig:9275 hash
    pub fn hash(&self, key: &[u8]) -> u64 {
        crate::intern::hash_of(key)
    }

    // zig: Builder.zig:9278 eql
    pub fn eql(&self, lhs_key: &[u8], rhs_index: usize) -> bool {
        let rhs_metadata = MetadataString(u32::try_from(rhs_index).unwrap());
        lhs_key == rhs_metadata.slice(self.builder)
    }
}

/// `Metadata.String.FormatData`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MetadataStringFormatData<'a> {
    pub metadata: MetadataString,
    pub builder: &'a Builder,
}

impl std::fmt::Display for MetadataStringFormatData<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        MetadataString::format(self, f)
    }
}

crate::zig_enum! {
    /// `Metadata.Tag`.
    pub enum MetadataTag: u8, bits = 6 {
        File = 0 => "file",
        CompileUnit = 1 => "compile_unit",
        CompileUnitOptimized = 2 => "compile_unit optimized",
        Subprogram = 3 => "subprogram",
        SubprogramLocal = 4 => "subprogram local",
        SubprogramDefinition = 5 => "subprogram definition",
        SubprogramLocalDefinition = 6 => "subprogram local definition",
        SubprogramOptimized = 7 => "subprogram optimized",
        SubprogramOptimizedLocal = 8 => "subprogram optimized local",
        SubprogramOptimizedDefinition = 9 => "subprogram optimized definition",
        SubprogramOptimizedLocalDefinition = 10 => "subprogram optimized local definition",
        LexicalBlock = 11 => "lexical_block",
        Location = 12 => "location",
        BasicBoolType = 13 => "basic_bool_type",
        BasicUnsignedType = 14 => "basic_unsigned_type",
        BasicSignedType = 15 => "basic_signed_type",
        BasicFloatType = 16 => "basic_float_type",
        CompositeStructType = 17 => "composite_struct_type",
        CompositeUnionType = 18 => "composite_union_type",
        CompositeEnumerationType = 19 => "composite_enumeration_type",
        CompositeArrayType = 20 => "composite_array_type",
        CompositeVectorType = 21 => "composite_vector_type",
        DerivedPointerType = 22 => "derived_pointer_type",
        DerivedMemberType = 23 => "derived_member_type",
        DerivedTypedefType = 24 => "derived_typedef_type",
        SubroutineType = 25 => "subroutine_type",
        EnumeratorUnsigned = 26 => "enumerator_unsigned",
        EnumeratorSignedPositive = 27 => "enumerator_signed_positive",
        EnumeratorSignedNegative = 28 => "enumerator_signed_negative",
        Subrange = 29 => "subrange",
        Tuple = 30 => "tuple",
        Expression = 31 => "expression",
        LocalVar = 32 => "local_var",
        Parameter = 33 => "parameter",
        GlobalVar = 34 => "global_var",
        GlobalVarLocal = 35 => "global_var local",
        GlobalVarExpression = 36 => "global_var_expression",
        Constant = 37 => "constant",
    }
}

crate::impl_extra_word_enum!(MetadataTag);

impl MetadataTag {
    // zig: Builder.zig:9340 isInline
    pub fn is_inline(self) -> bool {
        match self {
            MetadataTag::Expression | MetadataTag::Constant => true,
            MetadataTag::File
            | MetadataTag::CompileUnit
            | MetadataTag::CompileUnitOptimized
            | MetadataTag::Subprogram
            | MetadataTag::SubprogramLocal
            | MetadataTag::SubprogramDefinition
            | MetadataTag::SubprogramLocalDefinition
            | MetadataTag::SubprogramOptimized
            | MetadataTag::SubprogramOptimizedLocal
            | MetadataTag::SubprogramOptimizedDefinition
            | MetadataTag::SubprogramOptimizedLocalDefinition
            | MetadataTag::LexicalBlock
            | MetadataTag::Location
            | MetadataTag::BasicBoolType
            | MetadataTag::BasicUnsignedType
            | MetadataTag::BasicSignedType
            | MetadataTag::BasicFloatType
            | MetadataTag::CompositeStructType
            | MetadataTag::CompositeUnionType
            | MetadataTag::CompositeEnumerationType
            | MetadataTag::CompositeArrayType
            | MetadataTag::CompositeVectorType
            | MetadataTag::DerivedPointerType
            | MetadataTag::DerivedMemberType
            | MetadataTag::DerivedTypedefType
            | MetadataTag::SubroutineType
            | MetadataTag::EnumeratorUnsigned
            | MetadataTag::EnumeratorSignedPositive
            | MetadataTag::EnumeratorSignedNegative
            | MetadataTag::Subrange
            | MetadataTag::Tuple
            | MetadataTag::LocalVar
            | MetadataTag::Parameter
            | MetadataTag::GlobalVar
            | MetadataTag::GlobalVarLocal
            | MetadataTag::GlobalVarExpression => false,
        }
    }
}

/// `Metadata.Item.ExtraIndex`.
pub type MetadataItemExtraIndex = u32;

/// `Metadata.Item`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct MetadataItem {
    pub tag: MetadataTag,
    pub data: MetadataItemExtraIndex,
}

crate::zig_enum! {
    /// `Metadata.DIFlags.Visibility`.
    pub enum MetadataDIFlagsVisibility: u8, bits = 2 {
        Zero = 0 => "Zero",
        Private = 1 => "Private",
        Protected = 2 => "Protected",
        Public = 3 => "Public",
    }
}

crate::zig_enum! {
    /// `Metadata.DIFlags.Inheritance`.
    pub enum MetadataDIFlagsInheritance: u8, bits = 2 {
        Zero = 0 => "Zero",
        SingleInheritance = 1 => "SingleInheritance",
        MultipleInheritance = 2 => "MultipleInheritance",
        VirtualInheritance = 3 => "VirtualInheritance",
    }
}

crate::packed_struct! {
    /// `Metadata.DIFlags`. Zig field names are UpperCamel (`FwdDecl`); the Rust
    /// fields are their snake_case forms. Every Zig field defaults to zero
    /// (`Default`).
    pub struct MetadataDIFlags: u32 {
        /// Zig `Visibility`.
        pub visibility: MetadataDIFlagsVisibility,
        /// Zig `FwdDecl`.
        pub fwd_decl: bool,
        /// Zig `AppleBlock`.
        pub apple_block: bool,
        /// Zig `ReservedBit4: u1`.
        pub reserved_bit4: u8 => 1,
        /// Zig `Virtual`.
        pub virtual_: bool,
        /// Zig `Artificial`.
        pub artificial: bool,
        /// Zig `Explicit`.
        pub explicit: bool,
        /// Zig `Prototyped`.
        pub prototyped: bool,
        /// Zig `ObjcClassComplete`.
        pub objc_class_complete: bool,
        /// Zig `ObjectPointer`.
        pub object_pointer: bool,
        /// Zig `Vector`.
        pub vector: bool,
        /// Zig `StaticMember`.
        pub static_member: bool,
        /// Zig `LValueReference`.
        pub l_value_reference: bool,
        /// Zig `RValueReference`.
        pub r_value_reference: bool,
        /// Zig `ExportSymbols`.
        pub export_symbols: bool,
        /// Zig `Inheritance`.
        pub inheritance: MetadataDIFlagsInheritance,
        /// Zig `IntroducedVirtual`.
        pub introduced_virtual: bool,
        /// Zig `BitField`.
        pub bit_field: bool,
        /// Zig `NoReturn`.
        pub no_return: bool,
        /// Zig `ReservedBit21: u1`.
        pub reserved_bit21: u8 => 1,
        /// Zig `TypePassbyValue`.
        pub type_passby_value: bool,
        /// Zig `TypePassbyReference`.
        pub type_passby_reference: bool,
        /// Zig `EnumClass`.
        pub enum_class: bool,
        /// Zig `Thunk`.
        pub thunk: bool,
        /// Zig `NonTrivial`.
        pub non_trivial: bool,
        /// Zig `BigEndian`.
        pub big_endian: bool,
        /// Zig `LittleEndian`.
        pub little_endian: bool,
        /// Zig `AllCallsDescribed`.
        pub all_calls_described: bool,
        /// Zig `Unused: u2`.
        pub unused: u8 => 2,
    }
}

crate::impl_extra_word_packed!(MetadataDIFlags);

impl Default for MetadataDIFlags {
    /// Every field at its Zig default (zero).
    fn default() -> Self {
        Self::from_bits(0)
    }
}

/// A field of a flags packed struct as `format` reflects over it.
enum MetadataFlagsFormatField {
    Bool(&'static str, bool),
    Enum(&'static str, bool),
    Int(u64),
}

/// Shared body of `DIFlags.format` and `DISPFlags.format`: the `inline for`
/// over the struct fields, printing `<prefix><Name>` for each set bool and
/// each non-`Zero` enum, separated by ` | `, or `0` when nothing is set.
fn metadata_format_flags(
    prefix: &str,
    fields: &[MetadataFlagsFormatField],
    w: &mut dyn std::fmt::Write,
) -> std::fmt::Result {
    let mut need_pipe = false;
    for field in fields {
        match *field {
            MetadataFlagsFormatField::Bool(name, set)
            | MetadataFlagsFormatField::Enum(name, set) => {
                if set {
                    if need_pipe {
                        w.write_str(" | ")?;
                    } else {
                        need_pipe = true;
                    }
                    write!(w, "{prefix}{name}")?;
                }
            }
            MetadataFlagsFormatField::Int(value) => assert!(value == 0),
        }
    }
    if !need_pipe {
        w.write_char('0')?;
    }
    Ok(())
}

impl MetadataDIFlags {
    // zig: Builder.zig:9456 format
    pub fn format(self, w: &mut dyn std::fmt::Write) -> std::fmt::Result {
        use MetadataFlagsFormatField::{Bool, Enum, Int};
        metadata_format_flags(
            "DIFlag",
            &[
                Enum(
                    self.visibility.name(),
                    self.visibility != MetadataDIFlagsVisibility::Zero,
                ),
                Bool("FwdDecl", self.fwd_decl),
                Bool("AppleBlock", self.apple_block),
                Int(self.reserved_bit4 as u64),
                Bool("Virtual", self.virtual_),
                Bool("Artificial", self.artificial),
                Bool("Explicit", self.explicit),
                Bool("Prototyped", self.prototyped),
                Bool("ObjcClassComplete", self.objc_class_complete),
                Bool("ObjectPointer", self.object_pointer),
                Bool("Vector", self.vector),
                Bool("StaticMember", self.static_member),
                Bool("LValueReference", self.l_value_reference),
                Bool("RValueReference", self.r_value_reference),
                Bool("ExportSymbols", self.export_symbols),
                Enum(
                    self.inheritance.name(),
                    self.inheritance != MetadataDIFlagsInheritance::Zero,
                ),
                Bool("IntroducedVirtual", self.introduced_virtual),
                Bool("BitField", self.bit_field),
                Bool("NoReturn", self.no_return),
                Int(self.reserved_bit21 as u64),
                Bool("TypePassbyValue", self.type_passby_value),
                Bool("TypePassbyReference", self.type_passby_reference),
                Bool("EnumClass", self.enum_class),
                Bool("Thunk", self.thunk),
                Bool("NonTrivial", self.non_trivial),
                Bool("BigEndian", self.big_endian),
                Bool("LittleEndian", self.little_endian),
                Bool("AllCallsDescribed", self.all_calls_described),
                Int(self.unused as u64),
            ],
            w,
        )
    }
}

impl std::fmt::Display for MetadataDIFlags {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.format(f)
    }
}

crate::extra_data! {
    /// `Metadata.File`.
    pub struct MetadataFile {
        pub filename: MetadataStringOptional,
        pub directory: MetadataStringOptional,
    }
}

/// `Metadata.CompileUnit.Options`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct MetadataCompileUnitOptions {
    pub optimized: bool,
}

crate::extra_data! {
    /// `Metadata.CompileUnit`.
    pub struct MetadataCompileUnit {
        pub file: MetadataOptional,
        pub producer: MetadataStringOptional,
        pub enums: MetadataOptional,
        pub globals: MetadataOptional,
    }
}

/// `Metadata.Subprogram.Options`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct MetadataSubprogramOptions {
    pub di_flags: MetadataDIFlags,
    pub sp_flags: MetadataSubprogramDISPFlags,
}

crate::zig_enum! {
    /// `Metadata.Subprogram.DISPFlags.Virtuality`.
    pub enum MetadataSubprogramDISPFlagsVirtuality: u8, bits = 2 {
        Zero = 0 => "Zero",
        Virtual = 1 => "Virtual",
        PureVirtual = 2 => "PureVirtual",
    }
}

crate::packed_struct! {
    /// `Metadata.Subprogram.DISPFlags`. Zig field names are UpperCamel
    /// (`LocalToUnit`); the Rust fields are their snake_case forms. Every Zig
    /// field defaults to zero (`Default`).
    pub struct MetadataSubprogramDISPFlags: u32 {
        /// Zig `Virtuality`.
        pub virtuality: MetadataSubprogramDISPFlagsVirtuality,
        /// Zig `LocalToUnit`.
        pub local_to_unit: bool,
        /// Zig `Definition`.
        pub definition: bool,
        /// Zig `Optimized`.
        pub optimized: bool,
        /// Zig `Pure`.
        pub pure: bool,
        /// Zig `Elemental`.
        pub elemental: bool,
        /// Zig `Recursive`.
        pub recursive: bool,
        /// Zig `MainSubprogram`.
        pub main_subprogram: bool,
        /// Zig `Deleted`.
        pub deleted: bool,
        /// Zig `ReservedBit10: u1`.
        pub reserved_bit10: u8 => 1,
        /// Zig `ObjCDirect`.
        pub obj_c_direct: bool,
        /// Zig `Unused: u20`.
        pub unused: u32 => 20,
    }
}

crate::impl_extra_word_packed!(MetadataSubprogramDISPFlags);

impl Default for MetadataSubprogramDISPFlags {
    /// Every field at its Zig default (zero).
    fn default() -> Self {
        Self::from_bits(0)
    }
}

impl MetadataSubprogramDISPFlags {
    // zig: Builder.zig:9514 format
    pub fn format(self, w: &mut dyn std::fmt::Write) -> std::fmt::Result {
        use MetadataFlagsFormatField::{Bool, Enum, Int};
        metadata_format_flags(
            "DISPFlag",
            &[
                Enum(
                    self.virtuality.name(),
                    self.virtuality != MetadataSubprogramDISPFlagsVirtuality::Zero,
                ),
                Bool("LocalToUnit", self.local_to_unit),
                Bool("Definition", self.definition),
                Bool("Optimized", self.optimized),
                Bool("Pure", self.pure),
                Bool("Elemental", self.elemental),
                Bool("Recursive", self.recursive),
                Bool("MainSubprogram", self.main_subprogram),
                Bool("Deleted", self.deleted),
                Int(self.reserved_bit10 as u64),
                Bool("ObjCDirect", self.obj_c_direct),
                Int(self.unused as u64),
            ],
            w,
        )
    }
}

impl std::fmt::Display for MetadataSubprogramDISPFlags {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.format(f)
    }
}

crate::extra_data! {
    /// `Metadata.Subprogram`.
    pub struct MetadataSubprogram {
        pub file: MetadataOptional,
        pub name: MetadataStringOptional,
        pub linkage_name: MetadataStringOptional,
        pub line: u32,
        pub scope_line: u32,
        pub ty: MetadataOptional,
        pub di_flags: MetadataDIFlags,
        pub compile_unit: MetadataOptional,
    }
}

crate::extra_data! {
    /// `Metadata.LexicalBlock`.
    pub struct MetadataLexicalBlock {
        pub scope: MetadataOptional,
        pub file: MetadataOptional,
        pub line: u32,
        pub column: u32,
    }
}

crate::extra_data! {
    /// `Metadata.Location`.
    pub struct MetadataLocation {
        pub line: u32,
        pub column: u32,
        pub scope: Metadata,
        pub inlined_at: MetadataOptional,
    }
}

crate::extra_data! {
    /// `Metadata.BasicType`.
    pub struct MetadataBasicType {
        pub name: MetadataStringOptional,
        pub size_in_bits_lo: u32,
        pub size_in_bits_hi: u32,
    }
}

impl MetadataBasicType {
    // zig: Builder.zig:9580 bitSize
    pub fn bit_size(self) -> u64 {
        (self.size_in_bits_hi as u64) << 32 | self.size_in_bits_lo as u64
    }
}

crate::extra_data! {
    /// `Metadata.CompositeType`.
    pub struct MetadataCompositeType {
        pub name: MetadataStringOptional,
        pub file: MetadataOptional,
        pub scope: MetadataOptional,
        pub line: u32,
        pub underlying_type: MetadataOptional,
        pub size_in_bits_lo: u32,
        pub size_in_bits_hi: u32,
        pub align_in_bits_lo: u32,
        pub align_in_bits_hi: u32,
        pub fields_tuple: MetadataOptional,
    }
}

impl MetadataCompositeType {
    // zig: Builder.zig:9597 bitSize
    pub fn bit_size(self) -> u64 {
        (self.size_in_bits_hi as u64) << 32 | self.size_in_bits_lo as u64
    }

    // zig: Builder.zig:9600 bitAlign
    pub fn bit_align(self) -> u64 {
        (self.align_in_bits_hi as u64) << 32 | self.align_in_bits_lo as u64
    }
}

crate::extra_data! {
    /// `Metadata.DerivedType`.
    pub struct MetadataDerivedType {
        pub name: MetadataStringOptional,
        pub file: MetadataOptional,
        pub scope: MetadataOptional,
        pub line: u32,
        pub underlying_type: MetadataOptional,
        pub size_in_bits_lo: u32,
        pub size_in_bits_hi: u32,
        pub align_in_bits_lo: u32,
        pub align_in_bits_hi: u32,
        pub offset_in_bits_lo: u32,
        pub offset_in_bits_hi: u32,
    }
}

impl MetadataDerivedType {
    // zig: Builder.zig:9618 bitSize
    pub fn bit_size(self) -> u64 {
        (self.size_in_bits_hi as u64) << 32 | self.size_in_bits_lo as u64
    }

    // zig: Builder.zig:9621 bitAlign
    pub fn bit_align(self) -> u64 {
        (self.align_in_bits_hi as u64) << 32 | self.align_in_bits_lo as u64
    }

    // zig: Builder.zig:9624 bitOffset
    pub fn bit_offset(self) -> u64 {
        (self.offset_in_bits_hi as u64) << 32 | self.offset_in_bits_lo as u64
    }
}

crate::extra_data! {
    /// `Metadata.SubroutineType`.
    pub struct MetadataSubroutineType {
        pub types_tuple: MetadataOptional,
    }
}

crate::extra_data! {
    /// `Metadata.Enumerator`.
    pub struct MetadataEnumerator {
        pub name: MetadataStringOptional,
        pub bit_width: u32,
        pub limbs_index: u32,
        pub limbs_len: u32,
    }
}

crate::extra_data! {
    /// `Metadata.Subrange`.
    pub struct MetadataSubrange {
        pub lower_bound: MetadataOptional,
        pub count: MetadataOptional,
    }
}

crate::extra_data! {
    /// `Metadata.Expression`.
    pub struct MetadataExpression {
        pub elements_len: u32,
        // elements: [elements_len]u32
    }
}

crate::extra_data! {
    /// `Metadata.Tuple`.
    pub struct MetadataTuple {
        pub elements_len: u32,
        // elements: [elements_len]Metadata
    }
}

crate::extra_data! {
    /// `Metadata.LocalVar`.
    pub struct MetadataLocalVar {
        pub name: MetadataStringOptional,
        pub file: MetadataOptional,
        pub scope: MetadataOptional,
        pub line: u32,
        pub ty: MetadataOptional,
    }
}

crate::extra_data! {
    /// `Metadata.Parameter`.
    pub struct MetadataParameter {
        pub name: MetadataStringOptional,
        pub file: MetadataOptional,
        pub scope: MetadataOptional,
        pub line: u32,
        pub ty: MetadataOptional,
        pub arg_no: u32,
    }
}

/// `Metadata.GlobalVar.Options`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct MetadataGlobalVarOptions {
    pub local: bool,
}

crate::extra_data! {
    /// `Metadata.GlobalVar`.
    pub struct MetadataGlobalVar {
        pub name: MetadataStringOptional,
        pub linkage_name: MetadataStringOptional,
        pub file: MetadataOptional,
        pub scope: MetadataOptional,
        pub line: u32,
        pub ty: MetadataOptional,
        pub variable: VariableIndex,
    }
}

crate::extra_data! {
    /// `Metadata.GlobalVarExpression`.
    pub struct MetadataGlobalVarExpression {
        pub variable: MetadataOptional,
        pub expression: MetadataOptional,
    }
}

/// Key type of `Metadata.Formatter.map` (an anonymous `union(enum)` upstream).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum MetadataFormatterMapKey {
    Metadata(Metadata),
    DebugLocation(DebugLocationLocation),
}

/// `Metadata.Formatter`: numbers metadata nodes while printing textual IR.
///
/// Upstream mutates `need_comma` and `map` through a `*Formatter` captured in
/// each `FormatData`; since `Display::fmt` only gets `&self`, the Rust port
/// keeps them in a `Cell`/`RefCell` and `FormatData` holds a shared reference.
///
/// Upstream's `builder: *Builder` field is not stored: `print` keeps using the
/// builder mutably while the formatter is alive, so every method that needs
/// the builder takes it as a parameter, and `FormatData` carries it.
#[derive(Debug, Default)]
pub(crate) struct MetadataFormatter {
    /// Zig: `undefined` outside the statements that set it.
    pub need_comma: Cell<bool>,
    /// Zig default: `.empty`.
    pub map: RefCell<IndexMap<MetadataFormatterMapKey, ()>>,
}

/// `Metadata.Formatter.FormatData`. `builder` is upstream's
/// `formatter.builder` (see [`MetadataFormatter`]).
#[derive(Debug)]
pub(crate) struct MetadataFormatterFormatData<'f> {
    pub formatter: &'f MetadataFormatter,
    pub builder: RefCell<&'f mut Builder>,
    /// Zig default: `""`.
    pub prefix: &'f [u8],
    pub node: MetadataFormatterFormatDataNode<'f>,
    pub specialized: Option<FormatFlags>,
}

/// `Metadata.Formatter.FormatData.Node`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MetadataFormatterFormatDataNode<'a> {
    None,
    Inline(Metadata),
    Index(u32),

    LocalValue(MetadataFormatterFormatDataNodeValueData),
    LocalMetadata(MetadataFormatterFormatDataNodeValueData),
    LocalInline(Metadata),
    LocalIndex(u32),

    String(MetadataString),
    Bool(bool),
    U32(u32),
    U64(u64),
    DiFlags(MetadataDIFlags),
    SpFlags(MetadataSubprogramDISPFlags),
    Raw(&'a [u8]),
}

/// `Metadata.Formatter.FormatData.Node.ValueData`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct MetadataFormatterFormatDataNodeValueData {
    pub value: Value,
    pub function: FunctionIndex,
}

/// The `node: anytype` argument of `Metadata.Formatter.fmt`: one variant per
/// type upstream accepts (`Metadata`, `Metadata.Optional`, `?Metadata`,
/// `Metadata.String(.Optional)`, `bool`, integers, `DIFlags`, `DISPFlags`,
/// enum tags and byte slices as raw text, and `null`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MetadataFormatterFmtNode<'a> {
    Metadata(Metadata),
    MetadataOptional(MetadataOptional),
    OptionalMetadata(Option<Metadata>),
    String(MetadataString),
    StringOptional(MetadataStringOptional),
    Bool(bool),
    Int(u64),
    DiFlags(MetadataDIFlags),
    SpFlags(MetadataSubprogramDISPFlags),
    /// `@tagName` of an exhaustive enum or enum literal, or a `[]const u8`.
    Raw(&'a [u8]),
    /// `null` (or an optional that is null).
    Null,
}

crate::zig_enum! {
    /// The anonymous `distinct` parameter type of `Metadata.Formatter.specialized`.
    pub(crate) enum MetadataFormatterSpecializedDistinct: u8, bits = 1 {
        Bang = 0 => "!",
        DistinctBang = 1 => "distinct !",
    }
}

crate::zig_enum! {
    /// The anonymous `node` parameter type of `Metadata.Formatter.specialized`.
    #[allow(clippy::enum_variant_names)]
    pub(crate) enum MetadataFormatterSpecializedNode: u8, bits = 4 {
        DIFile = 0 => "DIFile",
        DICompileUnit = 1 => "DICompileUnit",
        DISubprogram = 2 => "DISubprogram",
        DILexicalBlock = 3 => "DILexicalBlock",
        DILocation = 4 => "DILocation",
        DIBasicType = 5 => "DIBasicType",
        DICompositeType = 6 => "DICompositeType",
        DIDerivedType = 7 => "DIDerivedType",
        DISubroutineType = 8 => "DISubroutineType",
        DIEnumerator = 9 => "DIEnumerator",
        DISubrange = 10 => "DISubrange",
        DILocalVariable = 11 => "DILocalVariable",
        DIGlobalVariable = 12 => "DIGlobalVariable",
        DIGlobalVariableExpression = 13 => "DIGlobalVariableExpression",
    }
}

impl MetadataFormatter {
    // zig: Builder.zig:9731 format
    pub(crate) fn format(
        data: &MetadataFormatterFormatData<'_>,
        w: &mut dyn std::fmt::Write,
    ) -> std::fmt::Result {
        let mut builder_ref = data.builder.borrow_mut();
        MetadataFormatter::format_node(
            data.formatter,
            &mut builder_ref,
            data.prefix,
            data.node,
            data.specialized,
            w,
        )
    }

    /// The body of `format`, taking `FormatData`'s fields (and the builder)
    /// separately so it can recurse without building a `FormatData`.
    fn format_node(
        formatter: &MetadataFormatter,
        builder: &mut Builder,
        prefix: &[u8],
        node: MetadataFormatterFormatDataNode<'_>,
        specialized: Option<FormatFlags>,
        w: &mut dyn std::fmt::Write,
    ) -> std::fmt::Result {
        type Node<'n> = MetadataFormatterFormatDataNode<'n>;
        if node == Node::None {
            return Ok(());
        }

        let is_specialized = specialized.is_some();

        if formatter.need_comma.get() {
            w.write_str(", ")?;
        }
        // `defer data.formatter.need_comma = true;`
        let result = (|| -> std::fmt::Result {
            w.write_str(&std::string::String::from_utf8_lossy(prefix))?;

            match node {
                Node::None => unreachable!(),
                Node::Inline(node) => {
                    let needed_comma = formatter.need_comma.get();
                    formatter.need_comma.set(false);
                    let result = (|| -> std::fmt::Result {
                        let node_item = node.item(builder);
                        match node_item.tag {
                            MetadataTag::Expression => {
                                let mut extra = builder
                                    .metadata_extra_data_trail::<MetadataExpression>(
                                        node_item.data,
                                    );
                                let elements: Vec<u32> =
                                    extra.trail.next(extra.data.elements_len, builder);
                                w.write_str("!DIExpression(")?;
                                for element in elements {
                                    MetadataFormatter::format_node(
                                        formatter,
                                        builder,
                                        b"",
                                        Node::U64(element as u64),
                                        Some(FormatFlags {
                                            percent: true,
                                            ..FormatFlags::default()
                                        }),
                                        w,
                                    )?;
                                }
                                w.write_char(')')
                            }
                            MetadataTag::Constant => Constant::format(
                                &ConstantFormatData {
                                    constant: Constant(node_item.data),
                                    builder: RefCell::new(&mut *builder),
                                    flags: specialized.unwrap_or_default(),
                                },
                                w,
                            ),
                            _ => unreachable!(),
                        }
                    })();
                    // `defer data.formatter.need_comma = needed_comma;`
                    formatter.need_comma.set(needed_comma);
                    result
                }
                Node::Index(node) => write!(w, "!{node}"),
                Node::LocalValue(value_data) | Node::LocalMetadata(value_data) => Value::format(
                    &ValueFormatData {
                        value: value_data.value,
                        function: value_data.function,
                        builder: RefCell::new(&mut *builder),
                        flags: match node {
                            Node::LocalValue(_) => specialized.unwrap_or_default(),
                            Node::LocalMetadata(_) => FormatFlags {
                                percent: true,
                                ..FormatFlags::default()
                            },
                            _ => unreachable!(),
                        },
                    },
                    w,
                ),
                Node::LocalInline(_) | Node::LocalIndex(_) => {
                    if let Some(flags) = specialized
                        && flags.only_percent()
                    {
                        write!(
                            w,
                            "{} ",
                            Type::METADATA.fmt(builder, TypeFormatDataMode::Percent)
                        )?;
                    }
                    MetadataFormatter::format_node(
                        formatter,
                        builder,
                        b"",
                        match node {
                            Node::LocalInline(node) => Node::Inline(node),
                            Node::LocalIndex(node) => Node::Index(node),
                            _ => unreachable!(),
                        },
                        Some(FormatFlags {
                            percent: true,
                            ..FormatFlags::default()
                        }),
                        w,
                    )
                }
                Node::String(s) => {
                    if is_specialized {
                        w.write_char('!')?;
                    }
                    write!(w, "{}", s.fmt(builder))
                }
                Node::Bool(node) => write!(w, "{node}"),
                Node::U32(node) => write!(w, "{node}"),
                Node::U64(node) => write!(w, "{node}"),
                Node::DiFlags(node) => write!(w, "{node}"),
                Node::SpFlags(node) => write!(w, "{node}"),
                Node::Raw(node) => w.write_str(&std::string::String::from_utf8_lossy(node)),
            }
        })();
        formatter.need_comma.set(true);
        result
    }

    // zig: Builder.zig:9801 fmt
    pub(crate) fn fmt<'f>(
        &'f self,
        builder: &'f mut Builder,
        prefix: &'f [u8],
        node: MetadataFormatterFmtNode<'f>,
        special: Option<FormatFlags>,
    ) -> MetadataFormatterFormatData<'f> {
        let node = self.fmt_node(builder, node);
        MetadataFormatterFormatData {
            formatter: self,
            builder: RefCell::new(builder),
            prefix,
            node,
            specialized: special,
        }
    }

    /// The `.node` computation of `fmt`: converts the `anytype` argument to a
    /// `FormatData.Node`, numbering referenced metadata nodes.
    fn fmt_node<'n>(
        &self,
        builder: &Builder,
        node: MetadataFormatterFmtNode<'n>,
    ) -> MetadataFormatterFormatDataNode<'n> {
        type FmtNode<'n> = MetadataFormatterFmtNode<'n>;
        type Node<'n> = MetadataFormatterFormatDataNode<'n>;
        let metadata_node = |some: Metadata| -> Node<'n> {
            match some.kind {
                MetadataKind::String => Node::String(some.to_string()),
                MetadataKind::Node | MetadataKind::Forward => {
                    self.ref_unwrapped(builder, some.unwrap(builder))
                }
                MetadataKind::Local => unreachable!(),
            }
        };
        match node {
            FmtNode::Metadata(some) => metadata_node(some),
            FmtNode::MetadataOptional(node) => match node.unwrap() {
                Some(some) => metadata_node(some),
                None => Node::None,
            },
            FmtNode::OptionalMetadata(node) => match node {
                Some(some) => metadata_node(some),
                None => Node::None,
            },
            FmtNode::String(some) => Node::String(some),
            FmtNode::StringOptional(node) => match node.unwrap() {
                Some(some) => Node::String(some),
                None => Node::None,
            },
            FmtNode::Bool(some) => Node::Bool(some),
            FmtNode::Int(some) => Node::U64(some),
            FmtNode::DiFlags(some) => Node::DiFlags(some),
            FmtNode::SpFlags(some) => Node::SpFlags(some),
            FmtNode::Raw(some) => Node::Raw(some),
            FmtNode::Null => Node::None,
        }
    }

    // zig: Builder.zig:9855 fmtLocal
    pub(crate) fn fmt_local<'f>(
        &'f self,
        builder: &'f mut Builder,
        prefix: &'f [u8],
        value: Value,
        function: FunctionIndex,
    ) -> MetadataFormatterFormatData<'f> {
        type Node<'n> = MetadataFormatterFormatDataNode<'n>;
        let node = match value.unwrap() {
            ValueUnwrapResult::Instruction(_) | ValueUnwrapResult::Constant(_) => {
                Node::LocalValue(MetadataFormatterFormatDataNodeValueData { value, function })
            }
            ValueUnwrapResult::Metadata(metadata) => {
                if value == Value::NONE {
                    Node::None
                } else {
                    let unwrapped = metadata.unwrap(builder);
                    match unwrapped.kind {
                        MetadataKind::String | MetadataKind::Node => {
                            match self.ref_unwrapped(builder, unwrapped) {
                                Node::Inline(node) => Node::LocalInline(node),
                                Node::Index(node) => Node::LocalIndex(node),
                                _ => unreachable!(),
                            }
                        }
                        MetadataKind::Forward => unreachable!(),
                        MetadataKind::Local => {
                            Node::LocalMetadata(MetadataFormatterFormatDataNodeValueData {
                                value: function.ptr_const(builder).debug_values
                                    [unwrapped.index as usize]
                                    .to_value(),
                                function,
                            })
                        }
                    }
                }
            }
        };
        MetadataFormatterFormatData {
            formatter: self,
            builder: RefCell::new(builder),
            prefix,
            node,
            specialized: None,
        }
    }

    /// Takes `builder` (upstream's `formatter.builder`) as a parameter; see
    /// [`MetadataFormatter`].
    // zig: Builder.zig:9890 refUnwrapped
    pub(crate) fn ref_unwrapped<'f>(
        &self,
        builder: &Builder,
        node: Metadata,
    ) -> MetadataFormatterFormatDataNode<'f> {
        let unwrapped_metadata = node.unwrap(builder);
        match unwrapped_metadata.tag(builder) {
            MetadataTag::Expression | MetadataTag::Constant => {
                MetadataFormatterFormatDataNode::Inline(unwrapped_metadata)
            }
            metadata_tag => {
                assert!(!metadata_tag.is_inline());
                let (index, _) = self
                    .map
                    .borrow_mut()
                    .insert_full(MetadataFormatterMapKey::Metadata(unwrapped_metadata), ());
                MetadataFormatterFormatDataNode::Index(u32::try_from(index).unwrap())
            }
        }
    }

    /// `nodes` is upstream's anonymous struct of named nodes, as
    /// `(field name, node)` pairs in field order. Takes `builder` (upstream's
    /// `formatter.builder`) as a parameter; see [`MetadataFormatter`].
    // zig: Builder.zig:9903 specialized
    pub(crate) fn specialized(
        &self,
        builder: &mut Builder,
        distinct: MetadataFormatterSpecializedDistinct,
        node: MetadataFormatterSpecializedNode,
        nodes: &[(&str, MetadataFormatterFmtNode<'_>)],
        w: &mut dyn std::fmt::Write,
    ) -> std::fmt::Result {
        // Upstream evaluates every `formatter.fmt(name ++ ": ", ...)` argument
        // (numbering the referenced nodes, in field order) before printing.
        let fmt_args: Vec<(std::string::String, MetadataFormatterFormatDataNode<'_>)> = nodes
            .iter()
            .map(|&(name, node)| (format!("{name}: "), self.fmt_node(builder, node)))
            .collect();
        write!(w, "{}{}(", distinct.name(), node.name())?;
        for (prefix, node) in fmt_args {
            MetadataFormatter::format_node(self, builder, prefix.as_bytes(), node, None, w)?;
        }
        w.write_str(")\n")
    }
}

impl std::fmt::Display for MetadataFormatterFormatData<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        MetadataFormatter::format(self, f)
    }
}

/// `MetadataExtraDataTrail`: the variable-length data after a metadata extra
/// struct.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct MetadataExtraDataTrail {
    pub index: MetadataItemExtraIndex,
}

impl MetadataExtraDataTrail {
    // zig: Builder.zig:13355 nextMut
    pub fn next_mut<'a>(&mut self, len: u32, builder: &'a mut Builder) -> &'a mut [u32] {
        let mut trail = ExtraDataTrail { index: self.index };
        let items = trail.next_mut(len, &mut builder.metadata_extra);
        self.index = trail.index;
        items
    }

    // zig: Builder.zig:13361 next
    pub fn next<T: ExtraWord>(&mut self, len: u32, builder: &Builder) -> Vec<T> {
        let mut trail = ExtraDataTrail { index: self.index };
        let items = trail.next(len, &builder.metadata_extra);
        self.index = trail.index;
        items
    }
}

/// `std.Io.Writer` over `metadata_string_bytes` for `metadataStringFmt`.
struct MetadataStringBytesWriter<'a>(&'a mut Vec<u8>);

impl std::fmt::Write for MetadataStringBytesWriter<'_> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.extend_from_slice(s.as_bytes());
        Ok(())
    }
}

impl Builder {
    // zig: Builder.zig:13323 ensureUnusedMetadataCapacity
    pub(crate) fn ensure_unused_metadata_capacity<Extra: ExtraData>(
        &mut self,
        count: usize,
        trail_len: usize,
    ) {
        self.metadata_map.ensure_unused_capacity(count);
        self.metadata_items.reserve(count);
        self.metadata_extra
            .reserve(count * (Extra::LEN + trail_len));
    }

    // zig: Builder.zig:13337 addMetadataExtraAssumeCapacity
    pub(crate) fn add_metadata_extra_assume_capacity<T: ExtraData>(
        &mut self,
        extra: T,
    ) -> MetadataItemExtraIndex {
        crate::intern::add_extra(&mut self.metadata_extra, &extra)
    }

    // zig: Builder.zig:13373 metadataExtraDataTrail
    pub(crate) fn metadata_extra_data_trail<T: ExtraData>(
        &self,
        index: MetadataItemExtraIndex,
    ) -> ExtraDataTrailResult<T, MetadataExtraDataTrail> {
        let result = crate::intern::extra_data_trail::<T>(&self.metadata_extra, index);
        ExtraDataTrailResult {
            data: result.data,
            trail: MetadataExtraDataTrail {
                index: result.trail.index,
            },
        }
    }

    // zig: Builder.zig:13397 metadataExtraData
    pub(crate) fn metadata_extra_data<T: ExtraData>(&self, index: MetadataItemExtraIndex) -> T {
        self.metadata_extra_data_trail::<T>(index).data
    }

    // zig: Builder.zig:13401 metadataString
    pub fn metadata_string(&mut self, bytes: &[u8]) -> MetadataString {
        assert!(!bytes.is_empty());
        self.metadata_string_bytes.reserve(bytes.len());
        self.metadata_string_indices.reserve(1);
        self.metadata_string_map.ensure_unused_capacity(1);

        let indices = &self.metadata_string_indices;
        let string_bytes = &self.metadata_string_bytes;
        let gop = self.metadata_string_map.get_or_put_assume_capacity_adapted(
            crate::intern::hash_of(bytes),
            |rhs_index| {
                let start = indices[rhs_index] as usize;
                let end = indices[rhs_index + 1] as usize;
                bytes == &string_bytes[start..end]
            },
        );
        if !gop.found_existing {
            self.metadata_string_bytes.extend_from_slice(bytes);
            self.metadata_string_indices
                .push(u32::try_from(self.metadata_string_bytes.len()).unwrap());
        }
        MetadataString(u32::try_from(gop.index).unwrap())
    }

    // zig: Builder.zig:13420 metadataStringFromStrtabString
    pub fn metadata_string_from_strtab_string(&mut self, str: StrtabString) -> MetadataString {
        let bytes = str.slice(self).unwrap().to_vec();
        self.metadata_string(&bytes)
    }

    // zig: Builder.zig:13427 metadataStringFmt
    pub fn metadata_string_fmt(&mut self, fmt_args: std::fmt::Arguments<'_>) -> MetadataString {
        self.metadata_string_map.ensure_unused_capacity(1);
        self.metadata_string_indices.reserve(1);
        self.metadata_string_fmt_assume_capacity(fmt_args)
    }

    // zig: Builder.zig:13441 metadataStringFmtAssumeCapacity
    pub fn metadata_string_fmt_assume_capacity(
        &mut self,
        fmt_args: std::fmt::Arguments<'_>,
    ) -> MetadataString {
        std::fmt::Write::write_fmt(
            &mut MetadataStringBytesWriter(&mut self.metadata_string_bytes),
            fmt_args,
        )
        .unwrap();
        self.trailing_metadata_string_assume_capacity()
    }

    // zig: Builder.zig:13450 trailingMetadataString
    pub fn trailing_metadata_string(&mut self) -> MetadataString {
        self.metadata_string_indices.reserve(1);
        self.metadata_string_map.ensure_unused_capacity(1);
        self.trailing_metadata_string_assume_capacity()
    }

    // zig: Builder.zig:13456 trailingMetadataStringAssumeCapacity
    pub fn trailing_metadata_string_assume_capacity(&mut self) -> MetadataString {
        let start = *self.metadata_string_indices.last().unwrap() as usize;
        let indices = &self.metadata_string_indices;
        let string_bytes = &self.metadata_string_bytes;
        let bytes: &[u8] = &string_bytes[start..];
        assert!(!bytes.is_empty());
        let gop = self.metadata_string_map.get_or_put_assume_capacity_adapted(
            crate::intern::hash_of(bytes),
            |rhs_index| {
                let rhs_start = indices[rhs_index] as usize;
                let rhs_end = indices[rhs_index + 1] as usize;
                bytes == &string_bytes[rhs_start..rhs_end]
            },
        );
        if gop.found_existing {
            self.metadata_string_bytes.truncate(start);
        } else {
            self.metadata_string_indices
                .push(u32::try_from(self.metadata_string_bytes.len()).unwrap());
        }
        MetadataString(u32::try_from(gop.index).unwrap())
    }

    // zig: Builder.zig:13469 addNamedMetadata
    pub fn add_named_metadata(&mut self, name: String, operands: &[Metadata]) {
        self.metadata_extra.reserve(operands.len());
        self.metadata_named.reserve(1);
        self.add_named_metadata_assume_capacity(name, operands);
    }

    // zig: Builder.zig:13475 debugFile
    pub fn debug_file(
        &mut self,
        filename: Option<MetadataString>,
        directory: Option<MetadataString>,
    ) -> Metadata {
        self.ensure_unused_metadata_capacity::<MetadataFile>(1, 0);
        self.debug_file_assume_capacity(filename, directory)
    }

    // zig: Builder.zig:13484 debugCompileUnit
    pub fn debug_compile_unit(
        &mut self,
        file: Option<Metadata>,
        producer: Option<MetadataString>,
        enums: Option<Metadata>,
        globals: Option<Metadata>,
        options: MetadataCompileUnitOptions,
    ) -> Metadata {
        self.ensure_unused_metadata_capacity::<MetadataCompileUnit>(1, 0);
        self.debug_compile_unit_assume_capacity(file, producer, enums, globals, options)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn debug_subprogram(
        &mut self,
        file: Option<Metadata>,
        name: Option<MetadataString>,
        linkage_name: Option<MetadataString>,
        line: u32,
        scope_line: u32,
        ty: Option<Metadata>,
        options: MetadataSubprogramOptions,
        compile_unit: Option<Metadata>,
    ) -> Metadata {
        todo!("port: Builder.zig:13496 debugSubprogram")
    }

    // zig: Builder.zig:13520 debugLexicalBlock
    pub fn debug_lexical_block(
        &mut self,
        scope: Option<Metadata>,
        file: Option<Metadata>,
        line: u32,
        column: u32,
    ) -> Metadata {
        self.ensure_unused_metadata_capacity::<MetadataLexicalBlock>(1, 0);
        self.debug_lexical_block_assume_capacity(scope, file, line, column)
    }

    // zig: Builder.zig:13531 debugLocation
    pub fn debug_location(
        &mut self,
        line: u32,
        column: u32,
        scope: Metadata,
        inlined_at: Option<Metadata>,
    ) -> Metadata {
        self.ensure_unused_metadata_capacity::<MetadataLocation>(1, 0);
        self.debug_location_assume_capacity(line, column, scope, inlined_at)
    }

    // zig: Builder.zig:13542 debugBoolType
    pub fn debug_bool_type(&mut self, name: Option<MetadataString>, size_in_bits: u64) -> Metadata {
        self.ensure_unused_metadata_capacity::<MetadataBasicType>(1, 0);
        self.debug_bool_type_assume_capacity(name, size_in_bits)
    }

    // zig: Builder.zig:13551 debugUnsignedType
    pub fn debug_unsigned_type(
        &mut self,
        name: Option<MetadataString>,
        size_in_bits: u64,
    ) -> Metadata {
        self.ensure_unused_metadata_capacity::<MetadataBasicType>(1, 0);
        self.debug_unsigned_type_assume_capacity(name, size_in_bits)
    }

    // zig: Builder.zig:13560 debugSignedType
    pub fn debug_signed_type(
        &mut self,
        name: Option<MetadataString>,
        size_in_bits: u64,
    ) -> Metadata {
        self.ensure_unused_metadata_capacity::<MetadataBasicType>(1, 0);
        self.debug_signed_type_assume_capacity(name, size_in_bits)
    }

    // zig: Builder.zig:13569 debugFloatType
    pub fn debug_float_type(
        &mut self,
        name: Option<MetadataString>,
        size_in_bits: u64,
    ) -> Metadata {
        self.ensure_unused_metadata_capacity::<MetadataBasicType>(1, 0);
        self.debug_float_type_assume_capacity(name, size_in_bits)
    }

    // zig: Builder.zig:13578 debugForwardReference
    pub fn debug_forward_reference(&mut self) -> Metadata {
        self.metadata_forward_references.reserve(1);
        self.debug_forward_reference_assume_capacity()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn debug_struct_type(
        &mut self,
        name: Option<MetadataString>,
        file: Option<Metadata>,
        scope: Option<Metadata>,
        line: u32,
        underlying_type: Option<Metadata>,
        size_in_bits: u64,
        align_in_bits: u64,
        fields_tuple: Option<Metadata>,
    ) -> Metadata {
        todo!("port: Builder.zig:13583 debugStructType")
    }

    #[allow(clippy::too_many_arguments)]
    pub fn debug_union_type(
        &mut self,
        name: Option<MetadataString>,
        file: Option<Metadata>,
        scope: Option<Metadata>,
        line: u32,
        underlying_type: Option<Metadata>,
        size_in_bits: u64,
        align_in_bits: u64,
        fields_tuple: Option<Metadata>,
    ) -> Metadata {
        todo!("port: Builder.zig:13607 debugUnionType")
    }

    #[allow(clippy::too_many_arguments)]
    pub fn debug_enumeration_type(
        &mut self,
        name: Option<MetadataString>,
        file: Option<Metadata>,
        scope: Option<Metadata>,
        line: u32,
        underlying_type: Option<Metadata>,
        size_in_bits: u64,
        align_in_bits: u64,
        fields_tuple: Option<Metadata>,
    ) -> Metadata {
        todo!("port: Builder.zig:13631 debugEnumerationType")
    }

    #[allow(clippy::too_many_arguments)]
    pub fn debug_array_type(
        &mut self,
        name: Option<MetadataString>,
        file: Option<Metadata>,
        scope: Option<Metadata>,
        line: u32,
        underlying_type: Option<Metadata>,
        size_in_bits: u64,
        align_in_bits: u64,
        fields_tuple: Option<Metadata>,
    ) -> Metadata {
        todo!("port: Builder.zig:13655 debugArrayType")
    }

    #[allow(clippy::too_many_arguments)]
    pub fn debug_vector_type(
        &mut self,
        name: Option<MetadataString>,
        file: Option<Metadata>,
        scope: Option<Metadata>,
        line: u32,
        underlying_type: Option<Metadata>,
        size_in_bits: u64,
        align_in_bits: u64,
        fields_tuple: Option<Metadata>,
    ) -> Metadata {
        todo!("port: Builder.zig:13679 debugVectorType")
    }

    #[allow(clippy::too_many_arguments)]
    pub fn debug_pointer_type(
        &mut self,
        name: Option<MetadataString>,
        file: Option<Metadata>,
        scope: Option<Metadata>,
        line: u32,
        underlying_type: Option<Metadata>,
        size_in_bits: u64,
        align_in_bits: u64,
        offset_in_bits: u64,
    ) -> Metadata {
        todo!("port: Builder.zig:13703 debugPointerType")
    }

    #[allow(clippy::too_many_arguments)]
    pub fn debug_member_type(
        &mut self,
        name: Option<MetadataString>,
        file: Option<Metadata>,
        scope: Option<Metadata>,
        line: u32,
        underlying_type: Option<Metadata>,
        size_in_bits: u64,
        align_in_bits: u64,
        offset_in_bits: u64,
    ) -> Metadata {
        todo!("port: Builder.zig:13727 debugMemberType")
    }

    #[allow(clippy::too_many_arguments)]
    pub fn debug_typedef_type(
        &mut self,
        name: Option<MetadataString>,
        file: Option<Metadata>,
        scope: Option<Metadata>,
        line: u32,
        underlying_type: Option<Metadata>,
        size_in_bits: u64,
        align_in_bits: u64,
        offset_in_bits: u64,
    ) -> Metadata {
        todo!("port: Builder.zig:13751 debugTypedefType")
    }

    // zig: Builder.zig:13775 debugSubroutineType
    pub fn debug_subroutine_type(&mut self, types_tuple: Option<Metadata>) -> Metadata {
        self.ensure_unused_metadata_capacity::<MetadataSubroutineType>(1, 0);
        self.debug_subroutine_type_assume_capacity(types_tuple)
    }

    // zig: Builder.zig:13780 debugEnumerator
    pub fn debug_enumerator(
        &mut self,
        name: Option<MetadataString>,
        unsigned: bool,
        bit_width: u32,
        value: &num_bigint::BigInt,
    ) -> Metadata {
        let positive = value.sign() != num_bigint::Sign::Minus;
        assert!(!unsigned || positive);
        self.ensure_unused_metadata_capacity::<MetadataEnumerator>(1, 0);
        // `std.math.big.int.Const` keeps at least one limb (zero is `[0]`).
        let limbs_len = value.magnitude().iter_u64_digits().len().max(1);
        self.metadata_limbs.reserve(limbs_len);
        self.debug_enumerator_assume_capacity(name, unsigned, bit_width, value)
    }

    // zig: Builder.zig:13793 debugSubrange
    pub fn debug_subrange(
        &mut self,
        lower_bound: Option<Metadata>,
        count: Option<Metadata>,
    ) -> Metadata {
        self.ensure_unused_metadata_capacity::<MetadataSubrange>(1, 0);
        self.debug_subrange_assume_capacity(lower_bound, count)
    }

    // zig: Builder.zig:13802 debugExpression
    pub fn debug_expression(&mut self, elements: &[u32]) -> Metadata {
        self.ensure_unused_metadata_capacity::<MetadataExpression>(1, elements.len());
        self.debug_expression_assume_capacity(elements)
    }

    // zig: Builder.zig:13807 metadataTuple
    pub fn metadata_tuple(&mut self, elements: &[Metadata]) -> Metadata {
        // `@ptrCast` to `[]const Metadata.Optional`: bit 31 of a `Metadata` is
        // zero, which is `is_none = false`.
        let optionals: Vec<MetadataOptional> = elements
            .iter()
            .map(|element| element.to_optional())
            .collect();
        self.metadata_tuple_optionals(&optionals)
    }

    // zig: Builder.zig:13811 metadataTupleOptionals
    pub fn metadata_tuple_optionals(&mut self, elements: &[MetadataOptional]) -> Metadata {
        self.ensure_unused_metadata_capacity::<MetadataTuple>(1, elements.len());
        self.metadata_tuple_optionals_assume_capacity(elements)
    }

    // zig: Builder.zig:13819 debugLocalVar
    pub fn debug_local_var(
        &mut self,
        name: Option<MetadataString>,
        file: Option<Metadata>,
        scope: Option<Metadata>,
        line: u32,
        ty: Option<Metadata>,
    ) -> Metadata {
        self.ensure_unused_metadata_capacity::<MetadataLocalVar>(1, 0);
        self.debug_local_var_assume_capacity(name, file, scope, line, ty)
    }

    // zig: Builder.zig:13831 debugParameter
    pub fn debug_parameter(
        &mut self,
        name: Option<MetadataString>,
        file: Option<Metadata>,
        scope: Option<Metadata>,
        line: u32,
        ty: Option<Metadata>,
        arg_no: u32,
    ) -> Metadata {
        self.ensure_unused_metadata_capacity::<MetadataParameter>(1, 0);
        self.debug_parameter_assume_capacity(name, file, scope, line, ty, arg_no)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn debug_global_var(
        &mut self,
        name: Option<MetadataString>,
        linkage_name: Option<MetadataString>,
        file: Option<Metadata>,
        scope: Option<Metadata>,
        line: u32,
        ty: Option<Metadata>,
        variable: VariableIndex,
        options: MetadataGlobalVarOptions,
    ) -> Metadata {
        todo!("port: Builder.zig:13844 debugGlobalVar")
    }

    // zig: Builder.zig:13868 debugGlobalVarExpression
    pub fn debug_global_var_expression(
        &mut self,
        variable: Option<Metadata>,
        expression: Option<Metadata>,
    ) -> Metadata {
        self.ensure_unused_metadata_capacity::<MetadataGlobalVarExpression>(1, 0);
        self.debug_global_var_expression_assume_capacity(variable, expression)
    }

    // zig: Builder.zig:13877 metadataConstant
    pub fn metadata_constant(&mut self, value: Constant) -> Metadata {
        self.ensure_unused_metadata_capacity::<NoExtra>(1, 0);
        self.metadata_constant_assume_capacity(value)
    }

    /// Resolves the given forward reference to the given value (which is not itself a forward
    /// reference). If the forward reference is already resolved, its target is replaced.
    // zig: Builder.zig:13884 resolveDebugForwardReference
    pub fn resolve_debug_forward_reference(&mut self, fwd_ref: Metadata, value: Metadata) {
        assert!(fwd_ref.kind == MetadataKind::Forward);
        assert!(value.kind != MetadataKind::Forward);
        self.metadata_forward_references[fwd_ref.index as usize] = value.to_optional();
    }

    // zig: Builder.zig:13890 metadataSimpleAssumeCapacity
    pub(crate) fn metadata_simple_assume_capacity<T: ExtraData + Eq + std::hash::Hash>(
        &mut self,
        tag: MetadataTag,
        value: T,
    ) -> Metadata {
        let hash = crate::intern::hash_of(&(tag, value));
        let found = self.metadata_map.get_index_adapted(hash, |rhs_index| {
            if tag != self.metadata_items[rhs_index].tag {
                return false;
            }
            let rhs_data = self.metadata_items[rhs_index].data;
            let rhs_extra = self.metadata_extra_data::<T>(rhs_data);
            value == rhs_extra
        });
        let index = match found {
            Some(index) => index,
            None => {
                let index = self.metadata_map.put_new_assume_capacity(hash);
                assert!(index == self.metadata_items.len());
                let data = self.add_metadata_extra_assume_capacity(value);
                self.metadata_items.push(MetadataItem { tag, data });
                index
            }
        };
        Metadata {
            index: u32::try_from(index).unwrap(),
            kind: MetadataKind::Node,
        }
    }

    // zig: Builder.zig:13929 metadataDistinctAssumeCapacity
    pub(crate) fn metadata_distinct_assume_capacity<T: ExtraData>(
        &mut self,
        tag: MetadataTag,
        value: T,
    ) -> Metadata {
        let index = self.metadata_items.len();
        let _ = self.metadata_map.add_one_unindexed_assume_capacity();
        let data = self.add_metadata_extra_assume_capacity(value);
        self.metadata_items.push(MetadataItem { tag, data });
        Metadata {
            index: u32::try_from(index).unwrap(),
            kind: MetadataKind::Node,
        }
    }

    // zig: Builder.zig:13939 addNamedMetadataAssumeCapacity
    pub(crate) fn add_named_metadata_assume_capacity(
        &mut self,
        name: String,
        operands: &[Metadata],
    ) {
        assert!(name != String::NONE);
        let extra_index = u32::try_from(self.metadata_extra.len()).unwrap();
        self.metadata_extra
            .extend(operands.iter().map(|operand| operand.to_bits()));

        let _ = self.metadata_named.insert(
            name,
            MetadataNamedValue {
                index: extra_index,
                len: u32::try_from(operands.len()).unwrap(),
            },
        );
    }

    // zig: Builder.zig:13951 debugFileAssumeCapacity
    pub(crate) fn debug_file_assume_capacity(
        &mut self,
        filename: Option<MetadataString>,
        directory: Option<MetadataString>,
    ) -> Metadata {
        assert!(!self.strip);
        self.metadata_simple_assume_capacity(
            MetadataTag::File,
            MetadataFile {
                filename: MetadataStringOptional::wrap(filename),
                directory: MetadataStringOptional::wrap(directory),
            },
        )
    }

    pub fn debug_compile_unit_assume_capacity(
        &mut self,
        file: Option<Metadata>,
        producer: Option<MetadataString>,
        enums: Option<Metadata>,
        globals: Option<Metadata>,
        options: MetadataCompileUnitOptions,
    ) -> Metadata {
        todo!("port: Builder.zig:13963 debugCompileUnitAssumeCapacity")
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn debug_subprogram_assume_capacity(
        &mut self,
        file: Option<Metadata>,
        name: Option<MetadataString>,
        linkage_name: Option<MetadataString>,
        line: u32,
        scope_line: u32,
        ty: Option<Metadata>,
        options: MetadataSubprogramOptions,
        compile_unit: Option<Metadata>,
    ) -> Metadata {
        todo!("port: Builder.zig:13983 debugSubprogramAssumeCapacity")
    }

    // zig: Builder.zig:14009 debugLexicalBlockAssumeCapacity
    pub(crate) fn debug_lexical_block_assume_capacity(
        &mut self,
        scope: Option<Metadata>,
        file: Option<Metadata>,
        line: u32,
        column: u32,
    ) -> Metadata {
        assert!(!self.strip);
        self.metadata_simple_assume_capacity(
            MetadataTag::LexicalBlock,
            MetadataLexicalBlock {
                scope: MetadataOptional::wrap(scope),
                file: MetadataOptional::wrap(file),
                line,
                column,
            },
        )
    }

    // zig: Builder.zig:14025 debugLocationAssumeCapacity
    pub(crate) fn debug_location_assume_capacity(
        &mut self,
        line: u32,
        column: u32,
        scope: Metadata,
        inlined_at: Option<Metadata>,
    ) -> Metadata {
        assert!(!self.strip);
        self.metadata_simple_assume_capacity(
            MetadataTag::Location,
            MetadataLocation {
                line,
                column,
                scope,
                inlined_at: MetadataOptional::wrap(inlined_at),
            },
        )
    }

    // zig: Builder.zig:14041 debugBoolTypeAssumeCapacity
    pub(crate) fn debug_bool_type_assume_capacity(
        &mut self,
        name: Option<MetadataString>,
        size_in_bits: u64,
    ) -> Metadata {
        assert!(!self.strip);
        self.metadata_simple_assume_capacity(
            MetadataTag::BasicBoolType,
            MetadataBasicType {
                name: MetadataStringOptional::wrap(name),
                size_in_bits_lo: size_in_bits as u32,
                size_in_bits_hi: (size_in_bits >> 32) as u32,
            },
        )
    }

    // zig: Builder.zig:14050 debugUnsignedTypeAssumeCapacity
    pub(crate) fn debug_unsigned_type_assume_capacity(
        &mut self,
        name: Option<MetadataString>,
        size_in_bits: u64,
    ) -> Metadata {
        assert!(!self.strip);
        self.metadata_simple_assume_capacity(
            MetadataTag::BasicUnsignedType,
            MetadataBasicType {
                name: MetadataStringOptional::wrap(name),
                size_in_bits_lo: size_in_bits as u32,
                size_in_bits_hi: (size_in_bits >> 32) as u32,
            },
        )
    }

    // zig: Builder.zig:14059 debugSignedTypeAssumeCapacity
    pub(crate) fn debug_signed_type_assume_capacity(
        &mut self,
        name: Option<MetadataString>,
        size_in_bits: u64,
    ) -> Metadata {
        assert!(!self.strip);
        self.metadata_simple_assume_capacity(
            MetadataTag::BasicSignedType,
            MetadataBasicType {
                name: MetadataStringOptional::wrap(name),
                size_in_bits_lo: size_in_bits as u32,
                size_in_bits_hi: (size_in_bits >> 32) as u32,
            },
        )
    }

    // zig: Builder.zig:14068 debugFloatTypeAssumeCapacity
    pub(crate) fn debug_float_type_assume_capacity(
        &mut self,
        name: Option<MetadataString>,
        size_in_bits: u64,
    ) -> Metadata {
        assert!(!self.strip);
        self.metadata_simple_assume_capacity(
            MetadataTag::BasicFloatType,
            MetadataBasicType {
                name: MetadataStringOptional::wrap(name),
                size_in_bits_lo: size_in_bits as u32,
                size_in_bits_hi: (size_in_bits >> 32) as u32,
            },
        )
    }

    // zig: Builder.zig:14077 debugForwardReferenceAssumeCapacity
    pub(crate) fn debug_forward_reference_assume_capacity(&mut self) -> Metadata {
        assert!(!self.strip);
        let index = self.metadata_forward_references.len();
        self.metadata_forward_references
            .push(MetadataOptional::NONE);
        Metadata {
            index: u32::try_from(index).unwrap(),
            kind: MetadataKind::Forward,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn debug_struct_type_assume_capacity(
        &mut self,
        name: Option<MetadataString>,
        file: Option<Metadata>,
        scope: Option<Metadata>,
        line: u32,
        underlying_type: Option<Metadata>,
        size_in_bits: u64,
        align_in_bits: u64,
        fields_tuple: Option<Metadata>,
    ) -> Metadata {
        todo!("port: Builder.zig:14084 debugStructTypeAssumeCapacity")
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn debug_union_type_assume_capacity(
        &mut self,
        name: Option<MetadataString>,
        file: Option<Metadata>,
        scope: Option<Metadata>,
        line: u32,
        underlying_type: Option<Metadata>,
        size_in_bits: u64,
        align_in_bits: u64,
        fields_tuple: Option<Metadata>,
    ) -> Metadata {
        todo!("port: Builder.zig:14109 debugUnionTypeAssumeCapacity")
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn debug_enumeration_type_assume_capacity(
        &mut self,
        name: Option<MetadataString>,
        file: Option<Metadata>,
        scope: Option<Metadata>,
        line: u32,
        underlying_type: Option<Metadata>,
        size_in_bits: u64,
        align_in_bits: u64,
        fields_tuple: Option<Metadata>,
    ) -> Metadata {
        todo!("port: Builder.zig:14134 debugEnumerationTypeAssumeCapacity")
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn debug_array_type_assume_capacity(
        &mut self,
        name: Option<MetadataString>,
        file: Option<Metadata>,
        scope: Option<Metadata>,
        line: u32,
        underlying_type: Option<Metadata>,
        size_in_bits: u64,
        align_in_bits: u64,
        fields_tuple: Option<Metadata>,
    ) -> Metadata {
        todo!("port: Builder.zig:14159 debugArrayTypeAssumeCapacity")
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn debug_vector_type_assume_capacity(
        &mut self,
        name: Option<MetadataString>,
        file: Option<Metadata>,
        scope: Option<Metadata>,
        line: u32,
        underlying_type: Option<Metadata>,
        size_in_bits: u64,
        align_in_bits: u64,
        fields_tuple: Option<Metadata>,
    ) -> Metadata {
        todo!("port: Builder.zig:14184 debugVectorTypeAssumeCapacity")
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn debug_composite_type_assume_capacity(
        &mut self,
        tag: MetadataTag,
        name: Option<MetadataString>,
        file: Option<Metadata>,
        scope: Option<Metadata>,
        line: u32,
        underlying_type: Option<Metadata>,
        size_in_bits: u64,
        align_in_bits: u64,
        fields_tuple: Option<Metadata>,
    ) -> Metadata {
        todo!("port: Builder.zig:14209 debugCompositeTypeAssumeCapacity")
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn debug_pointer_type_assume_capacity(
        &mut self,
        name: Option<MetadataString>,
        file: Option<Metadata>,
        scope: Option<Metadata>,
        line: u32,
        underlying_type: Option<Metadata>,
        size_in_bits: u64,
        align_in_bits: u64,
        offset_in_bits: u64,
    ) -> Metadata {
        todo!("port: Builder.zig:14236 debugPointerTypeAssumeCapacity")
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn debug_member_type_assume_capacity(
        &mut self,
        name: Option<MetadataString>,
        file: Option<Metadata>,
        scope: Option<Metadata>,
        line: u32,
        underlying_type: Option<Metadata>,
        size_in_bits: u64,
        align_in_bits: u64,
        offset_in_bits: u64,
    ) -> Metadata {
        todo!("port: Builder.zig:14263 debugMemberTypeAssumeCapacity")
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn debug_typedef_type_assume_capacity(
        &mut self,
        name: Option<MetadataString>,
        file: Option<Metadata>,
        scope: Option<Metadata>,
        line: u32,
        underlying_type: Option<Metadata>,
        size_in_bits: u64,
        align_in_bits: u64,
        offset_in_bits: u64,
    ) -> Metadata {
        todo!("port: Builder.zig:14290 debugTypedefTypeAssumeCapacity")
    }

    // zig: Builder.zig:14317 debugSubroutineTypeAssumeCapacity
    pub(crate) fn debug_subroutine_type_assume_capacity(
        &mut self,
        types_tuple: Option<Metadata>,
    ) -> Metadata {
        assert!(!self.strip);
        self.metadata_simple_assume_capacity(
            MetadataTag::SubroutineType,
            MetadataSubroutineType {
                types_tuple: MetadataOptional::wrap(types_tuple),
            },
        )
    }

    pub(crate) fn debug_enumerator_assume_capacity(
        &mut self,
        name: Option<MetadataString>,
        unsigned: bool,
        bit_width: u32,
        value: &num_bigint::BigInt,
    ) -> Metadata {
        todo!("port: Builder.zig:14324 debugEnumeratorAssumeCapacity")
    }

    // zig: Builder.zig:14397 debugSubrangeAssumeCapacity
    pub(crate) fn debug_subrange_assume_capacity(
        &mut self,
        lower_bound: Option<Metadata>,
        count: Option<Metadata>,
    ) -> Metadata {
        assert!(!self.strip);
        self.metadata_simple_assume_capacity(
            MetadataTag::Subrange,
            MetadataSubrange {
                lower_bound: MetadataOptional::wrap(lower_bound),
                count: MetadataOptional::wrap(count),
            },
        )
    }

    pub(crate) fn debug_expression_assume_capacity(&mut self, elements: &[u32]) -> Metadata {
        todo!("port: Builder.zig:14405 debugExpressionAssumeCapacity")
    }

    // zig: Builder.zig:14451 metadataTupleOptionalsAssumeCapacity
    pub(crate) fn metadata_tuple_optionals_assume_capacity(
        &mut self,
        elements: &[MetadataOptional],
    ) -> Metadata {
        let hash = crate::intern::hash_of(&(MetadataTag::Tuple, elements));
        let found = self.metadata_map.get_index_adapted(hash, |rhs_index| {
            if MetadataTag::Tuple != self.metadata_items[rhs_index].tag {
                return false;
            }
            let rhs_data = self.metadata_items[rhs_index].data;
            let mut rhs_extra = self.metadata_extra_data_trail::<MetadataTuple>(rhs_data);
            let rhs_elements: Vec<MetadataOptional> =
                rhs_extra.trail.next(rhs_extra.data.elements_len, self);
            elements == rhs_elements.as_slice()
        });
        let index = match found {
            Some(index) => index,
            None => {
                let index = self.metadata_map.put_new_assume_capacity(hash);
                assert!(index == self.metadata_items.len());
                let data = self.add_metadata_extra_assume_capacity(MetadataTuple {
                    elements_len: u32::try_from(elements.len()).unwrap(),
                });
                self.metadata_items.push(MetadataItem {
                    tag: MetadataTag::Tuple,
                    data,
                });
                self.metadata_extra
                    .extend(elements.iter().map(|element| element.to_bits()));
                index
            }
        };
        Metadata {
            index: u32::try_from(index).unwrap(),
            kind: MetadataKind::Node,
        }
    }

    pub(crate) fn debug_local_var_assume_capacity(
        &mut self,
        name: Option<MetadataString>,
        file: Option<Metadata>,
        scope: Option<Metadata>,
        line: u32,
        ty: Option<Metadata>,
    ) -> Metadata {
        todo!("port: Builder.zig:14494 debugLocalVarAssumeCapacity")
    }

    pub(crate) fn debug_parameter_assume_capacity(
        &mut self,
        name: Option<MetadataString>,
        file: Option<Metadata>,
        scope: Option<Metadata>,
        line: u32,
        ty: Option<Metadata>,
        arg_no: u32,
    ) -> Metadata {
        todo!("port: Builder.zig:14512 debugParameterAssumeCapacity")
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn debug_global_var_assume_capacity(
        &mut self,
        name: Option<MetadataString>,
        linkage_name: Option<MetadataString>,
        file: Option<Metadata>,
        scope: Option<Metadata>,
        line: u32,
        ty: Option<Metadata>,
        variable: VariableIndex,
        options: MetadataGlobalVarOptions,
    ) -> Metadata {
        todo!("port: Builder.zig:14532 debugGlobalVarAssumeCapacity")
    }

    // zig: Builder.zig:14558 debugGlobalVarExpressionAssumeCapacity
    pub(crate) fn debug_global_var_expression_assume_capacity(
        &mut self,
        variable: Option<Metadata>,
        expression: Option<Metadata>,
    ) -> Metadata {
        assert!(!self.strip);
        self.metadata_simple_assume_capacity(
            MetadataTag::GlobalVarExpression,
            MetadataGlobalVarExpression {
                variable: MetadataOptional::wrap(variable),
                expression: MetadataOptional::wrap(expression),
            },
        )
    }

    pub(crate) fn metadata_constant_assume_capacity(&mut self, constant: Constant) -> Metadata {
        todo!("port: Builder.zig:14570 metadataConstantAssumeCapacity")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_layout() {
        let metadata = Metadata {
            index: 5,
            kind: MetadataKind::Local,
        };
        assert_eq!(Metadata::BITS, 31);
        assert_eq!(metadata.to_bits(), 5 | 3 << 29);
        assert_eq!(Metadata::from_bits(5 | 3 << 29), metadata);
        assert_eq!(Metadata::EMPTY_TUPLE.to_bits(), 1 << 29);
        assert_eq!(metadata.to_value(), Value((1 << 31) + (5 | 3 << 29)));
    }

    #[test]
    fn metadata_optional_layout() {
        let optional = MetadataOptional {
            index: 7,
            kind: MetadataKind::Forward,
            is_none: true,
        };
        assert_eq!(MetadataOptional::BITS, 32);
        assert_eq!(optional.to_bits(), 7 | 2 << 29 | 1 << 31);
        assert_eq!(MetadataOptional::from_bits(7 | 2 << 29 | 1 << 31), optional);
        assert_eq!(MetadataOptional::NONE.to_bits(), 0x8000_0000);
        assert_eq!(
            MetadataStringOptional::NONE.0,
            MetadataOptional::NONE.to_bits()
        );
        assert_eq!(
            MetadataOptional::EMPTY_TUPLE.to_bits(),
            Metadata::EMPTY_TUPLE.to_bits()
        );
        let m = Metadata {
            index: 9,
            kind: MetadataKind::Node,
        };
        assert_eq!(m.to_optional().to_bits(), m.to_bits());
        assert_eq!(MetadataOptional::wrap(Some(m)).unwrap(), Some(m));
        assert_eq!(MetadataOptional::wrap(None).unwrap(), None);
        assert_eq!(MetadataOptional::NONE.to_value(), Value::NONE);
    }

    #[test]
    fn metadata_string_optional_round_trip() {
        let s = MetadataString(42);
        assert_eq!(MetadataStringOptional::wrap(Some(s)).unwrap(), Some(s));
        assert_eq!(MetadataStringOptional::NONE.unwrap(), None);
        assert_eq!(
            s.to_metadata(),
            Metadata {
                index: 42,
                kind: MetadataKind::String
            }
        );
        assert_eq!(s.to_metadata().to_string(), s);
        assert_eq!(s.to_optional().to_metadata(), s.to_metadata().to_optional());
        assert_eq!(
            MetadataStringOptional::NONE.to_metadata(),
            MetadataOptional::NONE
        );
    }

    #[test]
    fn di_flags_layout() {
        assert_eq!(MetadataDIFlags::BITS, 32);
        let flags = MetadataDIFlags {
            visibility: MetadataDIFlagsVisibility::Public,
            fwd_decl: true,
            virtual_: true,
            inheritance: MetadataDIFlagsInheritance::VirtualInheritance,
            reserved_bit21: 1,
            all_calls_described: true,
            unused: 2,
            ..MetadataDIFlags::default()
        };
        let bits = 3 | 1 << 2 | 1 << 5 | 3 << 16 | 1 << 21 | 1 << 29 | 2 << 30;
        assert_eq!(flags.to_bits(), bits);
        assert_eq!(MetadataDIFlags::from_bits(bits), flags);
        let flags = MetadataDIFlags {
            apple_block: true,
            reserved_bit4: 1,
            artificial: true,
            explicit: true,
            prototyped: true,
            objc_class_complete: true,
            object_pointer: true,
            vector: true,
            static_member: true,
            l_value_reference: true,
            r_value_reference: true,
            export_symbols: true,
            ..MetadataDIFlags::default()
        };
        assert_eq!(flags.to_bits(), 0b1111_1111_1101_1000);
        let flags = MetadataDIFlags {
            introduced_virtual: true,
            bit_field: true,
            no_return: true,
            type_passby_value: true,
            type_passby_reference: true,
            enum_class: true,
            thunk: true,
            non_trivial: true,
            big_endian: true,
            little_endian: true,
            ..MetadataDIFlags::default()
        };
        assert_eq!(flags.to_bits(), 0b0001_1111_1101_1100 << 16);
    }

    #[test]
    fn di_flags_format() {
        assert_eq!(MetadataDIFlags::default().to_string(), "0");
        let flags = MetadataDIFlags {
            visibility: MetadataDIFlagsVisibility::Private,
            prototyped: true,
            inheritance: MetadataDIFlagsInheritance::SingleInheritance,
            ..MetadataDIFlags::default()
        };
        assert_eq!(
            flags.to_string(),
            "DIFlagPrivate | DIFlagPrototyped | DIFlagSingleInheritance"
        );
    }

    #[test]
    fn disp_flags_layout() {
        assert_eq!(MetadataSubprogramDISPFlags::BITS, 32);
        let flags = MetadataSubprogramDISPFlags {
            virtuality: MetadataSubprogramDISPFlagsVirtuality::PureVirtual,
            definition: true,
            reserved_bit10: 1,
            obj_c_direct: true,
            unused: 0xa_bcde,
            ..MetadataSubprogramDISPFlags::default()
        };
        let bits = 2 | 1 << 3 | 1 << 10 | 1 << 11 | 0xa_bcde << 12;
        assert_eq!(flags.to_bits(), bits);
        assert_eq!(MetadataSubprogramDISPFlags::from_bits(bits), flags);
        let flags = MetadataSubprogramDISPFlags {
            local_to_unit: true,
            optimized: true,
            pure: true,
            elemental: true,
            recursive: true,
            main_subprogram: true,
            deleted: true,
            ..MetadataSubprogramDISPFlags::default()
        };
        assert_eq!(flags.to_bits(), 0b11_1111_0100);
    }

    #[test]
    fn disp_flags_format() {
        assert_eq!(MetadataSubprogramDISPFlags::default().to_string(), "0");
        let flags = MetadataSubprogramDISPFlags {
            local_to_unit: true,
            definition: true,
            optimized: true,
            ..MetadataSubprogramDISPFlags::default()
        };
        assert_eq!(
            flags.to_string(),
            "DISPFlagLocalToUnit | DISPFlagDefinition | DISPFlagOptimized"
        );
    }

    #[test]
    fn metadata_tag_values() {
        assert_eq!(MetadataTag::ALL.len(), 38);
        assert_eq!(MetadataTag::Constant as u8, 37);
        assert_eq!(
            MetadataTag::SubprogramOptimizedLocalDefinition.name(),
            "subprogram optimized local definition"
        );
        assert!(MetadataTag::Expression.is_inline());
        assert!(MetadataTag::Constant.is_inline());
        assert!(!MetadataTag::Tuple.is_inline());
        for (index, tag) in MetadataTag::ALL.iter().enumerate() {
            assert_eq!(*tag as usize, index);
        }
    }

    #[test]
    fn composite_type_extra_round_trip() {
        let composite = MetadataCompositeType {
            name: MetadataStringOptional(3),
            file: MetadataOptional::NONE,
            scope: Metadata {
                index: 4,
                kind: MetadataKind::Node,
            }
            .to_optional(),
            line: 17,
            underlying_type: MetadataOptional::NONE,
            size_in_bits_lo: 64,
            size_in_bits_hi: 1,
            align_in_bits_lo: 8,
            align_in_bits_hi: 0,
            fields_tuple: Metadata::EMPTY_TUPLE.to_optional(),
        };
        assert_eq!(MetadataCompositeType::LEN, 10);
        let mut extra = vec![0xdead];
        let index = crate::intern::add_extra(&mut extra, &composite);
        assert_eq!(index, 1);
        assert_eq!(
            extra,
            [
                0xdead,
                3,
                0x8000_0000,
                4 | 1 << 29,
                17,
                0x8000_0000,
                64,
                1,
                8,
                0,
                1 << 29
            ]
        );
        let result = crate::intern::extra_data_trail::<MetadataCompositeType>(&extra, index);
        assert_eq!(result.data, composite);
        assert_eq!(result.trail.index, 11);
        assert_eq!(composite.bit_size(), (1 << 32) | 64);
        assert_eq!(composite.bit_align(), 8);
    }

    #[test]
    fn subprogram_extra_bitcasts_di_flags() {
        let di_flags = MetadataDIFlags {
            prototyped: true,
            ..MetadataDIFlags::default()
        };
        let subprogram = MetadataSubprogram {
            file: MetadataOptional::NONE,
            name: MetadataStringOptional(1),
            linkage_name: MetadataStringOptional::NONE,
            line: 2,
            scope_line: 3,
            ty: MetadataOptional::NONE,
            di_flags,
            compile_unit: MetadataOptional::NONE,
        };
        let mut extra = Vec::new();
        crate::intern::add_extra(&mut extra, &subprogram);
        assert_eq!(extra[6], 1 << 8);
        assert_eq!(
            crate::intern::extra_data_trail::<MetadataSubprogram>(&extra, 0).data,
            subprogram
        );
    }
}
