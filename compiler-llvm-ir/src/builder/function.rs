//! Finished functions: `Function`, `Function.Instruction`, `DebugLocation` (Builder.zig 5303-6452).
//!
//! Ported from the Zig compiler's `lib/std/zig/llvm/Builder.zig` (Zig 0.17.1),
//! https://codeberg.org/ziglang/zig, MIT licensed. See `UPSTREAM.md`.

use super::*;

use crate::intern::HashMap;

use crate::intern::{ExtraData, ExtraDataTrail, ExtraDataTrailResult, ExtraWord};

/// A finished function body (or a declaration, when `instructions` is empty).
#[derive(Clone, Debug)]
pub struct Function {
    pub global: GlobalIndex,
    /// Zig default: `CallConv.default`.
    pub call_conv: CallConv,
    /// Zig default: `.none`.
    pub attributes: FunctionAttributes,
    /// Zig default: `.none`.
    pub section: String,
    /// Zig default: `.none`.
    // zig: reference/Builder.zig:5551 Function.comdat (Roc addition)
    pub comdat: ComdatIndex,
    /// Zig default: `.default`.
    pub alignment: Alignment,
    pub blocks: Vec<FunctionBlock>,
    pub instructions: Vec<FunctionInstruction>,
    /// Zig `[*]const String`, one per instruction.
    pub names: Vec<String>,
    /// Zig `[*]const u32`, one per instruction.
    pub value_indices: Vec<u32>,
    pub strip: bool,
    pub debug_locations: HashMap<FunctionInstructionIndex, DebugLocation>,
    pub debug_values: Vec<FunctionInstructionIndex>,
    pub extra: Vec<u32>,
}

impl Function {
    /// A `Function` struct literal giving only the fields without Zig
    /// defaults (`.{ .global = global, .strip = strip }`).
    pub fn new(global: GlobalIndex, strip: bool) -> Function {
        Function {
            global,
            call_conv: CallConv::DEFAULT,
            attributes: FunctionAttributes::NONE,
            section: String::NONE,
            comdat: ComdatIndex::NONE,
            alignment: Alignment::DEFAULT,
            blocks: Vec::new(),
            instructions: Vec::new(),
            names: Vec::new(),
            value_indices: Vec::new(),
            strip,
            debug_locations: HashMap::default(),
            debug_values: Vec::new(),
            extra: Vec::new(),
        }
    }
}

/// `Function.Index`: an index into `Builder.functions`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(transparent)]
pub struct FunctionIndex(pub u32);

crate::impl_packed_newtype!(FunctionIndex => 32);
crate::impl_extra_word_newtype!(FunctionIndex);

impl FunctionIndex {
    pub const NONE: FunctionIndex = FunctionIndex(u32::MAX);

    // zig: Builder.zig:5322 ptr
    pub fn ptr(self, builder: &mut Builder) -> &mut Function {
        &mut builder.functions[self.0 as usize]
    }

    // zig: Builder.zig:5326 ptrConst
    pub fn ptr_const(self, builder: &Builder) -> &Function {
        &builder.functions[self.0 as usize]
    }

    // zig: Builder.zig:5330 name
    pub fn name(self, builder: &Builder) -> StrtabString {
        self.ptr_const(builder).global.name(builder)
    }

    // zig: Builder.zig:5334 rename
    pub fn rename(self, new_name: StrtabString, builder: &mut Builder) {
        let global = self.ptr_const(builder).global;
        global.rename(new_name, builder)
    }

    // zig: Builder.zig:5338 typeOf
    pub fn type_of(self, builder: &Builder) -> Type {
        self.ptr_const(builder).global.type_of(builder)
    }

    // zig: Builder.zig:5342 toConst
    pub fn to_const(self, builder: &Builder) -> Constant {
        self.ptr_const(builder).global.to_const()
    }

    // zig: Builder.zig:5346 toValue
    pub fn to_value(self, builder: &Builder) -> Value {
        self.to_const(builder).to_value()
    }

    // zig: Builder.zig:5350 setLinkage
    pub fn set_linkage(self, linkage: Linkage, builder: &mut Builder) {
        let global = self.ptr_const(builder).global;
        global.set_linkage(linkage, builder)
    }

    // zig: Builder.zig:5354 setUnnamedAddr
    pub fn set_unnamed_addr(self, unnamed_addr: UnnamedAddr, builder: &mut Builder) {
        let global = self.ptr_const(builder).global;
        global.set_unnamed_addr(unnamed_addr, builder)
    }

    // zig: Builder.zig:5358 setCallConv
    pub fn set_call_conv(self, call_conv: CallConv, builder: &mut Builder) {
        self.ptr(builder).call_conv = call_conv;
    }

    // zig: reference/Builder.zig:5606 setComdat (Roc addition)
    pub fn set_comdat(self, comdat: ComdatIndex, builder: &mut Builder) {
        self.ptr(builder).comdat = comdat;
    }

    // zig: Builder.zig:5362 setAttributes
    pub fn set_attributes(
        self,
        new_function_attributes: FunctionAttributes,
        builder: &mut Builder,
    ) {
        self.ptr(builder).attributes = new_function_attributes;
    }

    // zig: Builder.zig:5370 getAttributes
    pub fn get_attributes(self, builder: &mut Builder) -> FunctionAttributes {
        self.ptr(builder).attributes
    }

    // zig: Builder.zig:5374 setSection
    pub fn set_section(self, section: String, builder: &mut Builder) {
        self.ptr(builder).section = section;
    }

    // zig: Builder.zig:5378 setAlignment
    pub fn set_alignment(self, alignment: Alignment, builder: &mut Builder) {
        self.ptr(builder).alignment = alignment;
    }

    // zig: Builder.zig:5382 setSubprogram
    pub fn set_subprogram(self, subprogram: Metadata, builder: &mut Builder) {
        let global = self.ptr_const(builder).global;
        global.set_debug_metadata(subprogram, builder)
    }

    // zig: Builder.zig:5386 getSubprogram
    pub fn get_subprogram(self, builder: &Builder) -> MetadataOptional {
        self.ptr_const(builder).global.get_debug_metadata(builder)
    }
}

