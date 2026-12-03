//! LLVM intrinsics: `Intrinsic` and `getIntrinsic` (Builder.zig 3730-5303, 10465-10560).
//!
//! Ported from the Zig compiler's `lib/std/zig/llvm/Builder.zig` (Zig 0.17.1),
//! https://codeberg.org/ziglang/zig, MIT licensed. See `UPSTREAM.md`.

use super::*;

crate::zig_enum! {
    /// `Intrinsic`: the LLVM intrinsics the builder knows the signatures of.
    /// `name()` is the tag text, which `getIntrinsic` prefixes with `llvm.`.
    pub enum Intrinsic: u8, bits = 8 {
        // Variable Argument Handling
        VaStart = 0 => "va_start",
        VaEnd = 1 => "va_end",
        VaCopy = 2 => "va_copy",

        // Code Generator
        Returnaddress = 3 => "returnaddress",
        Addressofreturnaddress = 4 => "addressofreturnaddress",
        Sponentry = 5 => "sponentry",
        Frameaddress = 6 => "frameaddress",
        Prefetch = 7 => "prefetch",
        ThreadPointer = 8 => "thread.pointer",

        // Standard C/C++ Library
        Abs = 9 => "abs",
        Smax = 10 => "smax",
        Smin = 11 => "smin",
        Umax = 12 => "umax",
        Umin = 13 => "umin",
        Scmp = 14 => "scmp",
        Ucmp = 15 => "ucmp",
        Memcpy = 16 => "memcpy",
        MemcpyInline = 17 => "memcpy.inline",
        Memmove = 18 => "memmove",
        Memset = 19 => "memset",
        MemsetInline = 20 => "memset.inline",
        // zig: reference/Builder.zig:3974 Intrinsic.lifetime.start (Roc addition)
        LifetimeStart = 21 => "lifetime.start",
        // zig: reference/Builder.zig:3975 Intrinsic.lifetime.end (Roc addition)
        LifetimeEnd = 22 => "lifetime.end",
        Sqrt = 23 => "sqrt",
        Powi = 24 => "powi",
        Sin = 25 => "sin",
        Cos = 26 => "cos",
        Tan = 27 => "tan",
        Asin = 28 => "asin",
        Acos = 29 => "acos",
        Atan = 30 => "atan",
        Atan2 = 31 => "atan2",
        Sinh = 32 => "sinh",
        Cosh = 33 => "cosh",
        Tanh = 34 => "tanh",
        Sincos = 35 => "sincos",
        Sincospi = 36 => "sincospi",
        Modf = 37 => "modf",
        Pow = 38 => "pow",
        Exp = 39 => "exp",
        Exp2 = 40 => "exp2",
        Exp10 = 41 => "exp10",
        Ldexp = 42 => "ldexp",
        Frexp = 43 => "frexp",
        Log = 44 => "log",
        Log10 = 45 => "log10",
        Log2 = 46 => "log2",
        Fma = 47 => "fma",
        Fabs = 48 => "fabs",
        Minnum = 49 => "minnum",
        Maxnum = 50 => "maxnum",
        Minimum = 51 => "minimum",
        Maximum = 52 => "maximum",
        Minimumnum = 53 => "minimumnum",
        Maximumnum = 54 => "maximumnum",
        Copysign = 55 => "copysign",
        Floor = 56 => "floor",
        Ceil = 57 => "ceil",
        Trunc = 58 => "trunc",
        Rint = 59 => "rint",
        Nearbyint = 60 => "nearbyint",
        Round = 61 => "round",
        Roundeven = 62 => "roundeven",
        Lround = 63 => "lround",
        Llround = 64 => "llround",
        Lrint = 65 => "lrint",
        Llrint = 66 => "llrint",

        // Bit Manipulation
        Bitreverse = 67 => "bitreverse",
        Bswap = 68 => "bswap",
        Ctpop = 69 => "ctpop",
        Ctlz = 70 => "ctlz",
        Cttz = 71 => "cttz",
        Fshl = 72 => "fshl",
        Fshr = 73 => "fshr",
        Clmul = 74 => "clmul",

        // Arithmetic with Overflow
        SaddWithOverflow = 75 => "sadd.with.overflow",
        UaddWithOverflow = 76 => "uadd.with.overflow",
        SsubWithOverflow = 77 => "ssub.with.overflow",
        UsubWithOverflow = 78 => "usub.with.overflow",
        SmulWithOverflow = 79 => "smul.with.overflow",
        UmulWithOverflow = 80 => "umul.with.overflow",

        // Saturation Arithmetic
        SaddSat = 81 => "sadd.sat",
        UaddSat = 82 => "uadd.sat",
        SsubSat = 83 => "ssub.sat",
        UsubSat = 84 => "usub.sat",
        SshlSat = 85 => "sshl.sat",
        UshlSat = 86 => "ushl.sat",

        // Fixed Point Arithmetic
        SmulFix = 87 => "smul.fix",
        UmulFix = 88 => "umul.fix",
        SmulFixSat = 89 => "smul.fix.sat",
        UmulFixSat = 90 => "umul.fix.sat",
        SdivFix = 91 => "sdiv.fix",
        UdivFix = 92 => "udiv.fix",
        SdivFixSat = 93 => "sdiv.fix.sat",
        UdivFixSat = 94 => "udiv.fix.sat",

        // Specialised Arithmetic
        Canonicalize = 95 => "canonicalize",
        Fmuladd = 96 => "fmuladd",

        // Vector Reduction
        VectorReduceAdd = 97 => "vector.reduce.add",
        VectorReduceFadd = 98 => "vector.reduce.fadd",
        VectorReduceMul = 99 => "vector.reduce.mul",
        VectorReduceFmul = 100 => "vector.reduce.fmul",
        VectorReduceAnd = 101 => "vector.reduce.and",
        VectorReduceOr = 102 => "vector.reduce.or",
        VectorReduceXor = 103 => "vector.reduce.xor",
        VectorReduceSmax = 104 => "vector.reduce.smax",
        VectorReduceSmin = 105 => "vector.reduce.smin",
        VectorReduceUmax = 106 => "vector.reduce.umax",
        VectorReduceUmin = 107 => "vector.reduce.umin",
        VectorReduceFmax = 108 => "vector.reduce.fmax",
        VectorReduceFmin = 109 => "vector.reduce.fmin",
        VectorReduceFmaximum = 110 => "vector.reduce.fmaximum",
        VectorReduceFminimum = 111 => "vector.reduce.fminimum",
        VectorInsert = 112 => "vector.insert",
        VectorExtract = 113 => "vector.extract",

        // Floating-Point Test
        IsFpclass = 114 => "is.fpclass",

        // General
        VarAnnotation = 115 => "var.annotation",
        PtrAnnotation = 116 => "ptr.annotation",
        Annotation = 117 => "annotation",
        CodeviewAnnotation = 118 => "codeview.annotation",
        Trap = 119 => "trap",
        Debugtrap = 120 => "debugtrap",
        Ubsantrap = 121 => "ubsantrap",
        Stackprotector = 122 => "stackprotector",
        Stackguard = 123 => "stackguard",
        Objectsize = 124 => "objectsize",
        Expect = 125 => "expect",
        ExpectWithProbability = 126 => "expect.with.probability",
        Assume = 127 => "assume",
        SsaCopy = 128 => "ssa.copy",
        TypeTest = 129 => "type.test",
        TypeCheckedLoad = 130 => "type.checked.load",
        TypeCheckedLoadRelative = 131 => "type.checked.load.relative",
        ArithmeticFence = 132 => "arithmetic.fence",
        Donothing = 133 => "donothing",
        LoadRelative = 134 => "load.relative",
        Sideeffect = 135 => "sideeffect",
        IsConstant = 136 => "is.constant",
        Ptrmask = 137 => "ptrmask",
        ThreadlocalAddress = 138 => "threadlocal.address",
        Vscale = 139 => "vscale",

        // Debug
        DbgDeclare = 140 => "dbg.declare",
        DbgValue = 141 => "dbg.value",

        // AMDGPU
        AmdgcnWorkitemIdX = 142 => "amdgcn.workitem.id.x",
        AmdgcnWorkitemIdY = 143 => "amdgcn.workitem.id.y",
        AmdgcnWorkitemIdZ = 144 => "amdgcn.workitem.id.z",
        AmdgcnWorkgroupIdX = 145 => "amdgcn.workgroup.id.x",
        AmdgcnWorkgroupIdY = 146 => "amdgcn.workgroup.id.y",
        AmdgcnWorkgroupIdZ = 147 => "amdgcn.workgroup.id.z",
        AmdgcnDispatchPtr = 148 => "amdgcn.dispatch.ptr",

        // NVPTX
        NvvmReadPtxSregTidX = 149 => "nvvm.read.ptx.sreg.tid.x",
        NvvmReadPtxSregTidY = 150 => "nvvm.read.ptx.sreg.tid.y",
        NvvmReadPtxSregTidZ = 151 => "nvvm.read.ptx.sreg.tid.z",
        NvvmReadPtxSregNtidX = 152 => "nvvm.read.ptx.sreg.ntid.x",
        NvvmReadPtxSregNtidY = 153 => "nvvm.read.ptx.sreg.ntid.y",
        NvvmReadPtxSregNtidZ = 154 => "nvvm.read.ptx.sreg.ntid.z",
        NvvmReadPtxSregCtaidX = 155 => "nvvm.read.ptx.sreg.ctaid.x",
        NvvmReadPtxSregCtaidY = 156 => "nvvm.read.ptx.sreg.ctaid.y",
        NvvmReadPtxSregCtaidZ = 157 => "nvvm.read.ptx.sreg.ctaid.z",

        // WebAssembly
        WasmMemorySize = 158 => "wasm.memory.size",
        WasmMemoryGrow = 159 => "wasm.memory.grow",

    }
}

