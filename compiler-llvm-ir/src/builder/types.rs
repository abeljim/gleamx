//! LLVM types: `Type` and the type constructors (Builder.zig 998-1843, 10233-10307, 12036-12380).
//!
//! Ported from the Zig compiler's `lib/std/zig/llvm/Builder.zig` (Zig 0.17.1),
//! https://codeberg.org/ziglang/zig, MIT licensed. See `UPSTREAM.md`.

use super::*;

/// `Type`: an index into `Builder.type_items`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(transparent)]
pub struct Type(pub u32);

impl Type {
    pub const VOID: Type = Type(0);
    pub const HALF: Type = Type(1);
    pub const BFLOAT: Type = Type(2);
    pub const FLOAT: Type = Type(3);
    pub const DOUBLE: Type = Type(4);
    pub const FP128: Type = Type(5);
    pub const X86_FP80: Type = Type(6);
    pub const PPC_FP128: Type = Type(7);
    pub const X86_AMX: Type = Type(8);
    pub const X86_MMX: Type = Type(9);
    pub const LABEL: Type = Type(10);
    pub const TOKEN: Type = Type(11);
    pub const METADATA: Type = Type(12);

    pub const I1: Type = Type(13);
    pub const I8: Type = Type(14);
    pub const I16: Type = Type(15);
    pub const I29: Type = Type(16);
    pub const I32: Type = Type(17);
    pub const I64: Type = Type(18);
    pub const I80: Type = Type(19);
    pub const I128: Type = Type(20);
    pub const PTR: Type = Type(21);
    pub const PTR_ADDRSPACE_4: Type = Type(22);

    pub const NONE: Type = Type(u32::MAX);

    /// The named tags other than `none`, with their Zig tag text, in
    /// declaration order (`@typeInfo(Type).@"enum".field_names`).
    pub const NAMED: &'static [(Type, &'static str)] = &[
        (Type::VOID, "void"),
        (Type::HALF, "half"),
        (Type::BFLOAT, "bfloat"),
        (Type::FLOAT, "float"),
        (Type::DOUBLE, "double"),
        (Type::FP128, "fp128"),
        (Type::X86_FP80, "x86_fp80"),
        (Type::PPC_FP128, "ppc_fp128"),
        (Type::X86_AMX, "x86_amx"),
        (Type::X86_MMX, "x86_mmx"),
        (Type::LABEL, "label"),
        (Type::TOKEN, "token"),
        (Type::METADATA, "metadata"),
        (Type::I1, "i1"),
        (Type::I8, "i8"),
        (Type::I16, "i16"),
        (Type::I29, "i29"),
        (Type::I32, "i32"),
        (Type::I64, "i64"),
        (Type::I80, "i80"),
        (Type::I128, "i128"),
        (Type::PTR, "ptr"),
        (Type::PTR_ADDRSPACE_4, "ptr addrspace(4)"),
    ];
}

crate::impl_extra_word_newtype!(Type);
crate::impl_packed_newtype!(Type => 32);

impl Type {
    pub const PTR_AMDGPU_CONSTANT: Type = Type::PTR_ADDRSPACE_4;
}

crate::zig_enum! {
    /// `Type.Tag`.
    pub enum TypeTag: u8, bits = 4 {
        Simple = 0 => "simple",
        Function = 1 => "function",
        VarargFunction = 2 => "vararg_function",
        Integer = 3 => "integer",
        Pointer = 4 => "pointer",
        Target = 5 => "target",
        Vector = 6 => "vector",
        ScalableVector = 7 => "scalable_vector",
        SmallArray = 8 => "small_array",
        Array = 9 => "array",
        Structure = 10 => "structure",
        PackedStructure = 11 => "packed_structure",
        NamedStructure = 12 => "named_structure",
    }
}

/// `Type.Simple.Code`.
pub(crate) type TypeSimpleCode = crate::ir::ModuleBlockTypeBlockCode;

crate::zig_enum! {
    /// `Type.Simple`: the values are the `ir.ModuleBlock.TypeBlock.Code` of each
    /// simple type.
    pub enum TypeSimple: u8, bits = 5 {
        /// `Code.VOID`
        Void = TypeSimpleCode::Void as u8 => "void",
        /// `Code.HALF`
        Half = TypeSimpleCode::Half as u8 => "half",
        /// `Code.BFLOAT`
        Bfloat = TypeSimpleCode::Bfloat as u8 => "bfloat",
        /// `Code.FLOAT`
        Float = TypeSimpleCode::Float as u8 => "float",
        /// `Code.DOUBLE`
        Double = TypeSimpleCode::Double as u8 => "double",
        /// `Code.FP128`
        Fp128 = TypeSimpleCode::Fp128 as u8 => "fp128",
        /// `Code.X86_FP80`
        X86Fp80 = TypeSimpleCode::X86Fp80 as u8 => "x86_fp80",
        /// `Code.PPC_FP128`
        PpcFp128 = TypeSimpleCode::PpcFp128 as u8 => "ppc_fp128",
        /// `Code.X86_AMX`
        X86Amx = TypeSimpleCode::X86Amx as u8 => "x86_amx",
        /// `Code.X86_MMX`
        X86Mmx = TypeSimpleCode::X86Mmx as u8 => "x86_mmx",
        /// `Code.LABEL`
        Label = TypeSimpleCode::Label as u8 => "label",
        /// `Code.TOKEN`
        Token = TypeSimpleCode::Token as u8 => "token",
        /// `Code.METADATA`
        Metadata = TypeSimpleCode::Metadata as u8 => "metadata",
    }
}

crate::extra_data! {
    /// `Type.Function`.
    pub struct TypeFunction {
        pub ret: Type,
        pub params_len: u32,
        //params: [params_len]Value,
    }
}

crate::zig_enum! {
    /// `Type.Function.Kind`.
    pub enum TypeFunctionKind: u8, bits = 1 {
        Normal = 0 => "normal",
        Vararg = 1 => "vararg",
    }
}

crate::extra_data! {
    /// `Type.Target`.
    pub struct TypeTarget {
        pub name: String,
        pub types_len: u32,
        pub ints_len: u32,
        //types: [types_len]Type,
        //ints: [ints_len]u32,
    }
}

crate::extra_data! {
    /// `Type.Vector`.
    pub struct TypeVector {
        pub len: u32,
        pub child: Type,
    }
}

impl TypeVector {
    // zig: Builder.zig:1083 length
    pub(crate) fn length(self) -> u32 {
        self.len
    }
}

crate::zig_enum! {
    /// `Type.Vector.Kind`.
    pub enum TypeVectorKind: u8, bits = 1 {
        Normal = 0 => "normal",
        Scalable = 1 => "scalable",
    }
}

crate::extra_data! {
    /// `Type.Array`.
    pub struct TypeArray {
        pub len_lo: u32,
        pub len_hi: u32,
        pub child: Type,
    }
}

impl TypeArray {
    // zig: Builder.zig:1095 length
    pub(crate) fn length(self) -> u64 {
        (self.len_hi as u64) << 32 | self.len_lo as u64
    }
}

crate::extra_data! {
    /// `Type.Structure`.
    pub struct TypeStructure {
        pub fields_len: u32,
        //fields: [fields_len]Type,
    }
}

crate::zig_enum! {
    /// `Type.Structure.Kind`.
    pub enum TypeStructureKind: u8, bits = 1 {
        Normal = 0 => "normal",
        Packed = 1 => "packed",
    }
}

crate::extra_data! {
    /// `Type.NamedStructure`.
    pub struct TypeNamedStructure {
        pub id: String,
        pub body: Type,
    }
}

crate::packed_struct! {
    /// `Type.Item`.
    pub struct TypeItem: u32 {
        pub tag: TypeTag,
        pub data: TypeItemExtraIndex => 28,
    }
}

/// `Type.Item.ExtraIndex` (`u28`).
pub type TypeItemExtraIndex = u32;

/// `Type.FormatData`.
#[derive(Clone, Copy)]
pub struct TypeFormatData<'a> {
    pub type_: Type,
    pub builder: &'a Builder,
    pub mode: TypeFormatDataMode,
}

crate::zig_enum! {
    /// `Type.FormatData.Mode`.
    pub enum TypeFormatDataMode: u8, bits = 3 {
        Default = 0 => "default",
        M = 1 => "m",
        Lt = 2 => "lt",
        Gt = 3 => "gt",
        Percent = 4 => "percent",
    }
}

impl std::fmt::Display for TypeFormatData<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        Type::format(*self, f)
    }
}

/// `Type.IsSizedVisited`. Its iteration order is never observed.
pub(crate) type TypeIsSizedVisited = std::collections::HashMap<Type, ()>;

/// `Type.Size`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TypeSize {
    Fixed(u64),
    Scalable(u64),
}

impl TypeSize {
    /// The `fixed` payload (Zig's `size.fixed` field access, which is checked).
    fn fixed(self) -> u64 {
        match self {
            TypeSize::Fixed(fixed) => fixed,
            TypeSize::Scalable(_) => {
                panic!("access of union field 'fixed' while field 'scalable' is active")
            }
        }
    }
}

crate::zig_enum! {
    /// The anonymous `kind: enum { abi, pref }` parameter of `Type.alignment`.
    pub enum TypeAlignmentKind: u8, bits = 1 {
        Abi = 0 => "abi",
        Pref = 1 => "pref",
    }
}

impl Type {
    // zig: Builder.zig:1119 tag
    pub fn tag(self, builder: &Builder) -> TypeTag {
        builder.type_items[self.0 as usize].tag
    }

