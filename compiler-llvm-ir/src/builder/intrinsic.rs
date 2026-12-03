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
        Sqrt = 21 => "sqrt",
        Powi = 22 => "powi",
        Sin = 23 => "sin",
        Cos = 24 => "cos",
        Tan = 25 => "tan",
        Asin = 26 => "asin",
        Acos = 27 => "acos",
        Atan = 28 => "atan",
        Atan2 = 29 => "atan2",
        Sinh = 30 => "sinh",
        Cosh = 31 => "cosh",
        Tanh = 32 => "tanh",
        Sincos = 33 => "sincos",
        Sincospi = 34 => "sincospi",
        Modf = 35 => "modf",
        Pow = 36 => "pow",
        Exp = 37 => "exp",
        Exp2 = 38 => "exp2",
        Exp10 = 39 => "exp10",
        Ldexp = 40 => "ldexp",
        Frexp = 41 => "frexp",
        Log = 42 => "log",
        Log10 = 43 => "log10",
        Log2 = 44 => "log2",
        Fma = 45 => "fma",
        Fabs = 46 => "fabs",
        Minnum = 47 => "minnum",
        Maxnum = 48 => "maxnum",
        Minimum = 49 => "minimum",
        Maximum = 50 => "maximum",
        Minimumnum = 51 => "minimumnum",
        Maximumnum = 52 => "maximumnum",
        Copysign = 53 => "copysign",
        Floor = 54 => "floor",
        Ceil = 55 => "ceil",
        Trunc = 56 => "trunc",
        Rint = 57 => "rint",
        Nearbyint = 58 => "nearbyint",
        Round = 59 => "round",
        Roundeven = 60 => "roundeven",
        Lround = 61 => "lround",
        Llround = 62 => "llround",
        Lrint = 63 => "lrint",
        Llrint = 64 => "llrint",

        // Bit Manipulation
        Bitreverse = 65 => "bitreverse",
        Bswap = 66 => "bswap",
        Ctpop = 67 => "ctpop",
        Ctlz = 68 => "ctlz",
        Cttz = 69 => "cttz",
        Fshl = 70 => "fshl",
        Fshr = 71 => "fshr",
        Clmul = 72 => "clmul",

        // Arithmetic with Overflow
        SaddWithOverflow = 73 => "sadd.with.overflow",
        UaddWithOverflow = 74 => "uadd.with.overflow",
        SsubWithOverflow = 75 => "ssub.with.overflow",
        UsubWithOverflow = 76 => "usub.with.overflow",
        SmulWithOverflow = 77 => "smul.with.overflow",
        UmulWithOverflow = 78 => "umul.with.overflow",

        // Saturation Arithmetic
        SaddSat = 79 => "sadd.sat",
        UaddSat = 80 => "uadd.sat",
        SsubSat = 81 => "ssub.sat",
        UsubSat = 82 => "usub.sat",
        SshlSat = 83 => "sshl.sat",
        UshlSat = 84 => "ushl.sat",

        // Fixed Point Arithmetic
        SmulFix = 85 => "smul.fix",
        UmulFix = 86 => "umul.fix",
        SmulFixSat = 87 => "smul.fix.sat",
        UmulFixSat = 88 => "umul.fix.sat",
        SdivFix = 89 => "sdiv.fix",
        UdivFix = 90 => "udiv.fix",
        SdivFixSat = 91 => "sdiv.fix.sat",
        UdivFixSat = 92 => "udiv.fix.sat",

        // Specialised Arithmetic
        Canonicalize = 93 => "canonicalize",
        Fmuladd = 94 => "fmuladd",

        // Vector Reduction
        VectorReduceAdd = 95 => "vector.reduce.add",
        VectorReduceFadd = 96 => "vector.reduce.fadd",
        VectorReduceMul = 97 => "vector.reduce.mul",
        VectorReduceFmul = 98 => "vector.reduce.fmul",
        VectorReduceAnd = 99 => "vector.reduce.and",
        VectorReduceOr = 100 => "vector.reduce.or",
        VectorReduceXor = 101 => "vector.reduce.xor",
        VectorReduceSmax = 102 => "vector.reduce.smax",
        VectorReduceSmin = 103 => "vector.reduce.smin",
        VectorReduceUmax = 104 => "vector.reduce.umax",
        VectorReduceUmin = 105 => "vector.reduce.umin",
        VectorReduceFmax = 106 => "vector.reduce.fmax",
        VectorReduceFmin = 107 => "vector.reduce.fmin",
        VectorReduceFmaximum = 108 => "vector.reduce.fmaximum",
        VectorReduceFminimum = 109 => "vector.reduce.fminimum",
        VectorInsert = 110 => "vector.insert",
        VectorExtract = 111 => "vector.extract",

        // Floating-Point Test
        IsFpclass = 112 => "is.fpclass",

        // General
        VarAnnotation = 113 => "var.annotation",
        PtrAnnotation = 114 => "ptr.annotation",
        Annotation = 115 => "annotation",
        CodeviewAnnotation = 116 => "codeview.annotation",
        Trap = 117 => "trap",
        Debugtrap = 118 => "debugtrap",
        Ubsantrap = 119 => "ubsantrap",
        Stackprotector = 120 => "stackprotector",
        Stackguard = 121 => "stackguard",
        Objectsize = 122 => "objectsize",
        Expect = 123 => "expect",
        ExpectWithProbability = 124 => "expect.with.probability",
        Assume = 125 => "assume",
        SsaCopy = 126 => "ssa.copy",
        TypeTest = 127 => "type.test",
        TypeCheckedLoad = 128 => "type.checked.load",
        TypeCheckedLoadRelative = 129 => "type.checked.load.relative",
        ArithmeticFence = 130 => "arithmetic.fence",
        Donothing = 131 => "donothing",
        LoadRelative = 132 => "load.relative",
        Sideeffect = 133 => "sideeffect",
        IsConstant = 134 => "is.constant",
        Ptrmask = 135 => "ptrmask",
        ThreadlocalAddress = 136 => "threadlocal.address",
        Vscale = 137 => "vscale",

        // Debug
        DbgDeclare = 138 => "dbg.declare",
        DbgValue = 139 => "dbg.value",

        // AMDGPU
        AmdgcnWorkitemIdX = 140 => "amdgcn.workitem.id.x",
        AmdgcnWorkitemIdY = 141 => "amdgcn.workitem.id.y",
        AmdgcnWorkitemIdZ = 142 => "amdgcn.workitem.id.z",
        AmdgcnWorkgroupIdX = 143 => "amdgcn.workgroup.id.x",
        AmdgcnWorkgroupIdY = 144 => "amdgcn.workgroup.id.y",
        AmdgcnWorkgroupIdZ = 145 => "amdgcn.workgroup.id.z",
        AmdgcnDispatchPtr = 146 => "amdgcn.dispatch.ptr",

        // NVPTX
        NvvmReadPtxSregTidX = 147 => "nvvm.read.ptx.sreg.tid.x",
        NvvmReadPtxSregTidY = 148 => "nvvm.read.ptx.sreg.tid.y",
        NvvmReadPtxSregTidZ = 149 => "nvvm.read.ptx.sreg.tid.z",
        NvvmReadPtxSregNtidX = 150 => "nvvm.read.ptx.sreg.ntid.x",
        NvvmReadPtxSregNtidY = 151 => "nvvm.read.ptx.sreg.ntid.y",
        NvvmReadPtxSregNtidZ = 152 => "nvvm.read.ptx.sreg.ntid.z",
        NvvmReadPtxSregCtaidX = 153 => "nvvm.read.ptx.sreg.ctaid.x",
        NvvmReadPtxSregCtaidY = 154 => "nvvm.read.ptx.sreg.ctaid.y",
        NvvmReadPtxSregCtaidZ = 155 => "nvvm.read.ptx.sreg.ctaid.z",

        // WebAssembly
        WasmMemorySize = 156 => "wasm.memory.size",
        WasmMemoryGrow = 157 => "wasm.memory.grow",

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