/// `Intrinsic.Signature`. Zig field default: `attrs = &.{}`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct IntrinsicSignature {
    pub ret_len: u8,
    pub params: &'static [IntrinsicSignatureParameter],
    pub attrs: &'static [Attribute],
}

/// `Intrinsic.Signature.Parameter`. Zig field default: `attrs = &.{}`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct IntrinsicSignatureParameter {
    pub kind: IntrinsicSignatureParameterKind,
    pub attrs: &'static [Attribute],
}

/// `Intrinsic.Signature.Parameter.Kind`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum IntrinsicSignatureParameterKind {
    Type(Type),
    Overloaded,
    Matches(u8),
    MatchesScalar(u8),
    MatchesChangedScalar(IntrinsicSignatureParameterKindMatchesChangedScalar),
}

/// The anonymous payload of `Intrinsic.Signature.Parameter.Kind.matches_changed_scalar`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct IntrinsicSignatureParameterKindMatchesChangedScalar {
    pub index: u8,
    pub scalar: Type,
}

/// `.{ .memory = .all(.none) }`.
const MEMORY_ALL_NONE: Attribute = Attribute::Memory(AttributeMemory {
    argmem: AttributeMemoryEffect::None,
    inaccessiblemem: AttributeMemoryEffect::None,
    other: AttributeMemoryEffect::None,
    _padding: 0,
});

/// `.{ .memory = .all(.readwrite) }`.
const MEMORY_ALL_READWRITE: Attribute = Attribute::Memory(AttributeMemory {
    argmem: AttributeMemoryEffect::Readwrite,
    inaccessiblemem: AttributeMemoryEffect::Readwrite,
    other: AttributeMemoryEffect::Readwrite,
    _padding: 0,
});

/// `.{ .memory = .{ .argmem = .read } }`.
const MEMORY_ARGMEM_READ: Attribute = Attribute::Memory(AttributeMemory {
    argmem: AttributeMemoryEffect::Read,
    inaccessiblemem: AttributeMemoryEffect::None,
    other: AttributeMemoryEffect::None,
    _padding: 0,
});

/// `.{ .memory = .{ .argmem = .write } }`.
const MEMORY_ARGMEM_WRITE: Attribute = Attribute::Memory(AttributeMemory {
    argmem: AttributeMemoryEffect::Write,
    inaccessiblemem: AttributeMemoryEffect::None,
    other: AttributeMemoryEffect::None,
    _padding: 0,
});

/// `.{ .memory = .{ .argmem = .readwrite } }`.
const MEMORY_ARGMEM_READWRITE: Attribute = Attribute::Memory(AttributeMemory {
    argmem: AttributeMemoryEffect::Readwrite,
    inaccessiblemem: AttributeMemoryEffect::None,
    other: AttributeMemoryEffect::None,
    _padding: 0,
});

/// `.{ .memory = .{ .inaccessiblemem = .write } }`.
const MEMORY_INACCESSIBLEMEM_WRITE: Attribute = Attribute::Memory(AttributeMemory {
    argmem: AttributeMemoryEffect::None,
    inaccessiblemem: AttributeMemoryEffect::Write,
    other: AttributeMemoryEffect::None,
    _padding: 0,
});

/// `.{ .memory = .{ .inaccessiblemem = .readwrite } }`.
const MEMORY_INACCESSIBLEMEM_READWRITE: Attribute = Attribute::Memory(AttributeMemory {
    argmem: AttributeMemoryEffect::None,
    inaccessiblemem: AttributeMemoryEffect::Readwrite,
    other: AttributeMemoryEffect::None,
    _padding: 0,
});

/// `.{ .@"align" = .wrap(.fromByteUnits(4)) }`: `AlignmentLazy` holds the log2
/// of the byte alignment.
const ALIGN_4: Attribute = Attribute::Align(AlignmentLazy(2));