    // zig: Builder.zig:1123 unnamedTag
    pub fn unnamed_tag(self, builder: &Builder) -> TypeTag {
        let item = builder.type_items[self.0 as usize];
        match item.tag {
            TypeTag::NamedStructure => builder
                .type_extra_data::<TypeNamedStructure>(item.data)
                .body
                .unnamed_tag(builder),
            _ => item.tag,
        }
    }

    // zig: Builder.zig:1132 scalarTag
    pub fn scalar_tag(self, builder: &Builder) -> TypeTag {
        let item = builder.type_items[self.0 as usize];
        match item.tag {
            TypeTag::Vector | TypeTag::ScalableVector => builder
                .type_extra_data::<TypeVector>(item.data)
                .child
                .tag(builder),
            _ => item.tag,
        }
    }

    // zig: Builder.zig:1141 isFloatingPoint
    pub fn is_floating_point(self) -> bool {
        matches!(
            self,
            Type::HALF
                | Type::BFLOAT
                | Type::FLOAT
                | Type::DOUBLE
                | Type::FP128
                | Type::X86_FP80
                | Type::PPC_FP128
        )
    }

    // zig: Builder.zig:1148 isInteger
    pub fn is_integer(self, builder: &Builder) -> bool {
        match self {
            Type::I1
            | Type::I8
            | Type::I16
            | Type::I29
            | Type::I32
            | Type::I64
            | Type::I80
            | Type::I128 => true,
            _ => matches!(self.tag(builder), TypeTag::Integer),
        }
    }

    // zig: Builder.zig:1158 isPointer
    pub fn is_pointer(self, builder: &Builder) -> bool {
        match self {
            Type::PTR => true,
            _ => matches!(self.tag(builder), TypeTag::Pointer),
        }
    }

    // zig: Builder.zig:1168 pointerAddrSpace
    pub fn pointer_addr_space(self, builder: &Builder) -> AddrSpace {
        match self {
            Type::PTR => AddrSpace::DEFAULT,
            _ => {
                let item = builder.type_items[self.0 as usize];
                assert!(item.tag == TypeTag::Pointer);
                AddrSpace(item.data)
            }
        }
    }

    // zig: Builder.zig:1179 isFunction
    pub fn is_function(self, builder: &Builder) -> bool {
        matches!(
            self.tag(builder),
            TypeTag::Function | TypeTag::VarargFunction
        )
    }

    // zig: Builder.zig:1186 functionKind
    pub fn function_kind(self, builder: &Builder) -> TypeFunctionKind {
        match self.tag(builder) {
            TypeTag::Function => TypeFunctionKind::Normal,
            TypeTag::VarargFunction => TypeFunctionKind::Vararg,
            _ => unreachable!(),
        }
    }

    // zig: Builder.zig:1194 functionParameters
    pub fn function_parameters(self, builder: &Builder) -> Vec<Type> {
        let item = builder.type_items[self.0 as usize];
        match item.tag {
            TypeTag::Function | TypeTag::VarargFunction => {
                let mut extra = builder.type_extra_data_trail::<TypeFunction>(item.data);
                extra.trail.next(extra.data.params_len, builder)
            }
            _ => unreachable!(),
        }
    }

    /// Rust-only: `functionParameters(...).len`, without copying the
    /// parameters out of the extra array.
    pub fn function_parameters_len(self, builder: &Builder) -> usize {
        let item = builder.type_items[self.0 as usize];
        match item.tag {
            TypeTag::Function | TypeTag::VarargFunction => {
                builder
                    .type_extra_data::<TypeFunction>(item.data)
                    .params_len as usize
            }
            _ => unreachable!(),
        }
    }

    // zig: Builder.zig:1207 functionReturn
    pub fn function_return(self, builder: &Builder) -> Type {
        let item = builder.type_items[self.0 as usize];
        match item.tag {
            TypeTag::Function | TypeTag::VarargFunction => {
                builder.type_extra_data::<TypeFunction>(item.data).ret
            }
            _ => unreachable!(),
        }
    }

    // zig: Builder.zig:1217 isVector
    pub fn is_vector(self, builder: &Builder) -> bool {
        matches!(self.tag(builder), TypeTag::Vector | TypeTag::ScalableVector)
    }

    // zig: Builder.zig:1224 vectorKind
    pub fn vector_kind(self, builder: &Builder) -> TypeVectorKind {
        match self.tag(builder) {
            TypeTag::Vector => TypeVectorKind::Normal,
            TypeTag::ScalableVector => TypeVectorKind::Scalable,
            _ => unreachable!(),
        }
    }

    // zig: Builder.zig:1232 isStruct
    pub fn is_struct(self, builder: &Builder) -> bool {
        matches!(
            self.tag(builder),
            TypeTag::Structure | TypeTag::PackedStructure | TypeTag::NamedStructure
        )
    }

    // zig: Builder.zig:1239 structKind
    pub fn struct_kind(self, builder: &Builder) -> TypeStructureKind {
        match self.unnamed_tag(builder) {
            TypeTag::Structure => TypeStructureKind::Normal,
            TypeTag::PackedStructure => TypeStructureKind::Packed,
            _ => unreachable!(),
        }
    }

    // zig: Builder.zig:1247 isAggregate
    pub fn is_aggregate(self, builder: &Builder) -> bool {
        matches!(
            self.tag(builder),
            TypeTag::SmallArray
                | TypeTag::Array
                | TypeTag::Structure
                | TypeTag::PackedStructure
                | TypeTag::NamedStructure
        )
    }

    /// `scalarBits` (Zig returns `u24`).
    // zig: Builder.zig:1254 scalarBits
    pub fn scalar_bits(self, builder: &Builder) -> u32 {
        match self {
            Type::VOID
            | Type::LABEL
            | Type::TOKEN
            | Type::METADATA
            | Type::NONE
            | Type::X86_AMX => {
                unreachable!()
            }
            Type::I1 => 1,
            Type::I8 => 8,
            Type::HALF | Type::BFLOAT | Type::I16 => 16,
            Type::I29 => 29,
            Type::FLOAT | Type::I32 => 32,
            Type::DOUBLE | Type::I64 | Type::X86_MMX => 64,
            Type::X86_FP80 | Type::I80 => 80,
            Type::FP128 | Type::PPC_FP128 | Type::I128 => 128,
            Type::PTR => int_cast_u24(
                builder
                    .data_layout
                    .get_pointer_spec(AddrSpace::DEFAULT)
                    .bit_width,
            ),
            Type::PTR_ADDRSPACE_4 => {
                int_cast_u24(builder.data_layout.get_pointer_spec(AddrSpace(4)).bit_width)
            }
            _ => {
                let item = builder.type_items[self.0 as usize];
                match item.tag {
                    TypeTag::Simple | TypeTag::Function | TypeTag::VarargFunction => {
                        unreachable!()
                    }
                    TypeTag::Integer => int_cast_u24(item.data),
                    TypeTag::Pointer => int_cast_u24(
                        builder
                            .data_layout
                            .get_pointer_spec(AddrSpace(item.data))
                            .bit_width,
                    ),
                    TypeTag::Target => unreachable!(),
                    TypeTag::Vector | TypeTag::ScalableVector => builder
                        .type_extra_data::<TypeVector>(item.data)
                        .child
                        .scalar_bits(builder),
                    TypeTag::SmallArray
                    | TypeTag::Array
                    | TypeTag::Structure
                    | TypeTag::PackedStructure
                    | TypeTag::NamedStructure => unreachable!(),
                }
            }
        }
    }

    // zig: Builder.zig:1295 childType
    pub fn child_type(self, builder: &Builder) -> Type {
        let item = builder.type_items[self.0 as usize];
        match item.tag {
            TypeTag::Vector | TypeTag::ScalableVector | TypeTag::SmallArray => {
                builder.type_extra_data::<TypeVector>(item.data).child
            }
            TypeTag::Array => builder.type_extra_data::<TypeArray>(item.data).child,
            TypeTag::NamedStructure => {
                builder
                    .type_extra_data::<TypeNamedStructure>(item.data)
                    .body
            }
            _ => unreachable!(),
        }
    }

    // zig: Builder.zig:1308 scalarType
    pub fn scalar_type(self, builder: &Builder) -> Type {
        if self.is_floating_point() {
            return self;
        }
        let item = builder.type_items[self.0 as usize];
        match item.tag {
            TypeTag::Integer | TypeTag::Pointer => self,
            TypeTag::Vector | TypeTag::ScalableVector => {
                builder.type_extra_data::<TypeVector>(item.data).child
            }
            _ => unreachable!(),
        }
    }

    // zig: Builder.zig:1322 changeScalar
    pub fn change_scalar(self, scalar: Type, builder: &mut Builder) -> Type {
        builder.ensure_unused_type_capacity::<TypeVector>(1, 0);
        self.change_scalar_assume_capacity(scalar, builder)
    }

    // zig: Builder.zig:1327 changeScalarAssumeCapacity
    pub fn change_scalar_assume_capacity(self, scalar: Type, builder: &mut Builder) -> Type {
        if self.is_floating_point() {
            return scalar;
        }
        let item = builder.type_items[self.0 as usize];
        match item.tag {
            TypeTag::Integer | TypeTag::Pointer => scalar,
            kind @ (TypeTag::Vector | TypeTag::ScalableVector) => {
                let len = builder.type_extra_data::<TypeVector>(item.data).len;
                builder.vector_type_assume_capacity(
                    match kind {
                        TypeTag::Vector => TypeVectorKind::Normal,
                        TypeTag::ScalableVector => TypeVectorKind::Scalable,
                        _ => unreachable!(),
                    },
                    len,
                    scalar,
                )
            }
            _ => unreachable!(),
        }
    }

    // zig: Builder.zig:1349 vectorLen
    pub fn vector_len(self, builder: &Builder) -> u32 {
        let item = builder.type_items[self.0 as usize];
        match item.tag {
            TypeTag::Vector | TypeTag::ScalableVector => {
                builder.type_extra_data::<TypeVector>(item.data).len
            }
            _ => unreachable!(),
        }
    }