/// `Function.Block`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct FunctionBlock {
    pub instruction: FunctionInstructionIndex,
}

/// `Function.Block.Index` (`WipFunction.Block.Index`).
pub type FunctionBlockIndex = WipFunctionBlockIndex;

/// `Function.Instruction`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct FunctionInstruction {
    pub tag: FunctionInstructionTag,
    pub data: u32,
}

crate::zig_enum! {
    /// `Function.Instruction.Tag`.
    pub enum FunctionInstructionTag: u8, bits = 8 {
        Add = 0 => "add",
        AddNsw = 1 => "add nsw",
        AddNuw = 2 => "add nuw",
        AddNuwNsw = 3 => "add nuw nsw",
        Addrspacecast = 4 => "addrspacecast",
        Alloca = 5 => "alloca",
        AllocaInalloca = 6 => "alloca inalloca",
        And = 7 => "and",
        Arg = 8 => "arg",
        Ashr = 9 => "ashr",
        AshrExact = 10 => "ashr exact",
        Atomicrmw = 11 => "atomicrmw",
        Bitcast = 12 => "bitcast",
        Block = 13 => "block",
        Br = 14 => "br",
        BrCond = 15 => "br_cond",
        Call = 16 => "call",
        CallFast = 17 => "call fast",
        Cmpxchg = 18 => "cmpxchg",
        CmpxchgWeak = 19 => "cmpxchg weak",
        Extractelement = 20 => "extractelement",
        Extractvalue = 21 => "extractvalue",
        Fadd = 22 => "fadd",
        FaddFast = 23 => "fadd fast",
        FcmpFalse = 24 => "fcmp false",
        FcmpFastFalse = 25 => "fcmp fast false",
        FcmpFastOeq = 26 => "fcmp fast oeq",
        FcmpFastOge = 27 => "fcmp fast oge",
        FcmpFastOgt = 28 => "fcmp fast ogt",
        FcmpFastOle = 29 => "fcmp fast ole",
        FcmpFastOlt = 30 => "fcmp fast olt",
        FcmpFastOne = 31 => "fcmp fast one",
        FcmpFastOrd = 32 => "fcmp fast ord",
        FcmpFastTrue = 33 => "fcmp fast true",
        FcmpFastUeq = 34 => "fcmp fast ueq",
        FcmpFastUge = 35 => "fcmp fast uge",
        FcmpFastUgt = 36 => "fcmp fast ugt",
        FcmpFastUle = 37 => "fcmp fast ule",
        FcmpFastUlt = 38 => "fcmp fast ult",
        FcmpFastUne = 39 => "fcmp fast une",
        FcmpFastUno = 40 => "fcmp fast uno",
        FcmpOeq = 41 => "fcmp oeq",
        FcmpOge = 42 => "fcmp oge",
        FcmpOgt = 43 => "fcmp ogt",
        FcmpOle = 44 => "fcmp ole",
        FcmpOlt = 45 => "fcmp olt",
        FcmpOne = 46 => "fcmp one",
        FcmpOrd = 47 => "fcmp ord",
        FcmpTrue = 48 => "fcmp true",
        FcmpUeq = 49 => "fcmp ueq",
        FcmpUge = 50 => "fcmp uge",
        FcmpUgt = 51 => "fcmp ugt",
        FcmpUle = 52 => "fcmp ule",
        FcmpUlt = 53 => "fcmp ult",
        FcmpUne = 54 => "fcmp une",
        FcmpUno = 55 => "fcmp uno",
        Fdiv = 56 => "fdiv",
        FdivFast = 57 => "fdiv fast",
        Fence = 58 => "fence",
        Fmul = 59 => "fmul",
        FmulFast = 60 => "fmul fast",
        Fneg = 61 => "fneg",
        FnegFast = 62 => "fneg fast",
        Fpext = 63 => "fpext",
        Fptosi = 64 => "fptosi",
        Fptoui = 65 => "fptoui",
        Fptrunc = 66 => "fptrunc",
        // gleamx fix: `freeze`, which upstream lacks (`WipFunction::freeze`).
        Freeze = 67 => "freeze",
        Frem = 68 => "frem",
        FremFast = 69 => "frem fast",
        Fsub = 70 => "fsub",
        FsubFast = 71 => "fsub fast",
        Getelementptr = 72 => "getelementptr",
        GetelementptrInbounds = 73 => "getelementptr inbounds",
        IcmpEq = 74 => "icmp eq",
        IcmpNe = 75 => "icmp ne",
        IcmpSge = 76 => "icmp sge",
        IcmpSgt = 77 => "icmp sgt",
        IcmpSle = 78 => "icmp sle",
        IcmpSlt = 79 => "icmp slt",
        IcmpUge = 80 => "icmp uge",
        IcmpUgt = 81 => "icmp ugt",
        IcmpUle = 82 => "icmp ule",
        IcmpUlt = 83 => "icmp ult",
        Indirectbr = 84 => "indirectbr",
        Insertelement = 85 => "insertelement",
        Insertvalue = 86 => "insertvalue",
        Inttoptr = 87 => "inttoptr",
        Load = 88 => "load",
        LoadAtomic = 89 => "load atomic",
        Lshr = 90 => "lshr",
        LshrExact = 91 => "lshr exact",
        Mul = 92 => "mul",
        MulNsw = 93 => "mul nsw",
        MulNuw = 94 => "mul nuw",
        MulNuwNsw = 95 => "mul nuw nsw",
        MusttailCall = 96 => "musttail call",
        MusttailCallFast = 97 => "musttail call fast",
        NotailCall = 98 => "notail call",
        NotailCallFast = 99 => "notail call fast",
        Or = 100 => "or",
        Phi = 101 => "phi",
        PhiFast = 102 => "phi fast",
        Ptrtoint = 103 => "ptrtoint",
        Ret = 104 => "ret",
        RetVoid = 105 => "ret void",
        Sdiv = 106 => "sdiv",
        SdivExact = 107 => "sdiv exact",
        Select = 108 => "select",
        SelectFast = 109 => "select fast",
        Sext = 110 => "sext",
        Shl = 111 => "shl",
        ShlNsw = 112 => "shl nsw",
        ShlNuw = 113 => "shl nuw",
        ShlNuwNsw = 114 => "shl nuw nsw",
        Shufflevector = 115 => "shufflevector",
        Sitofp = 116 => "sitofp",
        Srem = 117 => "srem",
        Store = 118 => "store",
        StoreAtomic = 119 => "store atomic",
        Sub = 120 => "sub",
        SubNsw = 121 => "sub nsw",
        SubNuw = 122 => "sub nuw",
        SubNuwNsw = 123 => "sub nuw nsw",
        Switch = 124 => "switch",
        TailCall = 125 => "tail call",
        TailCallFast = 126 => "tail call fast",
        Trunc = 127 => "trunc",
        TruncNuw = 128 => "trunc nuw",
        TruncNsw = 129 => "trunc nsw",
        TruncNuwNsw = 130 => "trunc nuw nsw",
        Udiv = 131 => "udiv",
        UdivExact = 132 => "udiv exact",
        Urem = 133 => "urem",
        Uitofp = 134 => "uitofp",
        Unreachable = 135 => "unreachable",
        VaArg = 136 => "va_arg",
        Xor = 137 => "xor",
        Zext = 138 => "zext",
    }
}