impl Intrinsic {
    /// `Intrinsic.signatures.get(intrinsic)`: the `std.enums.EnumArray` table of
    /// signatures, as an exhaustive match returning static data.
    // zig: Builder.zig:3941 signatures
    #[rustfmt::skip]
    pub(crate) fn signature(self) -> &'static IntrinsicSignature {
        use Attribute as A;
        use IntrinsicSignatureParameterKind as K;
        type P = IntrinsicSignatureParameter;
        type KC = IntrinsicSignatureParameterKindMatchesChangedScalar;
        match self {
            Intrinsic::VaStart => &IntrinsicSignature {
                ret_len: 0,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn],
            },
            Intrinsic::VaEnd => &IntrinsicSignature {
                ret_len: 0,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn],
            },
            Intrinsic::VaCopy => &IntrinsicSignature {
                ret_len: 0,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn],
            },

            Intrinsic::Returnaddress => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Type(Type::PTR), attrs: &[] },
                    P { kind: K::Type(Type::I32), attrs: &[A::Immarg] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Addressofreturnaddress => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Sponentry => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Frameaddress => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Type(Type::I32), attrs: &[A::Immarg] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Prefetch => &IntrinsicSignature {
                ret_len: 0,
                params: &[
                    P { kind: K::Overloaded, attrs: &[A::Nocapture, A::Readonly] },
                    P { kind: K::Type(Type::I32), attrs: &[A::Immarg] },
                    P { kind: K::Type(Type::I32), attrs: &[A::Immarg] },
                    P { kind: K::Type(Type::I32), attrs: &[A::Immarg] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn, MEMORY_ALL_READWRITE],
            },
            Intrinsic::ThreadPointer => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Type(Type::PTR), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn, MEMORY_ALL_NONE],
            },

            Intrinsic::Abs => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Type(Type::I1), attrs: &[A::Immarg] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Smax => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Smin => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Umax => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Umin => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Scmp => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(1), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Ucmp => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(1), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Memcpy => &IntrinsicSignature {
                ret_len: 0,
                params: &[
                    P { kind: K::Overloaded, attrs: &[A::Noalias, A::Nocapture, A::Writeonly] },
                    P { kind: K::Overloaded, attrs: &[A::Noalias, A::Nocapture, A::Readonly] },
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Type(Type::I1), attrs: &[A::Immarg] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nounwind, A::Willreturn, MEMORY_ARGMEM_READWRITE],
            },
            Intrinsic::MemcpyInline => &IntrinsicSignature {
                ret_len: 0,
                params: &[
                    P { kind: K::Overloaded, attrs: &[A::Noalias, A::Nocapture, A::Writeonly] },
                    P { kind: K::Overloaded, attrs: &[A::Noalias, A::Nocapture, A::Readonly] },
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Type(Type::I1), attrs: &[A::Immarg] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nounwind, A::Willreturn, MEMORY_ARGMEM_READWRITE],
            },
            Intrinsic::Memmove => &IntrinsicSignature {
                ret_len: 0,
                params: &[
                    P { kind: K::Overloaded, attrs: &[A::Nocapture, A::Writeonly] },
                    P { kind: K::Overloaded, attrs: &[A::Nocapture, A::Readonly] },
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Type(Type::I1), attrs: &[A::Immarg] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nounwind, A::Willreturn, MEMORY_ARGMEM_READWRITE],
            },
            Intrinsic::Memset => &IntrinsicSignature {
                ret_len: 0,
                params: &[
                    P { kind: K::Overloaded, attrs: &[A::Nocapture, A::Writeonly] },
                    P { kind: K::Type(Type::I8), attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Type(Type::I1), attrs: &[A::Immarg] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nounwind, A::Willreturn, MEMORY_ARGMEM_WRITE],
            },
            Intrinsic::MemsetInline => &IntrinsicSignature {
                ret_len: 0,
                params: &[
                    P { kind: K::Overloaded, attrs: &[A::Nocapture, A::Writeonly] },
                    P { kind: K::Type(Type::I8), attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Type(Type::I1), attrs: &[A::Immarg] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nounwind, A::Willreturn, MEMORY_ARGMEM_WRITE],
            },
            // zig: reference/Builder.zig:4345 signatures.lifetime.start (Roc addition)
            Intrinsic::LifetimeStart => &IntrinsicSignature {
                ret_len: 0,
                params: &[
                    P { kind: K::Overloaded, attrs: &[A::Nocapture] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn, MEMORY_ARGMEM_READWRITE],
            },
            // zig: reference/Builder.zig:4352 signatures.lifetime.end (Roc addition)
            Intrinsic::LifetimeEnd => &IntrinsicSignature {
                ret_len: 0,
                params: &[
                    P { kind: K::Overloaded, attrs: &[A::Nocapture] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn, MEMORY_ARGMEM_READWRITE],
            },
            Intrinsic::Sqrt => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Powi => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Sin => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Cos => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Tan => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Asin => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Acos => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Atan => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Atan2 => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Sinh => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Cosh => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Tanh => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Sincos => &IntrinsicSignature {
                ret_len: 2,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Sincospi => &IntrinsicSignature {
                ret_len: 2,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Modf => &IntrinsicSignature {
                ret_len: 2,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Pow => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Exp => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Exp2 => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Exp10 => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Ldexp => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Frexp => &IntrinsicSignature {
                ret_len: 2,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Log => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Log10 => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Log2 => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Fma => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Fabs => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Minnum => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Maxnum => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Minimum => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Maximum => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Minimumnum => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Maximumnum => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Copysign => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Floor => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Ceil => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Trunc => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Rint => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Nearbyint => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Round => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Roundeven => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Lround => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Llround => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Lrint => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Llrint => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },

            Intrinsic::Bitreverse => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Bswap => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Ctpop => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Ctlz => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Type(Type::I1), attrs: &[A::Immarg] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Cttz => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Type(Type::I1), attrs: &[A::Immarg] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Fshl => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Fshr => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Clmul => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },

            Intrinsic::SaddWithOverflow => &IntrinsicSignature {
                ret_len: 2,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::MatchesChangedScalar(KC { index: 0, scalar: Type::I1 }), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::UaddWithOverflow => &IntrinsicSignature {
                ret_len: 2,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::MatchesChangedScalar(KC { index: 0, scalar: Type::I1 }), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::SsubWithOverflow => &IntrinsicSignature {
                ret_len: 2,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::MatchesChangedScalar(KC { index: 0, scalar: Type::I1 }), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::UsubWithOverflow => &IntrinsicSignature {
                ret_len: 2,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::MatchesChangedScalar(KC { index: 0, scalar: Type::I1 }), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::SmulWithOverflow => &IntrinsicSignature {
                ret_len: 2,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::MatchesChangedScalar(KC { index: 0, scalar: Type::I1 }), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::UmulWithOverflow => &IntrinsicSignature {
                ret_len: 2,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::MatchesChangedScalar(KC { index: 0, scalar: Type::I1 }), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },

            Intrinsic::SaddSat => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::UaddSat => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::SsubSat => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::UsubSat => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::SshlSat => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::UshlSat => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },

            Intrinsic::SmulFix => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Type(Type::I32), attrs: &[A::Immarg] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::UmulFix => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Type(Type::I32), attrs: &[A::Immarg] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::SmulFixSat => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Type(Type::I32), attrs: &[A::Immarg] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::UmulFixSat => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Type(Type::I32), attrs: &[A::Immarg] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::SdivFix => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Type(Type::I32), attrs: &[A::Immarg] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::UdivFix => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Type(Type::I32), attrs: &[A::Immarg] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::SdivFixSat => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Type(Type::I32), attrs: &[A::Immarg] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::UdivFixSat => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Type(Type::I32), attrs: &[A::Immarg] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn, MEMORY_ALL_NONE],
            },

            Intrinsic::Canonicalize => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Fmuladd => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },

            Intrinsic::VectorReduceAdd => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::MatchesScalar(1), attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::VectorReduceFadd => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::MatchesScalar(2), attrs: &[] },
                    P { kind: K::MatchesScalar(2), attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::VectorReduceMul => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::MatchesScalar(1), attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::VectorReduceFmul => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::MatchesScalar(2), attrs: &[] },
                    P { kind: K::MatchesScalar(2), attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::VectorReduceAnd => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::MatchesScalar(1), attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::VectorReduceOr => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::MatchesScalar(1), attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::VectorReduceXor => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::MatchesScalar(1), attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::VectorReduceSmax => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::MatchesScalar(1), attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::VectorReduceSmin => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::MatchesScalar(1), attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::VectorReduceUmax => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::MatchesScalar(1), attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::VectorReduceUmin => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::MatchesScalar(1), attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::VectorReduceFmax => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::MatchesScalar(1), attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::VectorReduceFmin => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::MatchesScalar(1), attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::VectorReduceFmaximum => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::MatchesScalar(1), attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::VectorReduceFminimum => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::MatchesScalar(1), attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::VectorInsert => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Type(Type::I64), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::VectorExtract => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Type(Type::I64), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },

            Intrinsic::IsFpclass => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::MatchesChangedScalar(KC { index: 1, scalar: Type::I1 }), attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Type(Type::I32), attrs: &[A::Immarg] },
                ],
                attrs: &[A::Nocallback, A::Nocreateundeforpoison, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },

            Intrinsic::VarAnnotation => &IntrinsicSignature {
                ret_len: 0,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(1), attrs: &[] },
                    P { kind: K::Type(Type::I32), attrs: &[] },
                    P { kind: K::Matches(1), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn, MEMORY_INACCESSIBLEMEM_READWRITE],
            },
            Intrinsic::PtrAnnotation => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(2), attrs: &[] },
                    P { kind: K::Type(Type::I32), attrs: &[] },
                    P { kind: K::Matches(2), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn, MEMORY_INACCESSIBLEMEM_READWRITE],
            },
            Intrinsic::Annotation => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(2), attrs: &[] },
                    P { kind: K::Type(Type::I32), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn, MEMORY_INACCESSIBLEMEM_READWRITE],
            },
            Intrinsic::CodeviewAnnotation => &IntrinsicSignature {
                ret_len: 0,
                params: &[
                    P { kind: K::Type(Type::METADATA), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Noduplicate, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn, MEMORY_INACCESSIBLEMEM_READWRITE],
            },
            Intrinsic::Trap => &IntrinsicSignature {
                ret_len: 0,
                params: &[
                ],
                attrs: &[A::Cold, A::Noreturn, A::Nounwind, MEMORY_INACCESSIBLEMEM_WRITE],
            },
            Intrinsic::Debugtrap => &IntrinsicSignature {
                ret_len: 0,
                params: &[
                ],
                attrs: &[A::Nounwind],
            },
            Intrinsic::Ubsantrap => &IntrinsicSignature {
                ret_len: 0,
                params: &[
                    P { kind: K::Type(Type::I8), attrs: &[A::Immarg] },
                ],
                attrs: &[A::Cold, A::Noreturn, A::Nounwind],
            },
            Intrinsic::Stackprotector => &IntrinsicSignature {
                ret_len: 0,
                params: &[
                    P { kind: K::Type(Type::PTR), attrs: &[] },
                    P { kind: K::Type(Type::PTR), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn],
            },
            Intrinsic::Stackguard => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Type(Type::PTR), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn],
            },
            Intrinsic::Objectsize => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Type(Type::I1), attrs: &[A::Immarg] },
                    P { kind: K::Type(Type::I1), attrs: &[A::Immarg] },
                    P { kind: K::Type(Type::I1), attrs: &[A::Immarg] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Expect => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::ExpectWithProbability => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Type(Type::DOUBLE), attrs: &[A::Immarg] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Assume => &IntrinsicSignature {
                ret_len: 0,
                params: &[
                    P { kind: K::Type(Type::I1), attrs: &[A::Noundef] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn, MEMORY_INACCESSIBLEMEM_WRITE],
            },
            Intrinsic::SsaCopy => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[A::Returned] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::TypeTest => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Type(Type::I1), attrs: &[] },
                    P { kind: K::Type(Type::PTR), attrs: &[] },
                    P { kind: K::Type(Type::METADATA), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::TypeCheckedLoad => &IntrinsicSignature {
                ret_len: 2,
                params: &[
                    P { kind: K::Type(Type::PTR), attrs: &[] },
                    P { kind: K::Type(Type::I1), attrs: &[] },
                    P { kind: K::Type(Type::PTR), attrs: &[] },
                    P { kind: K::Type(Type::I32), attrs: &[] },
                    P { kind: K::Type(Type::METADATA), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::TypeCheckedLoadRelative => &IntrinsicSignature {
                ret_len: 2,
                params: &[
                    P { kind: K::Type(Type::PTR), attrs: &[] },
                    P { kind: K::Type(Type::I1), attrs: &[] },
                    P { kind: K::Type(Type::PTR), attrs: &[] },
                    P { kind: K::Type(Type::I32), attrs: &[] },
                    P { kind: K::Type(Type::METADATA), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::ArithmeticFence => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Donothing => &IntrinsicSignature {
                ret_len: 0,
                params: &[
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::LoadRelative => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Type(Type::PTR), attrs: &[] },
                    P { kind: K::Type(Type::PTR), attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn, MEMORY_ARGMEM_READ],
            },
            Intrinsic::Sideeffect => &IntrinsicSignature {
                ret_len: 0,
                params: &[
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn, MEMORY_INACCESSIBLEMEM_READWRITE],
            },
            Intrinsic::IsConstant => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Type(Type::I1), attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Convergent, A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Ptrmask => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::ThreadlocalAddress => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[A::Nonnull] },
                    P { kind: K::Matches(0), attrs: &[A::Nonnull] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::Vscale => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn, MEMORY_ALL_NONE],
            },

            Intrinsic::DbgDeclare => &IntrinsicSignature {
                ret_len: 0,
                params: &[
                    P { kind: K::Type(Type::METADATA), attrs: &[] },
                    P { kind: K::Type(Type::METADATA), attrs: &[] },
                    P { kind: K::Type(Type::METADATA), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::DbgValue => &IntrinsicSignature {
                ret_len: 0,
                params: &[
                    P { kind: K::Type(Type::METADATA), attrs: &[] },
                    P { kind: K::Type(Type::METADATA), attrs: &[] },
                    P { kind: K::Type(Type::METADATA), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },

            Intrinsic::AmdgcnWorkitemIdX => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Type(Type::I32), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::AmdgcnWorkitemIdY => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Type(Type::I32), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::AmdgcnWorkitemIdZ => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Type(Type::I32), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::AmdgcnWorkgroupIdX => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Type(Type::I32), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::AmdgcnWorkgroupIdY => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Type(Type::I32), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::AmdgcnWorkgroupIdZ => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Type(Type::I32), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::AmdgcnDispatchPtr => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Type(Type::PTR_AMDGPU_CONSTANT), attrs: &[ALIGN_4] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Speculatable, A::Willreturn, MEMORY_ALL_NONE],
            },

            Intrinsic::NvvmReadPtxSregTidX => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Type(Type::I32), attrs: &[] },
                ],
                attrs: &[A::Nounwind, A::Readnone],
            },
            Intrinsic::NvvmReadPtxSregTidY => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Type(Type::I32), attrs: &[] },
                ],
                attrs: &[A::Nounwind, A::Readnone],
            },
            Intrinsic::NvvmReadPtxSregTidZ => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Type(Type::I32), attrs: &[] },
                ],
                attrs: &[A::Nounwind, A::Readnone],
            },

            Intrinsic::NvvmReadPtxSregNtidX => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Type(Type::I32), attrs: &[] },
                ],
                attrs: &[A::Nounwind, A::Readnone],
            },
            Intrinsic::NvvmReadPtxSregNtidY => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Type(Type::I32), attrs: &[] },
                ],
                attrs: &[A::Nounwind, A::Readnone],
            },
            Intrinsic::NvvmReadPtxSregNtidZ => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Type(Type::I32), attrs: &[] },
                ],
                attrs: &[A::Nounwind, A::Readnone],
            },

            Intrinsic::NvvmReadPtxSregCtaidX => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Type(Type::I32), attrs: &[] },
                ],
                attrs: &[A::Nounwind, A::Readnone],
            },
            Intrinsic::NvvmReadPtxSregCtaidY => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Type(Type::I32), attrs: &[] },
                ],
                attrs: &[A::Nounwind, A::Readnone],
            },
            Intrinsic::NvvmReadPtxSregCtaidZ => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Type(Type::I32), attrs: &[] },
                ],
                attrs: &[A::Nounwind, A::Readnone],
            },

            Intrinsic::WasmMemorySize => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Type(Type::I32), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn, MEMORY_ALL_NONE],
            },
            Intrinsic::WasmMemoryGrow => &IntrinsicSignature {
                ret_len: 1,
                params: &[
                    P { kind: K::Overloaded, attrs: &[] },
                    P { kind: K::Type(Type::I32), attrs: &[] },
                    P { kind: K::Matches(0), attrs: &[] },
                ],
                attrs: &[A::Nocallback, A::Nofree, A::Nosync, A::Nounwind, A::Willreturn],
            },
        }
    }
}