    // zig: Builder.zig:1359 changeLength
    pub fn change_length(self, len: u32, builder: &mut Builder) -> Type {
        builder.ensure_unused_type_capacity::<TypeArray>(1, 0);
        self.change_length_assume_capacity(len, builder)
    }

    // zig: Builder.zig:1364 changeLengthAssumeCapacity
    pub fn change_length_assume_capacity(self, len: u32, builder: &mut Builder) -> Type {
        let item = builder.type_items[self.0 as usize];
        match item.tag {
            kind @ (TypeTag::Vector | TypeTag::ScalableVector) => {
                let child = builder.type_extra_data::<TypeVector>(item.data).child;
                builder.vector_type_assume_capacity(
                    match kind {
                        TypeTag::Vector => TypeVectorKind::Normal,
                        TypeTag::ScalableVector => TypeVectorKind::Scalable,
                        _ => unreachable!(),
                    },
                    len,
                    child,
                )
            }
            TypeTag::SmallArray => {
                let child = builder.type_extra_data::<TypeVector>(item.data).child;
                builder.array_type_assume_capacity(len as u64, child)
            }
            TypeTag::Array => {
                let child = builder.type_extra_data::<TypeArray>(item.data).child;
                builder.array_type_assume_capacity(len as u64, child)
            }
            _ => unreachable!(),
        }
    }

    /// Upstream returns `usize`, `@intCast`ing an `array`'s `u64` length, so
    /// a 32-bit host (wasm32) panics on arrays of 2^32 elements or more. The
    /// port keeps that signature and adds [`Type::aggregate_len_u64`] for the
    /// callers that only need the number (bitcode, type sizes).
    // zig: Builder.zig:1390 aggregateLen
    pub fn aggregate_len(self, builder: &Builder) -> usize {
        usize::try_from(self.aggregate_len_u64(builder)).unwrap()
    }

    /// `aggregateLen` without the narrowing to `usize` (Rust-only).
    pub fn aggregate_len_u64(self, builder: &Builder) -> u64 {
        let item = builder.type_items[self.0 as usize];
        match item.tag {
            TypeTag::Vector | TypeTag::ScalableVector | TypeTag::SmallArray => {
                u64::from(builder.type_extra_data::<TypeVector>(item.data).len)
            }
            TypeTag::Array => builder.type_extra_data::<TypeArray>(item.data).length(),
            TypeTag::Structure | TypeTag::PackedStructure => u64::from(
                builder
                    .type_extra_data::<TypeStructure>(item.data)
                    .fields_len,
            ),
            TypeTag::NamedStructure => builder
                .type_extra_data::<TypeNamedStructure>(item.data)
                .body
                .aggregate_len_u64(builder),
            _ => unreachable!(),
        }
    }

    // zig: Builder.zig:1407 structFields
    pub fn struct_fields(self, builder: &Builder) -> Vec<Type> {
        let item = builder.type_items[self.0 as usize];
        match item.tag {
            TypeTag::Structure | TypeTag::PackedStructure => {
                let mut extra = builder.type_extra_data_trail::<TypeStructure>(item.data);
                extra.trail.next(extra.data.fields_len, builder)
            }
            TypeTag::NamedStructure => builder
                .type_extra_data::<TypeNamedStructure>(item.data)
                .body
                .struct_fields(builder),
            _ => unreachable!(),
        }
    }

    // zig: Builder.zig:1422 childTypeAt
    pub fn child_type_at(self, indices: &[u32], builder: &Builder) -> Type {
        if indices.is_empty() {
            return self;
        }
        let item = builder.type_items[self.0 as usize];
        match item.tag {
            TypeTag::SmallArray => builder
                .type_extra_data::<TypeVector>(item.data)
                .child
                .child_type_at(&indices[1..], builder),
            TypeTag::Array => builder
                .type_extra_data::<TypeArray>(item.data)
                .child
                .child_type_at(&indices[1..], builder),
            TypeTag::Structure | TypeTag::PackedStructure => {
                let mut extra = builder.type_extra_data_trail::<TypeStructure>(item.data);
                let fields: Vec<Type> = extra.trail.next(extra.data.fields_len, builder);
                fields[indices[0] as usize].child_type_at(&indices[1..], builder)
            }
            TypeTag::NamedStructure => builder
                .type_extra_data::<TypeNamedStructure>(item.data)
                .body
                .child_type_at(indices, builder),
            _ => unreachable!(),
        }
    }

    // zig: Builder.zig:1443 targetLayoutType
    pub fn target_layout_type(self, builder: &Builder) -> Type {
        let _ = self;
        let _ = builder;
        panic!("TODO: implement targetLayoutType");
    }

    // zig: Builder.zig:1449 isSized
    pub fn is_sized(self, builder: &Builder) -> bool {
        let mut visited = TypeIsSizedVisited::new();
        self.is_sized_visited(&mut visited, builder)
    }

    // zig: Builder.zig:1463 format
    pub(crate) fn format<W: std::fmt::Write + ?Sized>(
        data: TypeFormatData<'_>,
        w: &mut W,
    ) -> std::fmt::Result {
        assert!(data.type_ != Type::NONE);
        let builder = data.builder;
        if data.mode == TypeFormatDataMode::M {
            let item = builder.type_items[data.type_.0 as usize];
            match item.tag {
                TypeTag::Simple => w.write_str(match TypeSimple::from_raw(item.data as u8) {
                    TypeSimple::Void => "isVoid",
                    TypeSimple::Half => "f16",
                    TypeSimple::Bfloat => "bf16",
                    TypeSimple::Float => "f32",
                    TypeSimple::Double => "f64",
                    TypeSimple::Fp128 => "f128",
                    TypeSimple::X86Fp80 => "f80",
                    TypeSimple::PpcFp128 => "ppcf128",
                    TypeSimple::X86Amx => "x86amx",
                    // gleamx fix: x86_mmx is `<1 x i64>` (see below).
                    TypeSimple::X86Mmx => "v1i64",
                    TypeSimple::Label | TypeSimple::Token => unreachable!(),
                    TypeSimple::Metadata => "Metadata",
                })?,
                kind @ (TypeTag::Function | TypeTag::VarargFunction) => {
                    let mut extra = builder.type_extra_data_trail::<TypeFunction>(item.data);
                    let params: Vec<Type> = extra.trail.next(extra.data.params_len, builder);
                    put!(w; "f_", extra.data.ret.fmt(builder, TypeFormatDataMode::M))?;
                    for param in params {
                        put!(w; param.fmt(builder, TypeFormatDataMode::M))?;
                    }
                    match kind {
                        TypeTag::Function => {}
                        TypeTag::VarargFunction => w.write_str("vararg")?,
                        _ => unreachable!(),
                    }
                    w.write_char('f')?;
                }
                TypeTag::Integer => put!(w; "i", item.data)?,
                TypeTag::Pointer => put!(w; "p", item.data)?,
                TypeTag::Target => {
                    let mut extra = builder.type_extra_data_trail::<TypeTarget>(item.data);
                    let types: Vec<Type> = extra.trail.next(extra.data.types_len, builder);
                    let ints: Vec<u32> = extra.trail.next(extra.data.ints_len, builder);
                    put!(
                        w;
                        "t",
                        std::string::String::from_utf8_lossy(
                            extra.data.name.slice(builder).unwrap()
                        ),
                    )?;
                    for ty in types {
                        put!(w; "_", ty.fmt(builder, TypeFormatDataMode::M))?;
                    }
                    for int in ints {
                        put!(w; "_", int)?;
                    }
                    w.write_char('t')?;
                }
                kind @ (TypeTag::Vector | TypeTag::ScalableVector) => {
                    let extra = builder.type_extra_data::<TypeVector>(item.data);
                    put!(
                        w;
                        match kind {
                            TypeTag::Vector => "",
                            TypeTag::ScalableVector => "nx",
                            _ => unreachable!(),
                        },
                        "v",
                        extra.len,
                        extra.child.fmt(builder, TypeFormatDataMode::M),
                    )?;
                }
                TypeTag::SmallArray => {
                    let extra = builder.type_extra_data::<TypeVector>(item.data);
                    put!(w; "a", extra.length(), extra.child.fmt(builder, TypeFormatDataMode::M))?;
                }
                TypeTag::Array => {
                    let extra = builder.type_extra_data::<TypeArray>(item.data);
                    put!(w; "a", extra.length(), extra.child.fmt(builder, TypeFormatDataMode::M))?;
                }
                TypeTag::Structure | TypeTag::PackedStructure => {
                    let mut extra = builder.type_extra_data_trail::<TypeStructure>(item.data);
                    let fields: Vec<Type> = extra.trail.next(extra.data.fields_len, builder);
                    w.write_str("sl_")?;
                    for field in fields {
                        put!(w; field.fmt(builder, TypeFormatDataMode::M))?;
                    }
                    w.write_char('s')?;
                }
                TypeTag::NamedStructure => {
                    let extra = builder.type_extra_data::<TypeNamedStructure>(item.data);
                    w.write_str("s_")?;
                    if let Some(id) = extra.id.slice(builder) {
                        w.write_str(&std::string::String::from_utf8_lossy(id))?;
                    }
                }
            }
            return Ok(());
        }
        // gleamx fix: LLVM 20 removed the x86_mmx type. Its bitcode record
        // (TYPE_CODE_X86_MMX, still written for the predefined type) is read as
        // `<1 x i64>`, so the text names that type too.
        if data.type_ == Type::X86_MMX {
            return w.write_str("<1 x i64>");
        }
        // `std.enums.tagName(Type, data.type)`. The named types are the first
        // `NAMED.len()` indices, in order (checked by a test).
        if let Some(&(_, name)) = Type::NAMED.get(data.type_.0 as usize) {
            return w.write_str(name);
        }
        let item = builder.type_items[data.type_.0 as usize];
        match item.tag {
            TypeTag::Simple => unreachable!(),
            kind @ (TypeTag::Function | TypeTag::VarargFunction) => {
                let mut extra = builder.type_extra_data_trail::<TypeFunction>(item.data);
                let params: Vec<Type> = extra.trail.next(extra.data.params_len, builder);
                if data.mode != TypeFormatDataMode::Gt {
                    put!(w; extra.data.ret.fmt(builder, TypeFormatDataMode::Percent), " ")?;
                }
                if data.mode != TypeFormatDataMode::Lt {
                    w.write_char('(')?;
                    for (index, param) in params.iter().enumerate() {
                        if index > 0 {
                            w.write_str(", ")?;
                        }
                        put!(w; param.fmt(builder, TypeFormatDataMode::Percent))?;
                    }
                    match kind {
                        TypeTag::Function => {}
                        TypeTag::VarargFunction => {
                            if !params.is_empty() {
                                w.write_str(", ")?;
                            }
                            w.write_str("...")?;
                        }
                        _ => unreachable!(),
                    }
                    w.write_char(')')?;
                }
            }
            TypeTag::Integer => put!(w; "i", item.data)?,
            TypeTag::Pointer => put!(w; "ptr", AddrSpace(item.data).fmt(b" "))?,
            TypeTag::Target => {
                let mut extra = builder.type_extra_data_trail::<TypeTarget>(item.data);
                let types: Vec<Type> = extra.trail.next(extra.data.types_len, builder);
                let ints: Vec<u32> = extra.trail.next(extra.data.ints_len, builder);
                put!(w; "target(", extra.data.name.fmt_q(builder))?;
                for ty in types {
                    put!(w; ", ", ty.fmt(builder, TypeFormatDataMode::Percent))?;
                }
                for int in ints {
                    put!(w; ", ", int)?;
                }
                w.write_char(')')?;
            }
            kind @ (TypeTag::Vector | TypeTag::ScalableVector) => {
                let extra = builder.type_extra_data::<TypeVector>(item.data);
                put!(
                    w;
                    "<",
                    match kind {
                        TypeTag::Vector => "",
                        TypeTag::ScalableVector => "vscale x ",
                        _ => unreachable!(),
                    },
                    extra.len,
                    " x ",
                    extra.child.fmt(builder, TypeFormatDataMode::Percent),
                    ">",
                )?;
            }
            TypeTag::SmallArray => {
                let extra = builder.type_extra_data::<TypeVector>(item.data);
                put!(
                    w;
                    "[",
                    extra.length(),
                    " x ",
                    extra.child.fmt(builder, TypeFormatDataMode::Percent),
                    "]",
                )?;
            }
            TypeTag::Array => {
                let extra = builder.type_extra_data::<TypeArray>(item.data);
                put!(
                    w;
                    "[",
                    extra.length(),
                    " x ",
                    extra.child.fmt(builder, TypeFormatDataMode::Percent),
                    "]",
                )?;
            }
            kind @ (TypeTag::Structure | TypeTag::PackedStructure) => {
                let mut extra = builder.type_extra_data_trail::<TypeStructure>(item.data);
                let fields: Vec<Type> = extra.trail.next(extra.data.fields_len, builder);
                match kind {
                    TypeTag::Structure => {}
                    TypeTag::PackedStructure => w.write_char('<')?,
                    _ => unreachable!(),
                }
                w.write_str("{ ")?;
                for (index, field) in fields.iter().enumerate() {
                    if index > 0 {
                        w.write_str(", ")?;
                    }
                    put!(w; field.fmt(builder, TypeFormatDataMode::Percent))?;
                }
                w.write_str(" }")?;
                match kind {
                    TypeTag::Structure => {}
                    TypeTag::PackedStructure => w.write_char('>')?,
                    _ => unreachable!(),
                }
            }
            TypeTag::NamedStructure => {
                let extra = builder.type_extra_data::<TypeNamedStructure>(item.data);
                if data.mode == TypeFormatDataMode::Percent {
                    put!(w; "%", extra.id.fmt(builder))?;
                } else {
                    match extra.body {
                        Type::NONE => w.write_str("opaque")?,
                        _ => Type::format(
                            TypeFormatData {
                                type_: extra.body,
                                builder,
                                mode: data.mode,
                            },
                            w,
                        )?,
                    }
                }
            }
        }
        Ok(())
    }