impl FunctionInstructionTag {
    // zig: Builder.zig:5541 toBinaryOpcode
    pub fn to_binary_opcode(self) -> BinaryOpcode {
        use FunctionInstructionTag as T;
        match self {
            T::Add | T::AddNsw | T::AddNuw | T::AddNuwNsw | T::Fadd | T::FaddFast => {
                BinaryOpcode::Add
            }
            T::Sub | T::SubNsw | T::SubNuw | T::SubNuwNsw | T::Fsub | T::FsubFast => {
                BinaryOpcode::Sub
            }
            T::Sdiv | T::SdivExact | T::Fdiv | T::FdivFast => BinaryOpcode::Sdiv,
            T::Fmul | T::FmulFast | T::Mul | T::MulNsw | T::MulNuw | T::MulNuwNsw => {
                BinaryOpcode::Mul
            }
            T::Srem | T::Frem | T::FremFast => BinaryOpcode::Srem,
            T::Udiv | T::UdivExact => BinaryOpcode::Udiv,
            T::Shl | T::ShlNsw | T::ShlNuw | T::ShlNuwNsw => BinaryOpcode::Shl,
            T::Lshr | T::LshrExact => BinaryOpcode::Lshr,
            T::Ashr | T::AshrExact => BinaryOpcode::Ashr,
            T::And => BinaryOpcode::And,
            T::Or => BinaryOpcode::Or,
            T::Xor => BinaryOpcode::Xor,
            T::Urem => BinaryOpcode::Urem,
            _ => unreachable!(),
        }
    }

    /// Does not accept `.@"trunc nuw"`, `.@"trunc nsw"`, or `.@"trunc nuw nsw"`, because
    /// they do not have distinct `CastOpcode` values, and are instead encoded in bitcode
    /// using flags on a normal `trunc` operation.
    // zig: Builder.zig:5598 toCastOpcode
    pub(crate) fn to_cast_opcode(self) -> CastOpcode {
        use FunctionInstructionTag as T;
        match self {
            T::Trunc => CastOpcode::Trunc,
            T::Zext => CastOpcode::Zext,
            T::Sext => CastOpcode::Sext,
            T::Fptoui => CastOpcode::Fptoui,
            T::Fptosi => CastOpcode::Fptosi,
            T::Uitofp => CastOpcode::Uitofp,
            T::Sitofp => CastOpcode::Sitofp,
            T::Fptrunc => CastOpcode::Fptrunc,
            T::Fpext => CastOpcode::Fpext,
            T::Ptrtoint => CastOpcode::Ptrtoint,
            T::Inttoptr => CastOpcode::Inttoptr,
            T::Bitcast => CastOpcode::Bitcast,
            T::Addrspacecast => CastOpcode::Addrspacecast,
            _ => unreachable!(),
        }
    }

    // zig: Builder.zig:5617 toCmpPredicate
    pub fn to_cmp_predicate(self) -> CmpPredicate {
        use FunctionInstructionTag as T;
        match self {
            T::FcmpFalse | T::FcmpFastFalse => CmpPredicate::FcmpFalse,
            T::FcmpOeq | T::FcmpFastOeq => CmpPredicate::FcmpOeq,
            T::FcmpOge | T::FcmpFastOge => CmpPredicate::FcmpOge,
            T::FcmpOgt | T::FcmpFastOgt => CmpPredicate::FcmpOgt,
            T::FcmpOle | T::FcmpFastOle => CmpPredicate::FcmpOle,
            T::FcmpOlt | T::FcmpFastOlt => CmpPredicate::FcmpOlt,
            T::FcmpOne | T::FcmpFastOne => CmpPredicate::FcmpOne,
            T::FcmpOrd | T::FcmpFastOrd => CmpPredicate::FcmpOrd,
            T::FcmpTrue | T::FcmpFastTrue => CmpPredicate::FcmpTrue,
            T::FcmpUeq | T::FcmpFastUeq => CmpPredicate::FcmpUeq,
            T::FcmpUge | T::FcmpFastUge => CmpPredicate::FcmpUge,
            T::FcmpUgt | T::FcmpFastUgt => CmpPredicate::FcmpUgt,
            T::FcmpUle | T::FcmpFastUle => CmpPredicate::FcmpUle,
            T::FcmpUlt | T::FcmpFastUlt => CmpPredicate::FcmpUlt,
            T::FcmpUne | T::FcmpFastUne => CmpPredicate::FcmpUne,
            T::FcmpUno | T::FcmpFastUno => CmpPredicate::FcmpUno,
            T::IcmpEq => CmpPredicate::IcmpEq,
            T::IcmpNe => CmpPredicate::IcmpNe,
            T::IcmpSge => CmpPredicate::IcmpSge,
            T::IcmpSgt => CmpPredicate::IcmpSgt,
            T::IcmpSle => CmpPredicate::IcmpSle,
            T::IcmpSlt => CmpPredicate::IcmpSlt,
            T::IcmpUge => CmpPredicate::IcmpUge,
            T::IcmpUgt => CmpPredicate::IcmpUgt,
            T::IcmpUle => CmpPredicate::IcmpUle,
            T::IcmpUlt => CmpPredicate::IcmpUlt,
            _ => unreachable!(),
        }
    }
}