impl Builder {
    // zig: Builder.zig:10465 getIntrinsic
    pub fn get_intrinsic(&mut self, id: Intrinsic, overload: &[Type]) -> FunctionIndex {
        let name = {
            {
                let mut strtab_string_bytes = std::mem::take(&mut self.strtab_string_bytes);
                let w = &mut strtab_string_bytes;
                std::io::Write::write_fmt(w, format_args!("llvm.{}", id.name())).unwrap();
                for &ty in overload {
                    std::io::Write::write_fmt(
                        w,
                        format_args!(".{}", ty.fmt(self, TypeFormatDataMode::M)),
                    )
                    .unwrap();
                }
                self.strtab_string_bytes = strtab_string_bytes;
            }
            self.trailing_strtab_string()
        };
        if let Some(global) = self.get_global(name) {
            return match global.ptr_const(self).kind {
                GlobalKind::Function(function) => function,
                _ => panic!("access of union field 'function' while another field is active"),
            };
        }

        let signature = id.signature();
        let ret_len = signature.ret_len as usize;
        let mut param_types = vec![Type::NONE; signature.params.len()];
        let mut function_attributes = vec![
            Attributes::NONE;
            FunctionAttributes::PARAMS_INDEX
                + (signature.params.len() - ret_len)
        ];

        /// The anonymous `attributes` state struct: a reused list of attribute
        /// indices. Zig's `deinit` (Builder.zig:10507) is `list`'s `Drop`.
        struct GetIntrinsicAttributes {
            list: Vec<AttributeIndex>,
        }

        impl GetIntrinsicAttributes {
            // Builder.zig:10512 get (local fn of getIntrinsic)
            fn get(&mut self, builder: &mut Builder, attributes: &[Attribute]) -> Attributes {
                self.list.clear();
                self.list
                    .extend(attributes.iter().map(|&attribute| builder.attr(attribute)));
                builder.attrs(&mut self.list)
            }
        }

        let mut attributes = GetIntrinsicAttributes { list: Vec::new() };

        let mut overload_index = 0;
        function_attributes[FunctionAttributes::FUNCTION_INDEX] =
            attributes.get(self, signature.attrs);
        function_attributes[FunctionAttributes::RETURN_INDEX] = Attributes::NONE; // needed for void return
        for (param_index, (param_type, signature_param)) in
            param_types.iter_mut().zip(signature.params).enumerate()
        {
            match signature_param.kind {
                IntrinsicSignatureParameterKind::Type(ty) => *param_type = ty,
                IntrinsicSignatureParameterKind::Overloaded => {
                    *param_type = overload[overload_index];
                    overload_index += 1;
                }
                IntrinsicSignatureParameterKind::Matches(_)
                | IntrinsicSignatureParameterKind::MatchesScalar(_)
                | IntrinsicSignatureParameterKind::MatchesChangedScalar(_) => {}
            }
            function_attributes[if param_index < ret_len {
                FunctionAttributes::RETURN_INDEX
            } else {
                FunctionAttributes::PARAMS_INDEX + (param_index - ret_len)
            }] = attributes.get(self, signature_param.attrs);
        }
        assert!(overload_index == overload.len());
        for (param_index, signature_param) in signature.params.iter().enumerate() {
            param_types[param_index] = match signature_param.kind {
                IntrinsicSignatureParameterKind::Type(_)
                | IntrinsicSignatureParameterKind::Overloaded => continue,
                IntrinsicSignatureParameterKind::Matches(index) => param_types[index as usize],
                IntrinsicSignatureParameterKind::MatchesScalar(index) => {
                    param_types[index as usize].scalar_type(self)
                }
                IntrinsicSignatureParameterKind::MatchesChangedScalar(info) => {
                    param_types[info.index as usize].change_scalar(info.scalar, self)
                }
            };
        }

        let ret = match signature.ret_len {
            0 => Type::VOID,
            1 => param_types[0],
            _ => self.struct_type(TypeStructureKind::Normal, &param_types[..ret_len]),
        };
        let fn_type = self.fn_type(ret, &param_types[ret_len..], TypeFunctionKind::Normal);
        let function_index = self.add_function(fn_type, name, AddrSpace::DEFAULT);
        let function_attributes = self.fn_attrs(&function_attributes);
        function_index.ptr(self).attributes = function_attributes;
        function_index
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intrinsic_tags_in_declaration_order() {
        assert_eq!(Intrinsic::ALL.len(), 160);
        assert_eq!(Intrinsic::ALL[0], Intrinsic::VaStart);
        assert_eq!(Intrinsic::VaStart.name(), "va_start");
        assert_eq!(Intrinsic::ThreadPointer as u8, 8);
        assert_eq!(Intrinsic::ThreadPointer.name(), "thread.pointer");
        assert_eq!(Intrinsic::MemcpyInline.name(), "memcpy.inline");
        assert_eq!(
            Intrinsic::NvvmReadPtxSregTidX.name(),
            "nvvm.read.ptx.sreg.tid.x"
        );
        assert_eq!(Intrinsic::ALL[159], Intrinsic::WasmMemoryGrow);
        assert_eq!(Intrinsic::LifetimeStart as u8, 21);
        assert_eq!(Intrinsic::LifetimeEnd.name(), "lifetime.end");
        assert_eq!(Intrinsic::WasmMemoryGrow.name(), "wasm.memory.grow");
        for (index, intrinsic) in Intrinsic::ALL.iter().enumerate() {
            assert_eq!(*intrinsic as usize, index);
            assert_eq!(Intrinsic::from_raw(index as u8), *intrinsic);
        }
    }

    #[test]
    fn signature_attribute_consts_match_zig_expressions() {
        use AttributeMemoryEffect as E;
        let argmem = |effect| AttributeMemory {
            argmem: effect,
            ..AttributeMemory::default()
        };
        let inaccessiblemem = |effect| AttributeMemory {
            inaccessiblemem: effect,
            ..AttributeMemory::default()
        };
        assert_eq!(
            MEMORY_ALL_NONE,
            Attribute::Memory(AttributeMemory::all(E::None))
        );
        assert_eq!(
            MEMORY_ALL_READWRITE,
            Attribute::Memory(AttributeMemory::all(E::Readwrite))
        );
        assert_eq!(MEMORY_ARGMEM_READ, Attribute::Memory(argmem(E::Read)));
        assert_eq!(MEMORY_ARGMEM_WRITE, Attribute::Memory(argmem(E::Write)));
        assert_eq!(
            MEMORY_ARGMEM_READWRITE,
            Attribute::Memory(argmem(E::Readwrite))
        );
        assert_eq!(
            MEMORY_INACCESSIBLEMEM_WRITE,
            Attribute::Memory(inaccessiblemem(E::Write))
        );
        assert_eq!(
            MEMORY_INACCESSIBLEMEM_READWRITE,
            Attribute::Memory(inaccessiblemem(E::Readwrite))
        );
        assert_eq!(
            ALIGN_4,
            Attribute::Align(AlignmentLazy::wrap(Alignment::from_byte_units(4)))
        );
    }

    /// Invariants `getIntrinsic` relies on, checked for every table entry.
    #[test]
    fn signatures_are_well_formed() {
        for &intrinsic in Intrinsic::ALL {
            let signature = intrinsic.signature();
            let ret_len = signature.ret_len as usize;
            assert!(ret_len <= signature.params.len(), "{}", intrinsic.name());
            for (param_index, param) in signature.params.iter().enumerate() {
                // A `matches*` parameter must refer to a parameter that the first
                // loop of `getIntrinsic` resolves (`type` or `overloaded`).
                let referent = match param.kind {
                    IntrinsicSignatureParameterKind::Type(_)
                    | IntrinsicSignatureParameterKind::Overloaded => None,
                    IntrinsicSignatureParameterKind::Matches(index)
                    | IntrinsicSignatureParameterKind::MatchesScalar(index) => Some(index),
                    IntrinsicSignatureParameterKind::MatchesChangedScalar(info) => Some(info.index),
                };
                if let Some(index) = referent {
                    let index = index as usize;
                    assert_ne!(index, param_index, "{}", intrinsic.name());
                    assert!(
                        matches!(
                            signature.params[index].kind,
                            IntrinsicSignatureParameterKind::Type(_)
                                | IntrinsicSignatureParameterKind::Overloaded
                        ),
                        "{}: parameter {param_index}",
                        intrinsic.name()
                    );
                }
                assert_distinct_kinds(intrinsic, param.attrs);
            }
            assert_distinct_kinds(intrinsic, signature.attrs);
        }
    }

    /// `Builder.attrs` asserts that a list never has two attributes of one kind.
    fn assert_distinct_kinds(intrinsic: Intrinsic, attributes: &[Attribute]) {
        for (index, attribute) in attributes.iter().enumerate() {
            for other in &attributes[..index] {
                assert_ne!(
                    attribute.get_kind(),
                    other.get_kind(),
                    "{}",
                    intrinsic.name()
                );
            }
        }
    }

    #[test]
    fn signature_samples() {
        use IntrinsicSignatureParameterKind as K;
        let memcpy = Intrinsic::Memcpy.signature();
        assert_eq!(memcpy.ret_len, 0);
        let kinds: Vec<_> = memcpy.params.iter().map(|param| param.kind).collect();
        assert_eq!(
            kinds,
            [
                K::Overloaded,
                K::Overloaded,
                K::Overloaded,
                K::Type(Type::I1)
            ]
        );
        assert_eq!(
            memcpy.params[0].attrs,
            [
                Attribute::Noalias,
                Attribute::Nocapture,
                Attribute::Writeonly
            ]
        );
        assert_eq!(memcpy.params[3].attrs, [Attribute::Immarg]);
        assert_eq!(
            memcpy.attrs,
            [
                Attribute::Nocallback,
                Attribute::Nofree,
                Attribute::Nounwind,
                Attribute::Willreturn,
                MEMORY_ARGMEM_READWRITE,
            ]
        );

        let overflow = Intrinsic::UmulWithOverflow.signature();
        assert_eq!(overflow.ret_len, 2);
        assert_eq!(
            overflow.params[1].kind,
            K::MatchesChangedScalar(IntrinsicSignatureParameterKindMatchesChangedScalar {
                index: 0,
                scalar: Type::I1,
            })
        );

        let dispatch_ptr = Intrinsic::AmdgcnDispatchPtr.signature();
        assert_eq!(
            dispatch_ptr.params[0].kind,
            K::Type(Type::PTR_AMDGPU_CONSTANT)
        );
        assert_eq!(dispatch_ptr.params[0].attrs, [ALIGN_4]);

        assert_eq!(Intrinsic::Trap.signature().params.len(), 0);
        assert_eq!(
            Intrinsic::Trap.signature().attrs,
            [
                Attribute::Cold,
                Attribute::Noreturn,
                Attribute::Nounwind,
                MEMORY_INACCESSIBLEMEM_WRITE,
            ]
        );
    }

    fn builder() -> Builder {
        let target = Target::x86_64_linux_gnu();
        Builder::init(Options {
            strip: true,
            name: b"",
            ..Options::new(&target)
        })
    }

    /// Calls `get_intrinsic` for every intrinsic, in declaration order, with
    /// representative overload types, and checks the mangled name against
    /// LLVM's naming rules (`Intrinsic::getName`/`getMangledTypeStr`: `pN`
    /// pointers, `iN` integers, `f16`/`bf16`/`f32`/`f64`/`f80`/`f128`/`ppcf128`
    /// floats, `vN`/`nxvN` vectors, `aN` arrays, `sl_...s` literal structs),
    /// the function type, the attributes and the caching of the declaration.
    #[test]
    fn get_intrinsic_every_variant() {
        let mut b = builder();
        let i1 = Type::I1;
        let i8 = Type::I8;
        let i16 = Type::I16;
        let i32 = Type::I32;
        let i64 = Type::I64;
        let i128 = Type::I128;
        let ptr = Type::PTR;
        let half = Type::HALF;
        let bf16 = Type::BFLOAT;
        let f32 = Type::FLOAT;
        let f64 = Type::DOUBLE;
        let f80 = Type::X86_FP80;
        let f128 = Type::FP128;
        let ppcf128 = Type::PPC_FP128;
        let p1 = b.ptr_type(AddrSpace(1));
        let p3 = b.ptr_type(AddrSpace(3));
        let v4i32 = b.vector_type(TypeVectorKind::Normal, 4, i32);
        let v8i16 = b.vector_type(TypeVectorKind::Normal, 8, i16);
        let v4f32 = b.vector_type(TypeVectorKind::Normal, 4, f32);
        let v2f64 = b.vector_type(TypeVectorKind::Normal, 2, f64);
        let nxv4i32 = b.vector_type(TypeVectorKind::Scalable, 4, i32);
        let a4i32 = b.array_type(4, i32);
        let sl_i32f64 = b.struct_type(TypeStructureKind::Normal, &[i32, f64]);

        use Intrinsic as I;
        let cases: &[(Intrinsic, &[Type], &str)] = &[
            (I::VaStart, &[ptr], "llvm.va_start.p0"),
            (I::VaEnd, &[ptr], "llvm.va_end.p0"),
            (I::VaCopy, &[ptr], "llvm.va_copy.p0"),
            (I::Returnaddress, &[], "llvm.returnaddress"),
            (
                I::Addressofreturnaddress,
                &[ptr],
                "llvm.addressofreturnaddress.p0",
            ),
            (I::Sponentry, &[ptr], "llvm.sponentry.p0"),
            (I::Frameaddress, &[ptr], "llvm.frameaddress.p0"),
            (I::Prefetch, &[ptr], "llvm.prefetch.p0"),
            (I::ThreadPointer, &[], "llvm.thread.pointer"),
            (I::Abs, &[i32], "llvm.abs.i32"),
            (I::Smax, &[v4i32], "llvm.smax.v4i32"),
            (I::Smin, &[i64], "llvm.smin.i64"),
            (I::Umax, &[i8], "llvm.umax.i8"),
            (I::Umin, &[v8i16], "llvm.umin.v8i16"),
            (I::Scmp, &[i8, i32], "llvm.scmp.i8.i32"),
            (I::Ucmp, &[i8, i64], "llvm.ucmp.i8.i64"),
            (I::Memcpy, &[ptr, ptr, i64], "llvm.memcpy.p0.p0.i64"),
            (
                I::MemcpyInline,
                &[ptr, ptr, i32],
                "llvm.memcpy.inline.p0.p0.i32",
            ),
            (I::Memmove, &[p1, p3, i32], "llvm.memmove.p1.p3.i32"),
            (I::Memset, &[ptr, i64], "llvm.memset.p0.i64"),
            (I::MemsetInline, &[ptr, i64], "llvm.memset.inline.p0.i64"),
            (I::LifetimeStart, &[ptr], "llvm.lifetime.start.p0"),
            (I::LifetimeEnd, &[ptr], "llvm.lifetime.end.p0"),
            (I::Sqrt, &[f64], "llvm.sqrt.f64"),
            (I::Powi, &[f32, i32], "llvm.powi.f32.i32"),
            (I::Sin, &[half], "llvm.sin.f16"),
            (I::Cos, &[bf16], "llvm.cos.bf16"),
            (I::Tan, &[f32], "llvm.tan.f32"),
            (I::Asin, &[f64], "llvm.asin.f64"),
            (I::Acos, &[f128], "llvm.acos.f128"),
            (I::Atan, &[f80], "llvm.atan.f80"),
            (I::Atan2, &[ppcf128], "llvm.atan2.ppcf128"),
            (I::Sinh, &[v4f32], "llvm.sinh.v4f32"),
            (I::Cosh, &[v2f64], "llvm.cosh.v2f64"),
            (I::Tanh, &[f32], "llvm.tanh.f32"),
            (I::Sincos, &[f32], "llvm.sincos.f32"),
            (I::Sincospi, &[v2f64], "llvm.sincospi.v2f64"),
            (I::Modf, &[f64], "llvm.modf.f64"),
            (I::Pow, &[f64], "llvm.pow.f64"),
            (I::Exp, &[f32], "llvm.exp.f32"),
            (I::Exp2, &[half], "llvm.exp2.f16"),
            (I::Exp10, &[f64], "llvm.exp10.f64"),
            (I::Ldexp, &[f64, i32], "llvm.ldexp.f64.i32"),
            (I::Frexp, &[f32, i32], "llvm.frexp.f32.i32"),
            (I::Log, &[f64], "llvm.log.f64"),
            (I::Log10, &[f32], "llvm.log10.f32"),
            (I::Log2, &[f80], "llvm.log2.f80"),
            (I::Fma, &[v4f32], "llvm.fma.v4f32"),
            (I::Fabs, &[f128], "llvm.fabs.f128"),
            (I::Minnum, &[f32], "llvm.minnum.f32"),
            (I::Maxnum, &[f64], "llvm.maxnum.f64"),
            (I::Minimum, &[half], "llvm.minimum.f16"),
            (I::Maximum, &[bf16], "llvm.maximum.bf16"),
            (I::Minimumnum, &[f32], "llvm.minimumnum.f32"),
            (I::Maximumnum, &[v2f64], "llvm.maximumnum.v2f64"),
            (I::Copysign, &[f64], "llvm.copysign.f64"),
            (I::Floor, &[ppcf128], "llvm.floor.ppcf128"),
            (I::Ceil, &[f32], "llvm.ceil.f32"),
            (I::Trunc, &[f64], "llvm.trunc.f64"),
            (I::Rint, &[f32], "llvm.rint.f32"),
            (I::Nearbyint, &[f64], "llvm.nearbyint.f64"),
            (I::Round, &[f32], "llvm.round.f32"),
            (I::Roundeven, &[f64], "llvm.roundeven.f64"),
            (I::Lround, &[i32, f32], "llvm.lround.i32.f32"),
            (I::Llround, &[i64, f64], "llvm.llround.i64.f64"),
            (I::Lrint, &[i64, f32], "llvm.lrint.i64.f32"),
            (I::Llrint, &[i64, f80], "llvm.llrint.i64.f80"),
            (I::Bitreverse, &[i32], "llvm.bitreverse.i32"),
            (I::Bswap, &[v8i16], "llvm.bswap.v8i16"),
            (I::Ctpop, &[i128], "llvm.ctpop.i128"),
            (I::Ctlz, &[i64], "llvm.ctlz.i64"),
            (I::Cttz, &[i16], "llvm.cttz.i16"),
            (I::Fshl, &[i128], "llvm.fshl.i128"),
            (I::Fshr, &[i8], "llvm.fshr.i8"),
            (I::Clmul, &[i64], "llvm.clmul.i64"),
            (I::SaddWithOverflow, &[i32], "llvm.sadd.with.overflow.i32"),
            (I::UaddWithOverflow, &[i64], "llvm.uadd.with.overflow.i64"),
            (I::SsubWithOverflow, &[i8], "llvm.ssub.with.overflow.i8"),
            (I::UsubWithOverflow, &[i16], "llvm.usub.with.overflow.i16"),
            (I::SmulWithOverflow, &[i128], "llvm.smul.with.overflow.i128"),
            (
                I::UmulWithOverflow,
                &[v4i32],
                "llvm.umul.with.overflow.v4i32",
            ),
            (I::SaddSat, &[i32], "llvm.sadd.sat.i32"),
            (I::UaddSat, &[v8i16], "llvm.uadd.sat.v8i16"),
            (I::SsubSat, &[i64], "llvm.ssub.sat.i64"),
            (I::UsubSat, &[i8], "llvm.usub.sat.i8"),
            (I::SshlSat, &[i16], "llvm.sshl.sat.i16"),
            (I::UshlSat, &[v4i32], "llvm.ushl.sat.v4i32"),
            (I::SmulFix, &[i32], "llvm.smul.fix.i32"),
            (I::UmulFix, &[i64], "llvm.umul.fix.i64"),
            (I::SmulFixSat, &[i16], "llvm.smul.fix.sat.i16"),
            (I::UmulFixSat, &[i8], "llvm.umul.fix.sat.i8"),
            (I::SdivFix, &[i32], "llvm.sdiv.fix.i32"),
            (I::UdivFix, &[i64], "llvm.udiv.fix.i64"),
            (I::SdivFixSat, &[v4i32], "llvm.sdiv.fix.sat.v4i32"),
            (I::UdivFixSat, &[i16], "llvm.udiv.fix.sat.i16"),
            (I::Canonicalize, &[f32], "llvm.canonicalize.f32"),
            (I::Fmuladd, &[f64], "llvm.fmuladd.f64"),
            (I::VectorReduceAdd, &[v4i32], "llvm.vector.reduce.add.v4i32"),
            (
                I::VectorReduceFadd,
                &[v4f32],
                "llvm.vector.reduce.fadd.v4f32",
            ),
            (I::VectorReduceMul, &[v8i16], "llvm.vector.reduce.mul.v8i16"),
            (
                I::VectorReduceFmul,
                &[v2f64],
                "llvm.vector.reduce.fmul.v2f64",
            ),
            (I::VectorReduceAnd, &[v4i32], "llvm.vector.reduce.and.v4i32"),
            (I::VectorReduceOr, &[v8i16], "llvm.vector.reduce.or.v8i16"),
            (I::VectorReduceXor, &[v4i32], "llvm.vector.reduce.xor.v4i32"),
            (
                I::VectorReduceSmax,
                &[v4i32],
                "llvm.vector.reduce.smax.v4i32",
            ),
            (
                I::VectorReduceSmin,
                &[v8i16],
                "llvm.vector.reduce.smin.v8i16",
            ),
            (
                I::VectorReduceUmax,
                &[v4i32],
                "llvm.vector.reduce.umax.v4i32",
            ),
            (
                I::VectorReduceUmin,
                &[nxv4i32],
                "llvm.vector.reduce.umin.nxv4i32",
            ),
            (
                I::VectorReduceFmax,
                &[v4f32],
                "llvm.vector.reduce.fmax.v4f32",
            ),
            (
                I::VectorReduceFmin,
                &[v2f64],
                "llvm.vector.reduce.fmin.v2f64",
            ),
            (
                I::VectorReduceFmaximum,
                &[v4f32],
                "llvm.vector.reduce.fmaximum.v4f32",
            ),
            (
                I::VectorReduceFminimum,
                &[v2f64],
                "llvm.vector.reduce.fminimum.v2f64",
            ),
            (
                I::VectorInsert,
                &[nxv4i32, v4i32],
                "llvm.vector.insert.nxv4i32.v4i32",
            ),
            (
                I::VectorExtract,
                &[v4i32, nxv4i32],
                "llvm.vector.extract.v4i32.nxv4i32",
            ),
            (I::IsFpclass, &[v4f32], "llvm.is.fpclass.v4f32"),
            (I::VarAnnotation, &[ptr, ptr], "llvm.var.annotation.p0.p0"),
            (I::PtrAnnotation, &[ptr, ptr], "llvm.ptr.annotation.p0.p0"),
            (I::Annotation, &[i32, ptr], "llvm.annotation.i32.p0"),
            (I::CodeviewAnnotation, &[], "llvm.codeview.annotation"),
            (I::Trap, &[], "llvm.trap"),
            (I::Debugtrap, &[], "llvm.debugtrap"),
            (I::Ubsantrap, &[], "llvm.ubsantrap"),
            (I::Stackprotector, &[], "llvm.stackprotector"),
            (I::Stackguard, &[], "llvm.stackguard"),
            (I::Objectsize, &[i64, ptr], "llvm.objectsize.i64.p0"),
            (I::Expect, &[i1], "llvm.expect.i1"),
            (
                I::ExpectWithProbability,
                &[i64],
                "llvm.expect.with.probability.i64",
            ),
            (I::Assume, &[], "llvm.assume"),
            (I::SsaCopy, &[sl_i32f64], "llvm.ssa.copy.sl_i32f64s"),
            (I::TypeTest, &[], "llvm.type.test"),
            (I::TypeCheckedLoad, &[], "llvm.type.checked.load"),
            (
                I::TypeCheckedLoadRelative,
                &[],
                "llvm.type.checked.load.relative",
            ),
            (I::ArithmeticFence, &[f32], "llvm.arithmetic.fence.f32"),
            (I::Donothing, &[], "llvm.donothing"),
            (I::LoadRelative, &[i32], "llvm.load.relative.i32"),
            (I::Sideeffect, &[], "llvm.sideeffect"),
            (I::IsConstant, &[a4i32], "llvm.is.constant.a4i32"),
            (I::Ptrmask, &[ptr, i64], "llvm.ptrmask.p0.i64"),
            (I::ThreadlocalAddress, &[ptr], "llvm.threadlocal.address.p0"),
            (I::Vscale, &[i64], "llvm.vscale.i64"),
            (I::DbgDeclare, &[], "llvm.dbg.declare"),
            (I::DbgValue, &[], "llvm.dbg.value"),
            (I::AmdgcnWorkitemIdX, &[], "llvm.amdgcn.workitem.id.x"),
            (I::AmdgcnWorkitemIdY, &[], "llvm.amdgcn.workitem.id.y"),
            (I::AmdgcnWorkitemIdZ, &[], "llvm.amdgcn.workitem.id.z"),
            (I::AmdgcnWorkgroupIdX, &[], "llvm.amdgcn.workgroup.id.x"),
            (I::AmdgcnWorkgroupIdY, &[], "llvm.amdgcn.workgroup.id.y"),
            (I::AmdgcnWorkgroupIdZ, &[], "llvm.amdgcn.workgroup.id.z"),
            (I::AmdgcnDispatchPtr, &[], "llvm.amdgcn.dispatch.ptr"),
            (I::NvvmReadPtxSregTidX, &[], "llvm.nvvm.read.ptx.sreg.tid.x"),
            (I::NvvmReadPtxSregTidY, &[], "llvm.nvvm.read.ptx.sreg.tid.y"),
            (I::NvvmReadPtxSregTidZ, &[], "llvm.nvvm.read.ptx.sreg.tid.z"),
            (
                I::NvvmReadPtxSregNtidX,
                &[],
                "llvm.nvvm.read.ptx.sreg.ntid.x",
            ),
            (
                I::NvvmReadPtxSregNtidY,
                &[],
                "llvm.nvvm.read.ptx.sreg.ntid.y",
            ),
            (
                I::NvvmReadPtxSregNtidZ,
                &[],
                "llvm.nvvm.read.ptx.sreg.ntid.z",
            ),
            (
                I::NvvmReadPtxSregCtaidX,
                &[],
                "llvm.nvvm.read.ptx.sreg.ctaid.x",
            ),
            (
                I::NvvmReadPtxSregCtaidY,
                &[],
                "llvm.nvvm.read.ptx.sreg.ctaid.y",
            ),
            (
                I::NvvmReadPtxSregCtaidZ,
                &[],
                "llvm.nvvm.read.ptx.sreg.ctaid.z",
            ),
            (I::WasmMemorySize, &[i32], "llvm.wasm.memory.size.i32"),
            (I::WasmMemoryGrow, &[i64], "llvm.wasm.memory.grow.i64"),
        ];
        assert_eq!(cases.len(), Intrinsic::ALL.len());

        for (&(intrinsic, overload, expected_name), &expected_intrinsic) in
            cases.iter().zip(Intrinsic::ALL)
        {
            assert_eq!(intrinsic, expected_intrinsic);
            let function = b.get_intrinsic(intrinsic, overload);
            assert_eq!(
                std::str::from_utf8(function.name(&b).slice(&b).unwrap()).unwrap(),
                expected_name
            );

            let signature = intrinsic.signature();
            let ret_len = signature.ret_len as usize;
            let fn_type = function.type_of(&b);
            assert!(fn_type.is_function(&b));
            assert_eq!(fn_type.function_kind(&b), TypeFunctionKind::Normal);
            let params = fn_type.function_parameters(&b);
            assert_eq!(params.len(), signature.params.len() - ret_len);
            let ret = fn_type.function_return(&b);
            match ret_len {
                0 => assert_eq!(ret, Type::VOID),
                1 => {}
                _ => assert_eq!(ret.struct_fields(&b).len(), ret_len),
            }
            for (param, signature_param) in params.iter().zip(&signature.params[ret_len..]) {
                match signature_param.kind {
                    IntrinsicSignatureParameterKind::Type(ty) => assert_eq!(*param, ty),
                    IntrinsicSignatureParameterKind::Overloaded => {
                        assert!(overload.contains(param))
                    }
                    _ => {}
                }
            }

            let attributes = function.ptr_const(&b).attributes;
            assert_same_attributes(&b, attributes.func(&b), signature.attrs);
            let ret_attrs = signature.params[..ret_len]
                .last()
                .map_or(&[][..], |param| param.attrs);
            assert_same_attributes(&b, attributes.ret(&b), ret_attrs);
            for (index, signature_param) in signature.params[ret_len..].iter().enumerate() {
                assert_same_attributes(&b, attributes.param(index, &b), signature_param.attrs);
            }

            // The declaration is cached by name.
            let functions_len = b.functions.len();
            assert_eq!(b.get_intrinsic(intrinsic, overload), function);
            assert_eq!(b.functions.len(), functions_len);
        }
        assert_eq!(b.functions.len(), Intrinsic::ALL.len());

        // Resolution of `matches`, `matches_scalar` and `matches_changed_scalar`.
        let v4i1 = b.vector_type(TypeVectorKind::Normal, 4, i1);
        let function_type = |b: &mut Builder, intrinsic, overload: &[Type]| {
            let function = b.get_intrinsic(intrinsic, overload);
            let ty = function.type_of(b);
            (ty.function_return(b), ty.function_parameters(b))
        };
        let overflow_ret = b.struct_type(TypeStructureKind::Normal, &[v4i32, v4i1]);
        assert_eq!(
            function_type(&mut b, I::UmulWithOverflow, &[v4i32]),
            (overflow_ret, vec![v4i32, v4i32])
        );
        assert_eq!(
            function_type(&mut b, I::IsFpclass, &[v4f32]),
            (v4i1, vec![v4f32, i32])
        );
        assert_eq!(
            function_type(&mut b, I::VectorReduceFadd, &[v4f32]),
            (f32, vec![f32, v4f32])
        );
        assert_eq!(
            function_type(&mut b, I::Memcpy, &[ptr, ptr, i64]),
            (Type::VOID, vec![ptr, ptr, i64, i1])
        );
        let sincos_ret = b.struct_type(TypeStructureKind::Normal, &[f32, f32]);
        assert_eq!(
            function_type(&mut b, I::Sincos, &[f32]),
            (sincos_ret, vec![f32])
        );
        let frexp_ret = b.struct_type(TypeStructureKind::Normal, &[f32, i32]);
        assert_eq!(
            function_type(&mut b, I::Frexp, &[f32, i32]),
            (frexp_ret, vec![f32])
        );
        assert_eq!(
            function_type(&mut b, I::Annotation, &[i32, ptr]),
            (i32, vec![i32, ptr, ptr, i32])
        );
    }

    /// The attribute list `attributes` holds exactly `expected` (in sorted order).
    fn assert_same_attributes(b: &Builder, attributes: Attributes, expected: &[Attribute]) {
        let actual: Vec<Attribute> = attributes
            .slice(b)
            .into_iter()
            .map(|attribute| attribute.to_attribute(b))
            .collect();
        assert_eq!(actual.len(), expected.len(), "{actual:?} != {expected:?}");
        for attribute in expected {
            assert!(actual.contains(attribute), "{actual:?} != {expected:?}");
        }
    }
}