    // zig: Builder.zig:1634 fmt
    pub fn fmt(self, builder: &Builder, mode: TypeFormatDataMode) -> TypeFormatData<'_> {
        TypeFormatData {
            type_: self,
            builder,
            mode,
        }
    }

    // zig: Builder.zig:1639 isSizedVisited
    pub(crate) fn is_sized_visited(
        self,
        visited: &mut TypeIsSizedVisited,
        builder: &Builder,
    ) -> bool {
        match self {
            Type::VOID | Type::LABEL | Type::TOKEN | Type::METADATA => false,
            Type::HALF
            | Type::BFLOAT
            | Type::FLOAT
            | Type::DOUBLE
            | Type::FP128
            | Type::X86_FP80
            | Type::PPC_FP128
            | Type::X86_AMX
            | Type::X86_MMX
            | Type::I1
            | Type::I8
            | Type::I16
            | Type::I29
            | Type::I32
            | Type::I64
            | Type::I80
            | Type::I128
            | Type::PTR
            | Type::PTR_ADDRSPACE_4 => true,
            Type::NONE => unreachable!(),
            _ => {
                let item = builder.type_items[self.0 as usize];
                match item.tag {
                    TypeTag::Simple => unreachable!(),
                    TypeTag::Function | TypeTag::VarargFunction => false,
                    TypeTag::Integer | TypeTag::Pointer => true,
                    TypeTag::Target => self
                        .target_layout_type(builder)
                        .is_sized_visited(visited, builder),
                    TypeTag::Vector | TypeTag::ScalableVector | TypeTag::SmallArray => builder
                        .type_extra_data::<TypeVector>(item.data)
                        .child
                        .is_sized_visited(visited, builder),
                    TypeTag::Array => builder
                        .type_extra_data::<TypeArray>(item.data)
                        .child
                        .is_sized_visited(visited, builder),
                    TypeTag::Structure | TypeTag::PackedStructure => {
                        if visited.insert(self, ()).is_some() {
                            return false;
                        }

                        let mut extra = builder.type_extra_data_trail::<TypeStructure>(item.data);
                        let fields: Vec<Type> = extra.trail.next(extra.data.fields_len, builder);
                        let sized = 'fields: {
                            for field in fields {
                                if field.is_vector(builder)
                                    && field.vector_kind(builder) == TypeVectorKind::Scalable
                                {
                                    break 'fields false;
                                }
                                if !field.is_sized_visited(visited, builder) {
                                    break 'fields false;
                                }
                            }
                            true
                        };
                        // gleamx fix: `visited` holds the structs being checked (Zig:
                        // `defer _ = visited.remove(self)`), so only a struct that
                        // contains itself is unsized, as in LLVM (which caches a sized
                        // struct); a struct that merely appears twice
                        // (`{ {i8}, {i8} }`) is sized.
                        visited.remove(&self);
                        sized
                    }
                    TypeTag::NamedStructure => {
                        let body = builder
                            .type_extra_data::<TypeNamedStructure>(item.data)
                            .body;
                        body != Type::NONE && body.is_sized_visited(visited, builder)
                    }
                }
            }
        }
    }

    // zig: Builder.zig:1714 bits
    pub fn bits(self, builder: &Builder) -> TypeSize {
        let ty = self;
        let item = builder.type_items[ty.0 as usize];
        match item.tag {
            TypeTag::Simple => match TypeSimple::from_raw(u8::try_from(item.data).unwrap()) {
                TypeSimple::Label => TypeSize::Fixed(
                    builder
                        .data_layout
                        .get_pointer_spec(AddrSpace::DEFAULT)
                        .bit_width as u64,
                ),
                TypeSimple::Half | TypeSimple::Bfloat => TypeSize::Fixed(16),
                TypeSimple::Float => TypeSize::Fixed(32),
                TypeSimple::Double => TypeSize::Fixed(64),
                TypeSimple::PpcFp128 | TypeSimple::Fp128 => TypeSize::Fixed(128),
                TypeSimple::X86Amx => TypeSize::Fixed(8192),
                TypeSimple::X86Fp80 => TypeSize::Fixed(80),
                _ => unreachable!(),
            },
            TypeTag::Integer => TypeSize::Fixed(item.data as u64),
            TypeTag::Pointer => TypeSize::Fixed(
                builder
                    .data_layout
                    .get_pointer_spec(AddrSpace(item.data))
                    .bit_width as u64,
            ),
            TypeTag::Vector | TypeTag::ScalableVector => {
                let extra = builder.type_extra_data::<TypeVector>(item.data);
                let min_bits = extra.len as u64 * extra.child.bits(builder).fixed();
                match item.tag {
                    TypeTag::Vector => TypeSize::Fixed(min_bits),
                    TypeTag::ScalableVector => TypeSize::Scalable(min_bits),
                    _ => unreachable!(),
                }
            }
            TypeTag::SmallArray | TypeTag::Array => TypeSize::Fixed(
                ty.aggregate_len_u64(builder)
                    * ty.child_type(builder).alloc_size(builder).fixed()
                    * 8,
            ),
            TypeTag::Structure | TypeTag::PackedStructure => {
                let mut extra = builder.type_extra_data_trail::<TypeStructure>(item.data);
                let fields: Vec<Type> = extra.trail.next(extra.data.fields_len, builder);
                let mut size: u64 = 0;
                let mut struct_align = Alignment::from_byte_units(1);
                for field in fields {
                    let field_align = match item.tag {
                        TypeTag::Structure => field.alignment(TypeAlignmentKind::Abi, builder),
                        TypeTag::PackedStructure => Alignment::from_byte_units(1),
                        _ => unreachable!(),
                    };
                    size = field_align.forward(size) + field.alloc_size(builder).fixed();
                    struct_align = struct_align.max(field_align);
                }
                TypeSize::Fixed(struct_align.forward(size) * 8)
            }
            TypeTag::NamedStructure => builder
                .type_extra_data::<TypeNamedStructure>(item.data)
                .body
                .bits(builder),
            _ => unreachable!(),
        }
    }

    // zig: Builder.zig:1764 storeSize
    pub fn store_size(self, builder: &Builder) -> TypeSize {
        match self.bits(builder) {
            TypeSize::Fixed(fixed) => TypeSize::Fixed(fixed.div_ceil(8)),
            TypeSize::Scalable(known_min) => TypeSize::Scalable(known_min.div_ceil(8)),
        }
    }

    // zig: Builder.zig:1771 allocSize
    pub fn alloc_size(self, builder: &Builder) -> TypeSize {
        let abi_align = self.alignment(TypeAlignmentKind::Abi, builder);
        match self.store_size(builder) {
            TypeSize::Fixed(fixed) => TypeSize::Fixed(abi_align.forward(fixed)),
            TypeSize::Scalable(known_min) => TypeSize::Scalable(abi_align.forward(known_min)),
        }
    }

    // zig: Builder.zig:1779 alignment
    pub fn alignment(self, kind: TypeAlignmentKind, builder: &Builder) -> Alignment {
        let ty = self;
        let item = builder.type_items[ty.0 as usize];
        match item.tag {
            TypeTag::Simple => match TypeSimple::from_raw(u8::try_from(item.data).unwrap()) {
                TypeSimple::Label => {
                    let spec = builder.data_layout.get_pointer_spec(AddrSpace::DEFAULT);
                    match kind {
                        TypeAlignmentKind::Abi => spec.flags.abi_align,
                        TypeAlignmentKind::Pref => spec.flags.pref_align,
                    }
                }
                TypeSimple::Half
                | TypeSimple::Bfloat
                | TypeSimple::Float
                | TypeSimple::Double
                | TypeSimple::PpcFp128
                | TypeSimple::Fp128
                | TypeSimple::X86Fp80 => {
                    let spec = builder.data_layout.get_float_spec(ty.bits(builder));
                    match kind {
                        TypeAlignmentKind::Abi => spec.abi_align,
                        TypeAlignmentKind::Pref => spec.pref_align,
                    }
                }
                TypeSimple::X86Amx => Alignment::from_byte_units(64),
                _ => unreachable!(),
            },
            TypeTag::Integer => {
                let spec = builder
                    .data_layout
                    .get_integer_spec(TypeSize::Fixed(item.data as u64));
                match kind {
                    TypeAlignmentKind::Abi => spec.abi_align,
                    TypeAlignmentKind::Pref => spec.pref_align,
                }
            }
            TypeTag::Pointer => {
                let spec = builder.data_layout.get_pointer_spec(AddrSpace(item.data));
                match kind {
                    TypeAlignmentKind::Abi => spec.flags.abi_align,
                    TypeAlignmentKind::Pref => spec.flags.pref_align,
                }
            }
            TypeTag::Vector | TypeTag::ScalableVector => {
                let spec = builder.data_layout.get_vector_spec(ty.bits(builder));
                match kind {
                    TypeAlignmentKind::Abi => spec.abi_align,
                    TypeAlignmentKind::Pref => spec.pref_align,
                }
            }
            TypeTag::SmallArray | TypeTag::Array => ty.child_type(builder).alignment(kind, builder),
            TypeTag::Structure => {
                let mut extra = builder.type_extra_data_trail::<TypeStructure>(item.data);
                let fields: Vec<Type> = extra.trail.next(extra.data.fields_len, builder);
                let mut struct_align = match kind {
                    TypeAlignmentKind::Abi => builder.data_layout.struct_abi_align,
                    TypeAlignmentKind::Pref => builder.data_layout.struct_pref_align,
                };
                for field in fields {
                    struct_align =
                        struct_align.max(field.alignment(TypeAlignmentKind::Abi, builder));
                }
                struct_align
            }
            TypeTag::PackedStructure => match kind {
                TypeAlignmentKind::Abi => Alignment::from_byte_units(1),
                TypeAlignmentKind::Pref => builder.data_layout.struct_pref_align,
            },
            TypeTag::NamedStructure => builder
                .type_extra_data::<TypeNamedStructure>(item.data)
                .body
                .alignment(kind, builder),
            _ => unreachable!(),
        }
    }
}