/// `Function.Instruction.Index`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(transparent)]
pub struct FunctionInstructionIndex(pub u32);

crate::impl_packed_newtype!(FunctionInstructionIndex => 32);
crate::impl_extra_word_newtype!(FunctionInstructionIndex);

impl FunctionInstructionIndex {
    pub const NONE: FunctionInstructionIndex = FunctionInstructionIndex(0x7fff_ffff);

    // zig: Builder.zig:5686 name
    pub fn name(self, function: &Function) -> String {
        function.names[self.0 as usize]
    }

    // zig: Builder.zig:5690 valueIndex
    pub fn value_index(self, function: &Function) -> u32 {
        function.value_indices[self.0 as usize]
    }

    // zig: Builder.zig:5694 toValue
    pub fn to_value(self) -> Value {
        Value(self.0)
    }

    // zig: Builder.zig:5698 isTerminatorWip
    pub fn is_terminator_wip(self, wip: &WipFunction<'_>) -> bool {
        use FunctionInstructionTag as T;
        matches!(
            wip.instructions[self.0 as usize].tag,
            T::Br | T::BrCond | T::Indirectbr | T::Ret | T::RetVoid | T::Switch | T::Unreachable
        )
    }

    // zig: Builder.zig:5712 hasResultWip
    pub fn has_result_wip(self, wip: &mut WipFunction<'_>) -> bool {
        use FunctionInstructionTag as T;
        match wip.instructions[self.0 as usize].tag {
            T::Br
            | T::BrCond
            | T::Fence
            | T::Indirectbr
            | T::Ret
            | T::RetVoid
            | T::Store
            | T::StoreAtomic
            | T::Switch
            | T::Unreachable
            | T::Block => false,
            T::Call
            | T::CallFast
            | T::MusttailCall
            | T::MusttailCallFast
            | T::NotailCall
            | T::NotailCallFast
            | T::TailCall
            | T::TailCallFast => self.type_of_wip(wip) != Type::VOID,
            _ => true,
        }
    }

    /// Takes `&mut WipFunction` (upstream: `*const WipFunction`) because
    /// computing some result types interns them in `wip.builder`.
    // zig: Builder.zig:5739 typeOfWip
    pub fn type_of_wip(self, wip: &mut WipFunction<'_>) -> Type {
        use FunctionInstructionTag as T;
        let instruction = wip.instructions[self.0 as usize];
        match instruction.tag {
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
            | T::Xor => wip
                .extra_data::<FunctionInstructionBinary>(instruction.data)
                .lhs
                .type_of_wip(wip),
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
            | T::Zext => {
                wip.extra_data::<FunctionInstructionCast>(instruction.data)
                    .type_
            }
            T::Alloca | T::AllocaInalloca => {
                let addr_space = wip
                    .extra_data::<FunctionInstructionAlloca>(instruction.data)
                    .info
                    .addr_space;
                wip.builder.ptr_type_assume_capacity(addr_space)
            }
            T::Arg => wip
                .function
                .type_of(wip.builder)
                .function_parameters(wip.builder)[instruction.data as usize],
            T::Atomicrmw => wip
                .extra_data::<FunctionInstructionAtomicRmw>(instruction.data)
                .val
                .type_of_wip(wip),
            T::Block => Type::LABEL,
            T::Br
            | T::BrCond
            | T::Fence
            | T::Indirectbr
            | T::Ret
            | T::RetVoid
            | T::Store
            | T::StoreAtomic
            | T::Switch
            | T::Unreachable => Type::NONE,
            T::Call
            | T::CallFast
            | T::MusttailCall
            | T::MusttailCallFast
            | T::NotailCall
            | T::NotailCallFast
            | T::TailCall
            | T::TailCallFast => wip
                .extra_data::<FunctionInstructionCall>(instruction.data)
                .ty
                .function_return(wip.builder),
            T::Cmpxchg | T::CmpxchgWeak => {
                let cmp_ty = wip
                    .extra_data::<FunctionInstructionCmpXchg>(instruction.data)
                    .cmp
                    .type_of_wip(wip);
                wip.builder
                    .struct_type_assume_capacity(TypeStructureKind::Normal, &[cmp_ty, Type::I1])
            }
            T::Extractelement => wip
                .extra_data::<FunctionInstructionExtractElement>(instruction.data)
                .val
                .type_of_wip(wip)
                .child_type(wip.builder),
            T::Extractvalue => {
                let mut extra =
                    wip.extra_data_trail::<FunctionInstructionExtractValue>(instruction.data);
                let indices: Vec<u32> = extra.trail.next(extra.data.indices_len, wip);
                extra
                    .data
                    .val
                    .type_of_wip(wip)
                    .child_type_at(&indices, wip.builder)
            }
            T::FcmpFalse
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
            | T::IcmpUlt => wip
                .extra_data::<FunctionInstructionBinary>(instruction.data)
                .lhs
                .type_of_wip(wip)
                .change_scalar_assume_capacity(Type::I1, wip.builder),
            // gleamx fix: `freeze` has its operand's type.
            T::Fneg | T::FnegFast | T::Freeze => Value(instruction.data).type_of_wip(wip),
            T::Getelementptr | T::GetelementptrInbounds => {
                let mut extra =
                    wip.extra_data_trail::<FunctionInstructionGetElementPtr>(instruction.data);
                let indices: Vec<Value> = extra.trail.next(extra.data.indices_len, wip);
                let base_ty = extra.data.base.type_of_wip(wip);
                if !base_ty.is_vector(wip.builder) {
                    for index in indices {
                        let index_ty = index.type_of_wip(wip);
                        if !index_ty.is_vector(wip.builder) {
                            continue;
                        }
                        return index_ty.change_scalar_assume_capacity(base_ty, wip.builder);
                    }
                }
                base_ty
            }
            T::Insertelement => wip
                .extra_data::<FunctionInstructionInsertElement>(instruction.data)
                .val
                .type_of_wip(wip),
            T::Insertvalue => wip
                .extra_data::<FunctionInstructionInsertValue>(instruction.data)
                .val
                .type_of_wip(wip),
            T::Load | T::LoadAtomic => {
                wip.extra_data::<FunctionInstructionLoad>(instruction.data)
                    .type_
            }
            T::Phi | T::PhiFast => {
                wip.extra_data::<FunctionInstructionPhi>(instruction.data)
                    .type_
            }
            T::Select | T::SelectFast => wip
                .extra_data::<FunctionInstructionSelect>(instruction.data)
                .lhs
                .type_of_wip(wip),
            T::Shufflevector => {
                let extra = wip.extra_data::<FunctionInstructionShuffleVector>(instruction.data);
                let lhs_ty = extra.lhs.type_of_wip(wip);
                let mask_len = extra.mask.type_of_wip(wip).vector_len(wip.builder);
                lhs_ty.change_length_assume_capacity(mask_len, wip.builder)
            }
            T::VaArg => {
                wip.extra_data::<FunctionInstructionVaArg>(instruction.data)
                    .type_
            }
        }
    }