impl Intrinsic {
    /// `Intrinsic.signatures.get(intrinsic)`: the `std.enums.EnumArray` table of
    /// signatures (Builder.zig 3941-5300), not ported yet.
    pub(crate) fn signature(self) -> &'static IntrinsicSignature {
        todo!("port: Builder.zig:3941 signatures")
    }
}

impl Builder {
    pub fn get_intrinsic(&mut self, id: Intrinsic, overload: &[Type]) -> FunctionIndex {
        todo!("port: Builder.zig:10465 getIntrinsic")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intrinsic_tags_in_declaration_order() {
        assert_eq!(Intrinsic::ALL.len(), 158);
        assert_eq!(Intrinsic::ALL[0], Intrinsic::VaStart);
        assert_eq!(Intrinsic::VaStart.name(), "va_start");
        assert_eq!(Intrinsic::ThreadPointer as u8, 8);
        assert_eq!(Intrinsic::ThreadPointer.name(), "thread.pointer");
        assert_eq!(Intrinsic::MemcpyInline.name(), "memcpy.inline");
        assert_eq!(
            Intrinsic::NvvmReadPtxSregTidX.name(),
            "nvvm.read.ptx.sreg.tid.x"
        );
        assert_eq!(Intrinsic::ALL[157], Intrinsic::WasmMemoryGrow);
        assert_eq!(Intrinsic::WasmMemoryGrow.name(), "wasm.memory.grow");
        for (index, intrinsic) in Intrinsic::ALL.iter().enumerate() {
            assert_eq!(*intrinsic as usize, index);
            assert_eq!(Intrinsic::from_raw(index as u8), *intrinsic);
        }
    }
}