/// `@intCast` to `u24`.
fn int_cast_u24(value: u32) -> u32 {
    assert!(value < 1 << 24);
    value
}

/// The anonymous result of `getOrPutTypeNoExtraAssumeCapacity`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct GetOrPutTypeNoExtraAssumeCapacityResult {
    pub new: bool,
    pub type_: Type,
}

/// `TypeExtraDataTrail`: the data following a type's extra struct in
/// `Builder.type_extra`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TypeExtraDataTrail {
    pub index: TypeItemExtraIndex,
}

impl TypeExtraDataTrail {
    /// `nextMut`: the next `len` raw words, writable in place (convert with
    /// [`crate::intern::ExtraWord`]).
    // zig: Builder.zig:12335 nextMut
    #[allow(dead_code)] // Unused upstream as well; ported like every other fn.
    pub(crate) fn next_mut<'a>(&mut self, len: u32, builder: &'a mut Builder) -> &'a mut [u32] {
        let mut trail = crate::intern::ExtraDataTrail { index: self.index };
        let items = trail.next_mut(len, &mut builder.type_extra);
        self.index = trail.index;
        items
    }

    /// `next`: the next `len` words as `T`s.
    // zig: Builder.zig:12341 next
    pub(crate) fn next<T: crate::intern::ExtraWord>(
        &mut self,
        len: u32,
        builder: &Builder,
    ) -> Vec<T> {
        let mut trail = crate::intern::ExtraDataTrail { index: self.index };
        let items = trail.next(len, &builder.type_extra);
        self.index = trail.index;
        items
    }
}

impl Builder {
    // zig: Builder.zig:10233 fnType
    pub fn fn_type(&mut self, ret: Type, params: &[Type], kind: TypeFunctionKind) -> Type {
        self.ensure_unused_type_capacity::<TypeFunction>(1, params.len());
        self.fn_type_assume_capacity(ret, params, kind)
    }

    /// `intType` (Zig's `bits` is a `u24`).
    // zig: Builder.zig:10245 intType
    pub fn int_type(&mut self, bits: u32) -> Type {
        self.ensure_unused_type_capacity::<NoExtra>(1, 0);
        self.int_type_assume_capacity(bits)
    }

    // zig: Builder.zig:10250 ptrType
    pub fn ptr_type(&mut self, addr_space: AddrSpace) -> Type {
        self.ensure_unused_type_capacity::<NoExtra>(1, 0);
        self.ptr_type_assume_capacity(addr_space)
    }

    // zig: Builder.zig:10255 vectorType
    pub fn vector_type(&mut self, kind: TypeVectorKind, len: u32, child: Type) -> Type {
        self.ensure_unused_type_capacity::<TypeVector>(1, 0);
        self.vector_type_assume_capacity(kind, len, child)
    }

    // zig: Builder.zig:10267 arrayType
    pub fn array_type(&mut self, len: u64, child: Type) -> Type {
        const _: () = assert!(
            <TypeArray as crate::intern::ExtraData>::LEN
                >= <TypeVector as crate::intern::ExtraData>::LEN
        );
        self.ensure_unused_type_capacity::<TypeArray>(1, 0);
        self.array_type_assume_capacity(len, child)
    }

    // zig: Builder.zig:10273 structType
    pub fn struct_type(&mut self, kind: TypeStructureKind, fields: &[Type]) -> Type {
        self.ensure_unused_type_capacity::<TypeStructure>(1, fields.len());
        self.struct_type_assume_capacity(kind, fields)
    }

    // zig: Builder.zig:10284 opaqueType
    pub fn opaque_type(&mut self, name: String) -> Type {
        self.string_map.ensure_unused_capacity(1);
        if let Some(id) = name.slice(self) {
            // `std.fmt.count("{d}", .{maxInt(u32)})`
            let count: usize = u32::MAX.to_string().len();
            let additional = id.len() + count;
            self.string_bytes.reserve(additional);
        }
        self.string_indices.reserve(1);
        self.types.reserve(1);
        self.next_unique_type_id.reserve(1);
        self.ensure_unused_type_capacity::<TypeNamedStructure>(1, 0);
        self.opaque_type_assume_capacity(name)
    }

    // zig: Builder.zig:10297 namedTypeSetBody
    pub fn named_type_set_body(&mut self, named_type: Type, body_type: Type) {
        let named_item = self.type_items[named_type.0 as usize];
        // `std.meta.fieldIndex(Type.NamedStructure, "body").?`
        const BODY_FIELD_INDEX: u32 = 1;
        self.type_extra[(named_item.data + BODY_FIELD_INDEX) as usize] = body_type.0;
    }