    // zig: Builder.zig:5923 typeOf
    pub fn type_of(self, function_index: FunctionIndex, builder: &mut Builder) -> Type {
        use FunctionInstructionTag as T;
        let function = function_index.ptr_const(builder);
        let instruction = function.instructions[self.0 as usize];
        match instruction.tag {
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
            | T::Xor => function
                .extra_data::<FunctionInstructionBinary>(instruction.data)
                .lhs
                .type_of(function_index, builder),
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
            | T::Zext => {
                function
                    .extra_data::<FunctionInstructionCast>(instruction.data)
                    .type_
            }
            T::Alloca | T::AllocaInalloca => {
                let addr_space = function
                    .extra_data::<FunctionInstructionAlloca>(instruction.data)
                    .info
                    .addr_space;
                builder.ptr_type_assume_capacity(addr_space)
            }
            T::Arg => function
                .global
                .type_of(builder)
                .function_parameters(builder)[instruction.data as usize],
            T::Atomicrmw => function
                .extra_data::<FunctionInstructionAtomicRmw>(instruction.data)
                .val
                .type_of(function_index, builder),
            T::Block => Type::LABEL,
            T::Br
            | T::BrCond
            | T::Fence
            | T::Indirectbr
            | T::Ret
            | T::RetVoid
            | T::Store
            | T::StoreAtomic
            | T::Switch
            | T::Unreachable => Type::NONE,
            T::Call
            | T::CallFast
            | T::MusttailCall
            | T::MusttailCallFast
            | T::NotailCall
            | T::NotailCallFast
            | T::TailCall
            | T::TailCallFast => function
                .extra_data::<FunctionInstructionCall>(instruction.data)
                .ty
                .function_return(builder),
            T::Cmpxchg | T::CmpxchgWeak => {
                let cmp_ty = function
                    .extra_data::<FunctionInstructionCmpXchg>(instruction.data)
                    .cmp
                    .type_of(function_index, builder);
                builder.struct_type_assume_capacity(TypeStructureKind::Normal, &[cmp_ty, Type::I1])
            }
            T::Extractelement => function
                .extra_data::<FunctionInstructionExtractElement>(instruction.data)
                .val
                .type_of(function_index, builder)
                .child_type(builder),
            T::Extractvalue => {
                let mut extra =
                    function.extra_data_trail::<FunctionInstructionExtractValue>(instruction.data);
                let indices: Vec<u32> = extra.trail.next(extra.data.indices_len, function);
                extra
                    .data
                    .val
                    .type_of(function_index, builder)
                    .child_type_at(&indices, builder)
            }
            T::FcmpFalse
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
            | T::IcmpUlt => function
                .extra_data::<FunctionInstructionBinary>(instruction.data)
                .lhs
                .type_of(function_index, builder)
                .change_scalar_assume_capacity(Type::I1, builder),
            // gleamx fix: `freeze` has its operand's type.
            T::Fneg | T::FnegFast | T::Freeze => {
                Value(instruction.data).type_of(function_index, builder)
            }
            T::Getelementptr | T::GetelementptrInbounds => {
                let mut extra =
                    function.extra_data_trail::<FunctionInstructionGetElementPtr>(instruction.data);
                let indices: Vec<Value> = extra.trail.next(extra.data.indices_len, function);
                let base_ty = extra.data.base.type_of(function_index, builder);
                if !base_ty.is_vector(builder) {
                    for index in indices {
                        let index_ty = index.type_of(function_index, builder);
                        if !index_ty.is_vector(builder) {
                            continue;
                        }
                        return index_ty.change_scalar_assume_capacity(base_ty, builder);
                    }
                }
                base_ty
            }
            T::Insertelement => function
                .extra_data::<FunctionInstructionInsertElement>(instruction.data)
                .val
                .type_of(function_index, builder),
            T::Insertvalue => function
                .extra_data::<FunctionInstructionInsertValue>(instruction.data)
                .val
                .type_of(function_index, builder),
            T::Load | T::LoadAtomic => {
                function
                    .extra_data::<FunctionInstructionLoad>(instruction.data)
                    .type_
            }
            T::Phi | T::PhiFast => {
                function
                    .extra_data::<FunctionInstructionPhi>(instruction.data)
                    .type_
            }
            T::Select | T::SelectFast => function
                .extra_data::<FunctionInstructionSelect>(instruction.data)
                .lhs
                .type_of(function_index, builder),
            T::Shufflevector => {
                let extra =
                    function.extra_data::<FunctionInstructionShuffleVector>(instruction.data);
                let lhs_ty = extra.lhs.type_of(function_index, builder);
                let mask_len = extra
                    .mask
                    .type_of(function_index, builder)
                    .vector_len(builder);
                lhs_ty.change_length_assume_capacity(mask_len, builder)
            }
            T::VaArg => {
                function
                    .extra_data::<FunctionInstructionVaArg>(instruction.data)
                    .type_
            }
        }
    }

    // zig: Builder.zig:6123 format
    pub(crate) fn format<W: std::fmt::Write + ?Sized>(
        data: &FunctionInstructionIndexFormatData<'_>,
        w: &mut W,
    ) -> std::fmt::Result {
        let mut builder_ref = data.builder.borrow_mut();
        let builder: &mut Builder = &mut builder_ref;
        if data.flags.comma {
            if data.instruction == FunctionInstructionIndex::NONE {
                return Ok(());
            }
            w.write_char(',')?;
        }
        if data.flags.space {
            if data.instruction == FunctionInstructionIndex::NONE {
                return Ok(());
            }
            w.write_char(' ')?;
        }
        if data.flags.percent {
            let ty = data.instruction.type_of(data.function, builder);
            Type::format(ty.fmt(builder, TypeFormatDataMode::Percent), w)?;
            w.write_char(' ')?;
        }
        assert!(data.instruction != FunctionInstructionIndex::NONE);
        let name = data.instruction.name(data.function.ptr_const(builder));
        w.write_char('%')?;
        String::format(name.fmt(builder), w)
    }

    // zig: Builder.zig:6141 fmt
    pub fn fmt(
        self,
        function: FunctionIndex,
        builder: &mut Builder,
        flags: FormatFlags,
    ) -> FunctionInstructionIndexFormatData<'_> {
        FunctionInstructionIndexFormatData {
            instruction: self,
            function,
            builder: std::cell::RefCell::new(builder),
            flags,
        }
    }
}

/// `Function.Instruction.Index.FormatData`. Upstream holds a `*Builder`
/// (formatting may intern types); the `RefCell` lets `Display::fmt`, which only
/// gets `&self`, reach it mutably.
pub struct FunctionInstructionIndexFormatData<'a> {
    pub instruction: FunctionInstructionIndex,
    pub function: FunctionIndex,
    pub builder: std::cell::RefCell<&'a mut Builder>,
    pub flags: FormatFlags,
}

impl std::fmt::Display for FunctionInstructionIndexFormatData<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        FunctionInstructionIndex::format(self, f)
    }
}

/// `Function.Instruction.ExtraIndex`.
pub type FunctionInstructionExtraIndex = u32;

crate::extra_data! {
    /// `Function.Instruction.BrCond`.
    pub struct FunctionInstructionBrCond {
        pub cond: Value,
        pub then: FunctionBlockIndex,
        /// Zig `@"else"`.
        pub else_: FunctionBlockIndex,
        pub weights: FunctionInstructionBrCondWeights,
    }
}

/// `Function.Instruction.BrCond.Weights`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(transparent)]
pub struct FunctionInstructionBrCondWeights(pub u32);

crate::impl_packed_newtype!(FunctionInstructionBrCondWeights => 32);
crate::impl_extra_word_newtype!(FunctionInstructionBrCondWeights);

impl FunctionInstructionBrCondWeights {
    /// `@bitCast(Metadata.Optional.none)`.
    pub const NONE: FunctionInstructionBrCondWeights =
        FunctionInstructionBrCondWeights(0x8000_0000);
    pub const UNPREDICTABLE: FunctionInstructionBrCondWeights =
        FunctionInstructionBrCondWeights(0x8000_0001);

    // zig: Builder.zig:6169 fromMetadata
    pub fn from_metadata(metadata: Metadata) -> FunctionInstructionBrCondWeights {
        assert!(metadata.kind == MetadataKind::Node);
        FunctionInstructionBrCondWeights(metadata.index)
    }

    // zig: Builder.zig:6174 toMetadata
    pub fn to_metadata(self) -> Metadata {
        assert!(self.0 < 1 << 29);
        Metadata {
            index: self.0,
            kind: MetadataKind::Node,
        }
    }
}

crate::extra_data! {
    /// `Function.Instruction.Switch`.
    pub struct FunctionInstructionSwitch {
        pub val: Value,
        pub default: FunctionBlockIndex,
        pub cases_len: u32,
        pub weights: FunctionInstructionBrCondWeights,
        //case_vals: [cases_len]Constant,
        //case_blocks: [cases_len]Block.Index,
    }
}

crate::extra_data! {
    /// `Function.Instruction.IndirectBr`.
    pub struct FunctionInstructionIndirectBr {
        pub addr: Value,
        pub targets_len: u32,
        //targets: [targets_len]Block.Index,
    }
}

crate::extra_data! {
    /// `Function.Instruction.Binary`.
    pub struct FunctionInstructionBinary {
        pub lhs: Value,
        pub rhs: Value,
    }
}

crate::extra_data! {
    /// `Function.Instruction.ExtractElement`.
    pub struct FunctionInstructionExtractElement {
        pub val: Value,
        pub index: Value,
    }
}

crate::extra_data! {
    /// `Function.Instruction.InsertElement`.
    pub struct FunctionInstructionInsertElement {
        pub val: Value,
        pub elem: Value,
        pub index: Value,
    }
}

crate::extra_data! {
    /// `Function.Instruction.ShuffleVector`.
    pub struct FunctionInstructionShuffleVector {
        pub lhs: Value,
        pub rhs: Value,
        pub mask: Value,
    }
}

crate::extra_data! {
    /// `Function.Instruction.ExtractValue`.
    pub struct FunctionInstructionExtractValue {
        pub val: Value,
        pub indices_len: u32,
        //indices: [indices_len]u32,
    }
}

crate::extra_data! {
    /// `Function.Instruction.InsertValue`.
    pub struct FunctionInstructionInsertValue {
        pub val: Value,
        pub elem: Value,
        pub indices_len: u32,
        //indices: [indices_len]u32,
    }
}

crate::extra_data! {
    /// `Function.Instruction.Alloca`.
    pub struct FunctionInstructionAlloca {
        pub type_: Type,
        pub len: Value,
        pub info: FunctionInstructionAllocaInfo,
    }
}