    // zig: Builder.zig:12036 fnTypeAssumeCapacity
    pub(crate) fn fn_type_assume_capacity(
        &mut self,
        ret: Type,
        params: &[Type],
        kind: TypeFunctionKind,
    ) -> Type {
        let tag = match kind {
            TypeFunctionKind::Normal => TypeTag::Function,
            TypeFunctionKind::Vararg => TypeTag::VarargFunction,
        };
        let hash = crate::intern::hash_of(&(tag, ret, params));
        let found = self.type_map.get_index_adapted(hash, |rhs_index| {
            let rhs_data = self.type_items[rhs_index];
            if rhs_data.tag != tag {
                return false;
            }
            let mut rhs_extra = self.type_extra_data_trail::<TypeFunction>(rhs_data.data);
            let rhs_params: Vec<Type> = rhs_extra.trail.next(rhs_extra.data.params_len, self);
            ret == rhs_extra.data.ret && params == rhs_params.as_slice()
        });
        let index = match found {
            Some(index) => index,
            None => {
                let index = self.type_map.put_new_assume_capacity(hash);
                let data = self.add_type_extra_assume_capacity(TypeFunction {
                    ret,
                    params_len: u32::try_from(params.len()).unwrap(),
                });
                self.type_items.push(TypeItem { tag, data });
                self.type_extra.extend(params.iter().map(|param| param.0));
                index
            }
        };
        Type(u32::try_from(index).unwrap())
    }

    /// `intTypeAssumeCapacity` (Zig's `bits` is a `u24`).
    // zig: Builder.zig:12082 intTypeAssumeCapacity
    pub(crate) fn int_type_assume_capacity(&mut self, bits: u32) -> Type {
        assert!(bits > 0);
        assert!(bits < 1 << 24);
        let result = self.get_or_put_type_no_extra_assume_capacity(TypeItem {
            tag: TypeTag::Integer,
            data: bits,
        });
        result.type_
    }

    // zig: Builder.zig:12088 ptrTypeAssumeCapacity
    pub(crate) fn ptr_type_assume_capacity(&mut self, addr_space: AddrSpace) -> Type {
        let result = self.get_or_put_type_no_extra_assume_capacity(TypeItem {
            tag: TypeTag::Pointer,
            data: addr_space.0,
        });
        result.type_
    }

    // zig: Builder.zig:12095 vectorTypeAssumeCapacity
    pub(crate) fn vector_type_assume_capacity(
        &mut self,
        kind: TypeVectorKind,
        len: u32,
        child: Type,
    ) -> Type {
        assert!(child.is_floating_point() || child.is_integer(self) || child.is_pointer(self));
        let tag = match kind {
            TypeVectorKind::Normal => TypeTag::Vector,
            TypeVectorKind::Scalable => TypeTag::ScalableVector,
        };
        let data = TypeVector { len, child };
        let hash = crate::intern::hash_of(&(tag, data));
        let found = self.type_map.get_index_adapted(hash, |rhs_index| {
            let rhs_data = self.type_items[rhs_index];
            rhs_data.tag == tag && data == self.type_extra_data::<TypeVector>(rhs_data.data)
        });
        let index = match found {
            Some(index) => index,
            None => {
                let index = self.type_map.put_new_assume_capacity(hash);
                let extra = self.add_type_extra_assume_capacity(data);
                self.type_items.push(TypeItem { tag, data: extra });
                index
            }
        };
        Type(u32::try_from(index).unwrap())
    }

    // zig: Builder.zig:12133 arrayTypeAssumeCapacity
    pub(crate) fn array_type_assume_capacity(&mut self, len: u64, child: Type) -> Type {
        if let Ok(small_len) = u32::try_from(len) {
            let data = TypeVector {
                len: small_len,
                child,
            };
            let hash = crate::intern::hash_of(&(TypeTag::SmallArray, data));
            let found = self.type_map.get_index_adapted(hash, |rhs_index| {
                let rhs_data = self.type_items[rhs_index];
                rhs_data.tag == TypeTag::SmallArray
                    && data == self.type_extra_data::<TypeVector>(rhs_data.data)
            });
            let index = match found {
                Some(index) => index,
                None => {
                    let index = self.type_map.put_new_assume_capacity(hash);
                    let extra = self.add_type_extra_assume_capacity(data);
                    self.type_items.push(TypeItem {
                        tag: TypeTag::SmallArray,
                        data: extra,
                    });
                    index
                }
            };
            Type(u32::try_from(index).unwrap())
        } else {
            let data = TypeArray {
                len_lo: len as u32,
                len_hi: u32::try_from(len >> 32).unwrap(),
                child,
            };
            let hash = crate::intern::hash_of(&(TypeTag::Array, data));
            let found = self.type_map.get_index_adapted(hash, |rhs_index| {
                let rhs_data = self.type_items[rhs_index];
                rhs_data.tag == TypeTag::Array
                    && data == self.type_extra_data::<TypeArray>(rhs_data.data)
            });
            let index = match found {
                Some(index) => index,
                None => {
                    let index = self.type_map.put_new_assume_capacity(hash);
                    let extra = self.add_type_extra_assume_capacity(data);
                    self.type_items.push(TypeItem {
                        tag: TypeTag::Array,
                        data: extra,
                    });
                    index
                }
            };
            Type(u32::try_from(index).unwrap())
        }
    }

    // zig: Builder.zig:12193 structTypeAssumeCapacity
    pub(crate) fn struct_type_assume_capacity(
        &mut self,
        kind: TypeStructureKind,
        fields: &[Type],
    ) -> Type {
        let tag = match kind {
            TypeStructureKind::Normal => TypeTag::Structure,
            TypeStructureKind::Packed => TypeTag::PackedStructure,
        };
        let hash = crate::intern::hash_of(&(tag, fields));
        let found = self.type_map.get_index_adapted(hash, |rhs_index| {
            let rhs_data = self.type_items[rhs_index];
            if rhs_data.tag != tag {
                return false;
            }
            let mut rhs_extra = self.type_extra_data_trail::<TypeStructure>(rhs_data.data);
            let rhs_fields: Vec<Type> = rhs_extra.trail.next(rhs_extra.data.fields_len, self);
            fields == rhs_fields.as_slice()
        });
        let index = match found {
            Some(index) => index,
            None => {
                let index = self.type_map.put_new_assume_capacity(hash);
                let data = self.add_type_extra_assume_capacity(TypeStructure {
                    fields_len: u32::try_from(fields.len()).unwrap(),
                });
                self.type_items.push(TypeItem { tag, data });
                self.type_extra.extend(fields.iter().map(|field| field.0));
                index
            }
        };
        Type(u32::try_from(index).unwrap())
    }

    /// The Zig `Adapter` hashes the `String` key seeded with the tag; any
    /// deterministic hash works (see `crate::intern`). The
    /// `fmtAssumeCapacity("{s}.{d}", ...)` call appends the name's raw bytes,
    /// so non-UTF-8 names stay byte-exact.
    // zig: Builder.zig:12233 opaqueTypeAssumeCapacity
    pub(crate) fn opaque_type_assume_capacity(&mut self, name: String) -> Type {
        let mut id = name;
        if name == String::EMPTY {
            id = self.next_unnamed_type;
            assert!(id != String::NONE);
            self.next_unnamed_type = String(id.0 + 1);
        } else {
            assert!(!name.is_anon());
        }
        loop {
            if let indexmap::map::Entry::Vacant(type_gop) = self.types.entry(id) {
                let type_items = &self.type_items;
                let type_extra = &self.type_extra;
                let gop = self.type_map.get_or_put_assume_capacity_adapted(
                    crate::intern::hash_of(&(TypeTag::NamedStructure, id)),
                    |rhs_index| {
                        let rhs_data = type_items[rhs_index];
                        rhs_data.tag == TypeTag::NamedStructure
                            && id
                                == crate::intern::extra_data_trail::<TypeNamedStructure>(
                                    type_extra,
                                    rhs_data.data,
                                )
                                .data
                                .id
                    },
                );
                assert!(!gop.found_existing);
                let data = crate::intern::add_extra(
                    &mut self.type_extra,
                    &TypeNamedStructure {
                        id,
                        body: Type::NONE,
                    },
                );
                self.type_items.push(TypeItem {
                    tag: TypeTag::NamedStructure,
                    data,
                });
                let result = Type(u32::try_from(gop.index).unwrap());
                type_gop.insert(result);
                return result;
            }

            let unique_gop = self.next_unique_type_id.entry(name).or_insert(2);
            let unique_id = *unique_gop;
            *unique_gop += 1;
            let name_bytes = name.slice(self).unwrap().to_vec();
            self.string_bytes.extend_from_slice(&name_bytes);
            self.string_bytes
                .extend_from_slice(format!(".{unique_id}").as_bytes());
            id = self.trailing_string_assume_capacity();
        }
    }

    /// `ensureUnusedTypeCapacity`: reserves room for `count` types whose extra
    /// data is an `Extra` followed by `trail_len` words.
    // zig: Builder.zig:12280 ensureUnusedTypeCapacity
    pub(crate) fn ensure_unused_type_capacity<Extra: crate::intern::ExtraData>(
        &mut self,
        count: usize,
        trail_len: usize,
    ) {
        self.type_map.ensure_unused_capacity(count);
        self.type_items.reserve(count);
        self.type_extra.reserve(count * (Extra::LEN + trail_len));
    }

    // zig: Builder.zig:12294 getOrPutTypeNoExtraAssumeCapacity
    pub(crate) fn get_or_put_type_no_extra_assume_capacity(
        &mut self,
        item: TypeItem,
    ) -> GetOrPutTypeNoExtraAssumeCapacityResult {
        let type_items = &self.type_items;
        let gop = self
            .type_map
            .get_or_put_assume_capacity_adapted(crate::intern::hash_of(&item), |rhs_index| {
                item.to_bits() == type_items[rhs_index].to_bits()
            });
        if !gop.found_existing {
            self.type_items.push(item);
        }
        GetOrPutTypeNoExtraAssumeCapacityResult {
            new: !gop.found_existing,
            type_: Type(u32::try_from(gop.index).unwrap()),
        }
    }