crate::zig_enum! {
    /// `Function.Instruction.Alloca.Kind`.
    pub enum FunctionInstructionAllocaKind: u8, bits = 1 {
        Normal = 0 => "normal",
        Inalloca = 1 => "inalloca",
    }
}

crate::packed_struct! {
    /// `Function.Instruction.Alloca.Info`.
    pub struct FunctionInstructionAllocaInfo: u32 {
        pub alignment: Alignment,
        pub addr_space: AddrSpace,
        /// Zig `_: u2 = undefined`.
        pub unused: u8 => 2,
    }
}

crate::impl_extra_word_packed!(FunctionInstructionAllocaInfo);

crate::extra_data! {
    /// `Function.Instruction.Load`.
    pub struct FunctionInstructionLoad {
        pub info: MemoryAccessInfo,
        pub type_: Type,
        pub ptr: Value,
    }
}

crate::extra_data! {
    /// `Function.Instruction.Store`.
    pub struct FunctionInstructionStore {
        pub info: MemoryAccessInfo,
        pub val: Value,
        pub ptr: Value,
    }
}

crate::extra_data! {
    /// `Function.Instruction.CmpXchg`.
    pub struct FunctionInstructionCmpXchg {
        pub info: MemoryAccessInfo,
        pub ptr: Value,
        pub cmp: Value,
        pub new: Value,
    }
}

crate::zig_enum! {
    /// `Function.Instruction.CmpXchg.Kind`.
    pub enum FunctionInstructionCmpXchgKind: u8, bits = 1 {
        Strong = 0 => "strong",
        Weak = 1 => "weak",
    }
}

crate::extra_data! {
    /// `Function.Instruction.AtomicRmw`.
    pub struct FunctionInstructionAtomicRmw {
        pub info: MemoryAccessInfo,
        pub ptr: Value,
        pub val: Value,
    }
}

crate::zig_enum! {
    /// `Function.Instruction.AtomicRmw.Operation`.
    pub enum FunctionInstructionAtomicRmwOperation: u8, bits = 5 {
        Xchg = 0 => "xchg",
        Add = 1 => "add",
        Sub = 2 => "sub",
        And = 3 => "and",
        Nand = 4 => "nand",
        Or = 5 => "or",
        Xor = 6 => "xor",
        Max = 7 => "max",
        Min = 8 => "min",
        Umax = 9 => "umax",
        Umin = 10 => "umin",
        Fadd = 11 => "fadd",
        Fsub = 12 => "fsub",
        Fmax = 13 => "fmax",
        Fmin = 14 => "fmin",
        None = 31 => "none",
    }
}

crate::extra_data! {
    /// `Function.Instruction.GetElementPtr`.
    pub struct FunctionInstructionGetElementPtr {
        pub type_: Type,
        pub base: Value,
        pub indices_len: u32,
        //indices: [indices_len]Value,
    }
}

/// `Function.Instruction.GetElementPtr.Kind`.
pub type FunctionInstructionGetElementPtrKind = ConstantGetElementPtrKind;

crate::extra_data! {
    /// `Function.Instruction.Cast`.
    pub struct FunctionInstructionCast {
        pub val: Value,
        pub type_: Type,
    }
}

/// `Function.Instruction.Cast.Signedness`.
pub type FunctionInstructionCastSignedness = ConstantCastSignedness;

crate::extra_data! {
    /// `Function.Instruction.Phi`.
    pub struct FunctionInstructionPhi {
        pub type_: Type,
        //incoming_vals: [block.incoming]Value,
        //incoming_blocks: [block.incoming]Block.Index,
    }
}

crate::extra_data! {
    /// `Function.Instruction.Select`.
    pub struct FunctionInstructionSelect {
        pub cond: Value,
        pub lhs: Value,
        pub rhs: Value,
    }
}

crate::extra_data! {
    /// `Function.Instruction.Call`.
    pub struct FunctionInstructionCall {
        pub info: FunctionInstructionCallInfo,
        pub attributes: FunctionAttributes,
        pub ty: Type,
        pub callee: Value,
        pub args_len: u32,
        //args: [args_len]Value,
    }
}

crate::zig_enum! {
    /// `Function.Instruction.Call.Kind`.
    pub enum FunctionInstructionCallKind: u8, bits = 3 {
        Normal = 0 => "normal",
        Fast = 1 => "fast",
        Musttail = 2 => "musttail",
        MusttailFast = 3 => "musttail_fast",
        Notail = 4 => "notail",
        NotailFast = 5 => "notail_fast",
        Tail = 6 => "tail",
        TailFast = 7 => "tail_fast",
    }
}

crate::packed_struct! {
    /// `Function.Instruction.Call.Info`.
    pub struct FunctionInstructionCallInfo: u32 {
        pub call_conv: CallConv,
        pub has_op_bundle_cold: bool,
        /// Zig `_: u21 = undefined`.
        pub unused: u32 => 21,
    }
}

crate::impl_extra_word_packed!(FunctionInstructionCallInfo);

crate::extra_data! {
    /// `Function.Instruction.VaArg`.
    pub struct FunctionInstructionVaArg {
        pub list: Value,
        pub type_: Type,
    }
}

impl Function {
    // zig: Builder.zig:6348 deinit
    pub fn deinit(&mut self) {
        self.extra = Vec::new();
        self.debug_values = Vec::new();
        self.debug_locations = HashMap::default();
        self.value_indices = Vec::new();
        self.names = Vec::new();
        self.instructions = Vec::new();
        self.blocks = Vec::new();
    }

    // zig: Builder.zig:6359 arg
    pub fn arg(&self, index: u32) -> Value {
        let argument = self.instructions[index as usize];
        assert!(argument.tag == FunctionInstructionTag::Arg);
        assert!(argument.data == index);

        let argument_index = FunctionInstructionIndex(index);
        argument_index.to_value()
    }

    // zig: Builder.zig:6389 extraDataTrail
    pub(crate) fn extra_data_trail<T: ExtraData>(
        &self,
        index: FunctionInstructionExtraIndex,
    ) -> ExtraDataTrailResult<T, FunctionExtraDataTrail> {
        let result = crate::intern::extra_data_trail::<T>(&self.extra, index);
        ExtraDataTrailResult {
            data: result.data,
            trail: FunctionExtraDataTrail {
                index: result.trail.index,
            },
        }
    }

    // zig: Builder.zig:6423 extraData
    pub(crate) fn extra_data<T: ExtraData>(&self, index: FunctionInstructionExtraIndex) -> T {
        self.extra_data_trail::<T>(index).data
    }
}

/// `Function.ExtraDataTrail`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct FunctionExtraDataTrail {
    pub index: FunctionInstructionExtraIndex,
}

impl FunctionExtraDataTrail {
    /// The next `len` raw words, writable in place (Zig returns `[]Item`;
    /// convert with [`ExtraWord`]).
    // zig: Builder.zig:6371 nextMut
    #[allow(dead_code)] // Unused upstream as well; ported like every other fn.
    pub(crate) fn next_mut<'a>(&mut self, len: u32, function: &'a mut Function) -> &'a mut [u32] {
        let mut trail = ExtraDataTrail { index: self.index };
        let items = trail.next_mut(len, &mut function.extra);
        self.index = trail.index;
        items
    }

    // zig: Builder.zig:6377 next
    pub(crate) fn next<T: ExtraWord>(&mut self, len: u32, function: &Function) -> Vec<T> {
        let mut trail = ExtraDataTrail { index: self.index };
        let items = trail.next(len, &function.extra);
        self.index = trail.index;
        items
    }

    /// [`FunctionExtraDataTrail::next`] into a reused buffer (see
    /// [`ExtraDataTrail::next_into`]).
    pub(crate) fn next_into<T: ExtraWord>(
        &mut self,
        len: u32,
        function: &Function,
        out: &mut Vec<T>,
    ) {
        let mut trail = ExtraDataTrail { index: self.index };
        trail.next_into(len, &function.extra, out);
        self.index = trail.index;
    }
}

/// `DebugLocation`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DebugLocation {
    NoLocation,
    Location(DebugLocationLocation),
}

/// `DebugLocation.Location`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DebugLocationLocation {
    pub line: u32,
    pub column: u32,
    pub scope: MetadataOptional,
    pub inlined_at: MetadataOptional,
}

impl DebugLocation {
    // zig: Builder.zig:6439 toMetadata
    pub fn to_metadata(self, builder: &mut Builder) -> MetadataOptional {
        match self {
            DebugLocation::NoLocation => MetadataOptional::NONE,
            DebugLocation::Location(location) => builder
                .debug_location(
                    location.line,
                    location.column,
                    location.scope.unwrap().unwrap(),
                    location.inlined_at.unwrap(),
                )
                .to_optional(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alloca_info_layout() {
        let info = FunctionInstructionAllocaInfo {
            alignment: Alignment(5),
            addr_space: AddrSpace(0x12_3456),
            unused: 0b10,
        };
        assert_eq!(FunctionInstructionAllocaInfo::BITS, 32);
        assert_eq!(info.to_bits(), 5 | 0x12_3456 << 6 | 0b10 << 30);
        assert_eq!(
            FunctionInstructionAllocaInfo::from_bits(info.to_bits()),
            info
        );
    }

    #[test]
    fn call_info_layout() {
        let info = FunctionInstructionCallInfo {
            call_conv: CallConv(0x2a5),
            has_op_bundle_cold: true,
            unused: 0x1_2345,
        };
        assert_eq!(FunctionInstructionCallInfo::BITS, 32);
        assert_eq!(info.to_bits(), 0x2a5 | 1 << 10 | 0x1_2345 << 11);
        assert_eq!(FunctionInstructionCallInfo::from_bits(info.to_bits()), info);
    }

    #[test]
    fn tag_names_and_values() {
        // gleamx fix: `freeze` (after `fptrunc`) makes 139 tags.
        assert_eq!(FunctionInstructionTag::ALL.len(), 139);
        assert_eq!(FunctionInstructionTag::Freeze as u8, 67);
        assert_eq!(FunctionInstructionTag::Freeze.name(), "freeze");
        assert_eq!(FunctionInstructionTag::Add as u8, 0);
        assert_eq!(FunctionInstructionTag::CallFast.name(), "call fast");
        assert_eq!(FunctionInstructionTag::FcmpFastOeq.name(), "fcmp fast oeq");
        assert_eq!(FunctionInstructionTag::Zext as u8, 138);
        assert_eq!(FunctionInstructionAtomicRmwOperation::None as u8, 31);
    }

    #[test]
    fn extra_data_round_trip_through_function_extra() {
        let mut function = Function::new(GlobalIndex(0), true);
        function.extra.push(7);
        let index = crate::intern::add_extra(
            &mut function.extra,
            &FunctionInstructionExtractValue {
                val: Value(42),
                indices_len: 2,
            },
        );
        function.extra.extend([3, 9]);
        assert_eq!(function.extra, [7, 42, 2, 3, 9]);
        let mut extra = function.extra_data_trail::<FunctionInstructionExtractValue>(index);
        assert_eq!(extra.data.val, Value(42));
        let indices: Vec<u32> = extra.trail.next(extra.data.indices_len, &function);
        assert_eq!(indices, [3, 9]);
        assert_eq!(
            function.extra_data::<FunctionInstructionExtractValue>(index),
            FunctionInstructionExtractValue {
                val: Value(42),
                indices_len: 2,
            }
        );
        let words = extra.trail.next_mut(0, &mut function);
        assert!(words.is_empty());

        function.instructions.push(FunctionInstruction {
            tag: FunctionInstructionTag::Arg,
            data: 0,
        });
        assert_eq!(function.arg(0), Value(0));
    }

    #[test]
    fn br_cond_weights_metadata() {
        let weights = FunctionInstructionBrCondWeights::from_metadata(Metadata {
            index: 12,
            kind: MetadataKind::Node,
        });
        assert_eq!(weights, FunctionInstructionBrCondWeights(12));
        assert_eq!(
            weights.to_metadata(),
            Metadata {
                index: 12,
                kind: MetadataKind::Node
            }
        );
    }
}