    // zig: Builder.zig:12318 addTypeExtraAssumeCapacity
    pub(crate) fn add_type_extra_assume_capacity<T: crate::intern::ExtraData>(
        &mut self,
        extra: T,
    ) -> TypeItemExtraIndex {
        crate::intern::add_extra(&mut self.type_extra, &extra)
    }

    // zig: Builder.zig:12353 typeExtraDataTrail
    pub(crate) fn type_extra_data_trail<T: crate::intern::ExtraData>(
        &self,
        index: TypeItemExtraIndex,
    ) -> crate::intern::ExtraDataTrailResult<T, TypeExtraDataTrail> {
        let result = crate::intern::extra_data_trail::<T>(&self.type_extra, index);
        crate::intern::ExtraDataTrailResult {
            data: result.data,
            trail: TypeExtraDataTrail {
                index: result.trail.index,
            },
        }
    }

    // zig: Builder.zig:12376 typeExtraData
    pub(crate) fn type_extra_data<T: crate::intern::ExtraData>(
        &self,
        index: TypeItemExtraIndex,
    ) -> T {
        self.type_extra_data_trail::<T>(index).data
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intern::{ExtraData, add_extra, extra_data_trail};

    #[test]
    fn type_item_layout() {
        let item = TypeItem {
            tag: TypeTag::NamedStructure,
            data: 0xabc_def1,
        };
        assert_eq!(TypeItem::BITS, 32);
        assert_eq!(item.to_bits(), 0xabcd_ef1c);
        assert_eq!(TypeItem::from_bits(0xabcd_ef1c), item);
        let item = TypeItem {
            tag: TypeTag::Integer,
            data: 32,
        };
        assert_eq!(item.to_bits(), 32 << 4 | 3);
    }

    #[test]
    fn enum_values() {
        assert_eq!(TypeTag::NamedStructure as u8, 12);
        assert_eq!(TypeSimple::ALL.len(), 13);
        assert_eq!(TypeSimple::ALL[0], TypeSimple::Void);
        assert_eq!(TypeSimple::ALL[12], TypeSimple::Metadata);
        for (simple, &(_, name)) in TypeSimple::ALL.iter().zip(Type::NAMED) {
            assert_eq!(simple.name(), name);
        }
        assert_eq!(TypeStructureKind::Packed.name(), "packed");
        assert_eq!(Type::PTR_AMDGPU_CONSTANT, Type(22));
        // `Type::format` looks named types up by index.
        for (index, &(ty, _)) in Type::NAMED.iter().enumerate() {
            assert_eq!(ty, Type(index as u32));
        }
    }

    #[test]
    fn extra_data_field_order() {
        assert_eq!(TypeFunction::LEN, 2);
        assert_eq!(TypeTarget::LEN, 3);
        assert_eq!(TypeVector::LEN, 2);
        assert_eq!(TypeArray::LEN, 3);
        assert_eq!(TypeStructure::LEN, 1);
        assert_eq!(TypeNamedStructure::LEN, 2);

        let mut extra = Vec::new();
        let index = add_extra(
            &mut extra,
            &TypeArray {
                len_lo: 1,
                len_hi: 2,
                child: Type::I8,
            },
        );
        assert_eq!(extra, [1, 2, Type::I8.0]);
        let array = extra_data_trail::<TypeArray>(&extra, index).data;
        assert_eq!(array.length(), 2 << 32 | 1);

        let index = add_extra(
            &mut extra,
            &TypeFunction {
                ret: Type::VOID,
                params_len: 2,
            },
        );
        extra.extend([Type::I32.0, Type::PTR.0]);
        let mut result = extra_data_trail::<TypeFunction>(&extra, index);
        assert_eq!(result.data.ret, Type::VOID);
        let params: Vec<Type> = result.trail.next(result.data.params_len, &extra);
        assert_eq!(params, [Type::I32, Type::PTR]);
        assert_eq!(
            extra_data_trail::<TypeNamedStructure>(&[5, 0x8000_0001, u32::MAX], 1).data,
            TypeNamedStructure {
                id: String(0x8000_0001),
                body: Type::NONE,
            }
        );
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

    fn builder(target: &Target) -> Builder {
        Builder::init(Options {
            strip: true,
            name: b"",
            ..Options::new(target)
        })
    }

    fn x86_linux_gnu() -> Target {
        let mut target = Target::x86_64_linux_gnu();
        target.cpu.arch = TargetCpuArch::X86;
        target
    }

    fn amdgcn_amdhsa() -> Target {
        Target {
            cpu: TargetCpu {
                arch: TargetCpuArch::Amdgcn,
                features: Default::default(),
            },
            os: TargetOs {
                tag: TargetOsTag::Amdhsa,
                version_range: TargetOsVersionRange::None,
            },
            abi: TargetAbi::None,
            ofmt: TargetObjectFormat::Elf,
        }
    }

    fn size(size: TypeSize) -> std::string::String {
        match size {
            TypeSize::Fixed(v) => format!("fixed:{v}"),
            TypeSize::Scalable(v) => format!("scalable:{v}"),
        }
    }

    /// The probe's `layout` line.
    fn layout(out: &mut std::string::String, b: &Builder, label: &str, ty: Type, sized_only: bool) {
        write!(out, "layout {label} ty={} sized={}", ty.0, ty.is_sized(b)).unwrap();
        if !sized_only {
            write!(
                out,
                " bits={} store={} alloc={} abi={} pref={}",
                size(ty.bits(b)),
                size(ty.store_size(b)),
                size(ty.alloc_size(b)),
                ty.alignment(TypeAlignmentKind::Abi, b)
                    .to_byte_units()
                    .unwrap(),
                ty.alignment(TypeAlignmentKind::Pref, b)
                    .to_byte_units()
                    .unwrap(),
            )
            .unwrap();
        }
        out.push('\n');
    }

    /// The probe's `layouts` section, built the same way.
    fn layouts(target: &Target) -> std::string::String {
        let mut b = builder(target);
        let b = &mut b;
        let mut out = std::string::String::new();
        let simple = [
            ("label", Type::LABEL),
            ("half", Type::HALF),
            ("bfloat", Type::BFLOAT),
            ("float", Type::FLOAT),
            ("double", Type::DOUBLE),
            ("fp128", Type::FP128),
            ("x86_fp80", Type::X86_FP80),
            ("ppc_fp128", Type::PPC_FP128),
            ("x86_amx", Type::X86_AMX),
            ("i1", Type::I1),
            ("i8", Type::I8),
            ("i16", Type::I16),
            ("i29", Type::I29),
            ("i32", Type::I32),
            ("i64", Type::I64),
            ("i80", Type::I80),
            ("i128", Type::I128),
            ("ptr", Type::PTR),
            ("ptr4", Type::PTR_ADDRSPACE_4),
        ];
        for (label, ty) in simple {
            layout(&mut out, b, label, ty, false);
        }
        for ty in [Type::VOID, Type::X86_MMX, Type::TOKEN, Type::METADATA] {
            layout(&mut out, b, "unsized-or-simple", ty, true);
        }

        let ty = b.int_type(7);
        layout(&mut out, b, "i7", ty, false);
        let ty = b.int_type(33);
        layout(&mut out, b, "i33", ty, false);
        let ty = b.int_type(256);
        layout(&mut out, b, "i256", ty, false);
        let ty = b.int_type(1000);
        layout(&mut out, b, "i1000", ty, false);
        let ty = b.ptr_type(AddrSpace(3));
        layout(&mut out, b, "ptr3", ty, false);
        let ty = b.ptr_type(AddrSpace(7));
        layout(&mut out, b, "ptr7", ty, false);
        let ty = b.ptr_type(AddrSpace(270));
        layout(&mut out, b, "ptr270", ty, false);
        let v4i32 = b.vector_type(TypeVectorKind::Normal, 4, Type::I32);
        layout(&mut out, b, "v4i32", v4i32, false);
        let ty = b.vector_type(TypeVectorKind::Normal, 3, Type::FLOAT);
        layout(&mut out, b, "v3f32", ty, false);
        let ty = b.vector_type(TypeVectorKind::Normal, 3, Type::I8);
        layout(&mut out, b, "v3i8", ty, false);
        let ty = b.vector_type(TypeVectorKind::Normal, 5, Type::I64);
        layout(&mut out, b, "v5i64", ty, false);
        let ty = b.vector_type(TypeVectorKind::Normal, 2, Type::PTR);
        layout(&mut out, b, "v2ptr", ty, false);
        let nxv4i32 = b.vector_type(TypeVectorKind::Scalable, 4, Type::I32);
        layout(&mut out, b, "nxv4i32", nxv4i32, false);
        let ty = b.array_type(3, Type::I80);
        layout(&mut out, b, "a3i80", ty, false);
        let ty = b.array_type(0, Type::I32);
        layout(&mut out, b, "a0i32", ty, false);
        let child = b.vector_type(TypeVectorKind::Normal, 3, Type::FLOAT);
        let ty = b.array_type(10, child);
        layout(&mut out, b, "a10v3f32", ty, false);
        let ty = b.array_type(1 << 32, Type::I8);
        assert_eq!(ty.tag(b), TypeTag::Array);
        layout(&mut out, b, "abig", ty, false);
        let s1 = b.struct_type(TypeStructureKind::Normal, &[Type::I8, Type::I32, Type::I80]);
        layout(&mut out, b, "s_i8_i32_i80", s1, false);
        let ty = b.struct_type(TypeStructureKind::Packed, &[Type::I8, Type::I32, Type::I80]);
        layout(&mut out, b, "p_i8_i32_i80", ty, false);
        let ty = b.struct_type(TypeStructureKind::Normal, &[]);
        layout(&mut out, b, "s_empty", ty, false);
        let ty = b.struct_type(TypeStructureKind::Normal, &[Type::DOUBLE, Type::I8]);
        layout(&mut out, b, "s_f64_i8", ty, false);
        let a2i16 = b.array_type(2, Type::I16);
        let ty = b.struct_type(TypeStructureKind::Normal, &[Type::I8, s1, a2i16]);
        layout(&mut out, b, "s_nested", ty, false);
        let ty = b.struct_type(TypeStructureKind::Normal, &[Type::I8, nxv4i32]);
        layout(&mut out, b, "s_scalable", ty, true);
        let ty = b.fn_type(Type::VOID, &[Type::I32], TypeFunctionKind::Normal);
        layout(&mut out, b, "fn", ty, true);
        let name = b.string(b"named");
        let named = b.opaque_type(name);
        layout(&mut out, b, "opaque", named, true);
        b.named_type_set_body(named, s1);
        layout(&mut out, b, "named", named, false);
        let name = b.string(b"rec");
        let rec = b.opaque_type(name);
        let body = b.struct_type(TypeStructureKind::Normal, &[Type::PTR, rec]);
        b.named_type_set_body(rec, body);
        layout(&mut out, b, "rec", rec, true);
        let name = b.string(b"vrec");
        let vrec = b.opaque_type(name);
        let a2vrec = b.array_type(2, vrec);
        let body = b.struct_type(TypeStructureKind::Normal, &[Type::I8, a2vrec]);
        b.named_type_set_body(vrec, body);
        layout(&mut out, b, "vrec", vrec, true);

        let scalar = [
            ("half", Type::HALF),
            ("bfloat", Type::BFLOAT),
            ("float", Type::FLOAT),
            ("double", Type::DOUBLE),
            ("fp128", Type::FP128),
            ("x86_fp80", Type::X86_FP80),
            ("ppc_fp128", Type::PPC_FP128),
            ("x86_mmx", Type::X86_MMX),
            ("i1", Type::I1),
            ("i29", Type::I29),
            ("i128", Type::I128),
            ("ptr", Type::PTR),
            ("ptr4", Type::PTR_ADDRSPACE_4),
        ];
        for (label, ty) in scalar {
            writeln!(out, "scalarBits {label} {}", ty.scalar_bits(b)).unwrap();
        }
        let ty = b.int_type(7);
        writeln!(out, "scalarBits i7 {}", ty.scalar_bits(b)).unwrap();
        let ty = b.ptr_type(AddrSpace(3));
        writeln!(out, "scalarBits ptr3 {}", ty.scalar_bits(b)).unwrap();
        let ty = b.ptr_type(AddrSpace(7));
        writeln!(out, "scalarBits ptr7 {}", ty.scalar_bits(b)).unwrap();
        writeln!(out, "scalarBits v4i32 {}", v4i32.scalar_bits(b)).unwrap();
        let ty = b.vector_type(TypeVectorKind::Normal, 2, Type::PTR_ADDRSPACE_4);
        writeln!(out, "scalarBits v2ptr4 {}", ty.scalar_bits(b)).unwrap();
        out
    }

    #[test]
    fn layouts_x86_64_linux_gnu() {
        assert_eq!(
            layouts(&Target::x86_64_linux_gnu()),
            probe_section("layouts x86_64-linux-gnu")
        );
    }

    #[test]
    fn layouts_x86_linux_gnu() {
        assert_eq!(
            layouts(&x86_linux_gnu()),
            probe_section("layouts x86-linux-gnu")
        );
    }

    #[test]
    fn layouts_amdgcn_amdhsa() {
        assert_eq!(
            layouts(&amdgcn_amdhsa()),
            probe_section("layouts amdgcn-amdhsa-none")
        );
    }

    #[test]
    fn is_sized_visited_only_reports_recursion_as_unsized() {
        let mut b = builder(&Target::x86_64_linux_gnu());
        let s = b.struct_type(TypeStructureKind::Normal, &[Type::I8]);
        let mut visited = TypeIsSizedVisited::new();
        // gleamx fix: a finished struct leaves the visited set, so checking it
        // again (or a struct that contains it twice) still says sized.
        assert!(s.is_sized_visited(&mut visited, &b));
        assert!(visited.is_empty());
        assert!(s.is_sized_visited(&mut visited, &b));
        let pair = b.struct_type(TypeStructureKind::Normal, &[s, s]);
        assert!(pair.is_sized(&b));
        let named_pair_name = b.string(b"Pair");
        let named_pair = b.opaque_type(named_pair_name);
        b.named_type_set_body(named_pair, pair);
        let nested = b.struct_type(TypeStructureKind::Packed, &[named_pair, s, pair]);
        assert!(nested.is_sized(&b));
        assert!(b.array_type(3, pair).is_sized(&b));
        // A struct that contains itself is still unsized.
        let recursive_name = b.string(b"Recursive");
        let recursive = b.opaque_type(recursive_name);
        let body = b.struct_type(TypeStructureKind::Normal, &[Type::I8, recursive]);
        b.named_type_set_body(recursive, body);
        assert!(!recursive.is_sized(&b));
        assert!(
            !b.struct_type(TypeStructureKind::Normal, &[s, recursive])
                .is_sized(&b)
        );
        // Leaf types do not consult the visited set.
        assert!(Type::I8.is_sized_visited(&mut visited, &b));
        let v = b.vector_type(TypeVectorKind::Scalable, 2, Type::I8);
        assert!(v.is_sized_visited(&mut visited, &b));
        let a = b.array_type(1 << 33, Type::I8);
        assert!(a.is_sized_visited(&mut visited, &b));
    }

    #[test]
    #[should_panic]
    fn is_sized_none_is_unreachable() {
        let b = builder(&Target::x86_64_linux_gnu());
        let _ = Type::NONE.is_sized(&b);
    }

    #[test]
    #[should_panic(expected = "TODO: implement targetLayoutType")]
    fn is_sized_target_type_needs_target_layout_type() {
        let mut b = builder(&Target::x86_64_linux_gnu());
        // No constructor makes `target` types yet; add the item directly.
        b.type_items.push(TypeItem {
            tag: TypeTag::Target,
            data: 0,
        });
        let ty = Type(b.type_items.len() as u32 - 1);
        let _ = ty.is_sized(&b);
    }

    #[test]
    #[should_panic]
    fn scalar_bits_of_void_is_unreachable() {
        let b = builder(&Target::x86_64_linux_gnu());
        let _ = Type::VOID.scalar_bits(&b);
    }

    #[test]
    #[should_panic]
    fn scalar_bits_of_struct_is_unreachable() {
        let mut b = builder(&Target::x86_64_linux_gnu());
        let s = b.struct_type(TypeStructureKind::Normal, &[Type::I8]);
        let _ = s.scalar_bits(&b);
    }

    #[test]
    #[should_panic]
    fn bits_of_x86_mmx_is_unreachable() {
        let b = builder(&Target::x86_64_linux_gnu());
        let _ = Type::X86_MMX.bits(&b);
    }

    #[test]
    #[should_panic]
    fn alignment_of_function_is_unreachable() {
        let mut b = builder(&Target::x86_64_linux_gnu());
        let f = b.fn_type(Type::VOID, &[], TypeFunctionKind::Normal);
        let _ = f.alignment(TypeAlignmentKind::Abi, &b);
    }

    /// The probe's `opaque` section.
    #[test]
    fn opaque_type_names() {
        let mut b = builder(&Target::x86_64_linux_gnu());
        let mut out = std::string::String::new();
        let t = b.string(b"t");
        let t2 = b.string(b"t.2");
        let u = b.string(b"u");
        for (i, name) in [t, t, String::EMPTY, String::EMPTY, t2, t, u]
            .into_iter()
            .enumerate()
        {
            let ty = b.opaque_type(name);
            let item = b.type_items[ty.0 as usize];
            assert_eq!(item.tag, TypeTag::NamedStructure);
            let extra = b.type_extra_data::<TypeNamedStructure>(item.data);
            assert_eq!(extra.body, Type::NONE);
            assert_eq!(b.types.get(&extra.id), Some(&ty));
            write!(out, "opaque{i} ty={} id=", ty.0).unwrap();
            match extra.id.slice(&b) {
                Some(s) => write!(out, "\"{}\"", std::str::from_utf8(s).unwrap()).unwrap(),
                None => write!(out, "anon{}", extra.id.0).unwrap(),
            }
            out.push('\n');
        }
        writeln!(
            out,
            "types {} next_unnamed_type={}",
            b.type_items.len(),
            b.next_unnamed_type.0
        )
        .unwrap();
        assert_eq!(out, probe_section("opaque"));
        assert_eq!(b.next_unique_type_id.get(&t), Some(&4));
        assert_eq!(b.next_unique_type_id.get(&t2), Some(&3));
    }

    #[test]
    fn opaque_type_keeps_non_utf8_names_exact() {
        let mut b = builder(&Target::x86_64_linux_gnu());
        let name = b.string(b"\xff\xfe");
        let first = b.opaque_type(name);
        let second = b.opaque_type(name);
        assert_ne!(first, second);
        let id = b
            .type_extra_data::<TypeNamedStructure>(b.type_items[second.0 as usize].data)
            .id;
        assert_eq!(id.slice(&b), Some(&b"\xff\xfe.2"[..]));
    }

    #[test]
    #[should_panic]
    fn opaque_type_rejects_anonymous_names() {
        let mut b = builder(&Target::x86_64_linux_gnu());
        let _ = b.opaque_type(String(0));
    }
}
