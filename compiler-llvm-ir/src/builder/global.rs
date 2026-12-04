//! Globals: linkage and friends, `Global`, `Alias`, `Variable` (Builder.zig 2822-3272, 3381-3730, 10340-10465, 12025),
//! and Roc's `Comdat` and `addComdat` (`oracle/reference/Builder.zig`; see `UPSTREAM.md`).
//!
//! Ported from the Zig compiler's `lib/std/zig/llvm/Builder.zig` (Zig 0.17.1),
//! https://codeberg.org/ziglang/zig, MIT licensed. See `UPSTREAM.md`.

use super::*;

use std::fmt;

/// Writes Zig `[]const u8` text (always ASCII here) to a `fmt::Write`.
fn write_bytes<W: std::fmt::Write + ?Sized>(w: &mut W, bytes: &[u8]) -> fmt::Result {
    w.write_str(std::str::from_utf8(bytes).expect("format prefix must be UTF-8"))
}

crate::zig_enum! {
    /// `Linkage`.
    pub enum Linkage: u8, bits = 4 {
        Private = 9 => "private",
        Internal = 3 => "internal",
        Weak = 1 => "weak",
        WeakOdr = 10 => "weak_odr",
        Linkonce = 4 => "linkonce",
        LinkonceOdr = 11 => "linkonce_odr",
        AvailableExternally = 12 => "available_externally",
        Appending = 2 => "appending",
        Common = 8 => "common",
        ExternWeak = 7 => "extern_weak",
        External = 0 => "external",
    }
}

impl Linkage {
    // zig: Builder.zig:2835 format
    pub fn format<W: std::fmt::Write + ?Sized>(self, w: &mut W) -> fmt::Result {
        if self != Linkage::External {
            put!(w; " ", self.name())?;
        }
        Ok(())
    }

    // zig: Builder.zig:2839 formatOptional
    pub(crate) fn format_optional<W: std::fmt::Write + ?Sized>(
        data: Option<Linkage>,
        w: &mut W,
    ) -> fmt::Result {
        if let Some(linkage) = data {
            put!(w; " ", linkage.name())?;
        }
        Ok(())
    }

    // zig: Builder.zig:2842 fmtOptional
    pub fn fmt_optional(self_: Option<Linkage>) -> LinkageFmtOptionalResult {
        LinkageFmtOptionalResult { data: self_ }
    }
}

impl fmt::Display for Linkage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.format(f)
    }
}

/// `std.fmt.Alt(?Linkage, formatOptional)` returned by `Linkage.fmtOptional`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct LinkageFmtOptionalResult {
    pub data: Option<Linkage>,
}

impl fmt::Display for LinkageFmtOptionalResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Linkage::format_optional(self.data, f)
    }
}

crate::zig_enum! {
    /// `Preemption`.
    pub enum Preemption: u8, bits = 2 {
        DsoPreemptable = 0 => "dso_preemptable",
        DsoLocal = 1 => "dso_local",
        ImplicitDsoLocal = 2 => "implicit_dso_local",
    }
}

impl Preemption {
    // zig: Builder.zig:2852 format
    pub fn format<W: std::fmt::Write + ?Sized>(self, w: &mut W) -> fmt::Result {
        if self == Preemption::DsoLocal {
            put!(w; " ", self.name())?;
        }
        Ok(())
    }
}

impl fmt::Display for Preemption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.format(f)
    }
}

crate::zig_enum! {
    /// Rust model of `std.lang.SymbolVisibility`, the parameter of
    /// `Visibility.fromSymbolVisibility`.
    pub enum SymbolVisibility: u8, bits = 2 {
        Default = 0 => "default",
        Hidden = 1 => "hidden",
        Protected = 2 => "protected",
    }
}

crate::zig_enum! {
    /// `Visibility`.
    pub enum Visibility: u8, bits = 2 {
        Default = 0 => "default",
        Hidden = 1 => "hidden",
        Protected = 2 => "protected",
    }
}

impl Visibility {
    // zig: Builder.zig:2862 fromSymbolVisibility
    pub fn from_symbol_visibility(sv: SymbolVisibility) -> Visibility {
        match sv {
            SymbolVisibility::Default => Visibility::Default,
            SymbolVisibility::Hidden => Visibility::Hidden,
            SymbolVisibility::Protected => Visibility::Protected,
        }
    }

    // zig: Builder.zig:2870 format
    pub fn format<W: std::fmt::Write + ?Sized>(self, writer: &mut W) -> fmt::Result {
        if self != Visibility::Default {
            write!(writer, " {}", self.name())?;
        }
        Ok(())
    }
}

impl fmt::Display for Visibility {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.format(f)
    }
}

crate::zig_enum! {
    /// `DllStorageClass`.
    pub enum DllStorageClass: u8, bits = 2 {
        Default = 0 => "default",
        Dllimport = 1 => "dllimport",
        Dllexport = 2 => "dllexport",
    }
}

impl DllStorageClass {
    // zig: Builder.zig:2880 format
    pub fn format<W: std::fmt::Write + ?Sized>(self, w: &mut W) -> fmt::Result {
        if self != DllStorageClass::Default {
            put!(w; " ", self.name())?;
        }
        Ok(())
    }
}

impl fmt::Display for DllStorageClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.format(f)
    }
}

crate::zig_enum! {
    /// `ThreadLocal`.
    pub enum ThreadLocal: u8, bits = 3 {
        Default = 0 => "default",
        Generaldynamic = 1 => "generaldynamic",
        Localdynamic = 2 => "localdynamic",
        Initialexec = 3 => "initialexec",
        Localexec = 4 => "localexec",
    }
}

impl ThreadLocal {
    // zig: Builder.zig:2892 format
    pub fn format<W: std::fmt::Write + ?Sized>(self, w: &mut W) -> fmt::Result {
        ThreadLocalPrefixed {
            thread_local: self,
            prefix: b"",
        }
        .format(w)
    }

    // zig: Builder.zig:2915 fmt
    pub fn fmt(self, prefix: &[u8]) -> ThreadLocalPrefixed<'_> {
        ThreadLocalPrefixed {
            thread_local: self,
            prefix,
        }
    }
}

impl fmt::Display for ThreadLocal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.format(f)
    }
}

/// `ThreadLocal.Prefixed`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ThreadLocalPrefixed<'a> {
    pub thread_local: ThreadLocal,
    pub prefix: &'a [u8],
}

impl ThreadLocalPrefixed<'_> {
    // zig: Builder.zig:2900 format
    pub fn format<W: std::fmt::Write + ?Sized>(self, w: &mut W) -> fmt::Result {
        match self.thread_local {
            ThreadLocal::Default => Ok(()),
            ThreadLocal::Generaldynamic => {
                write_bytes(w, self.prefix)?;
                w.write_str("thread_local")
            }
            _ => {
                write_bytes(w, self.prefix)?;
                w.write_str("thread_local(")?;
                w.write_str(self.thread_local.name())?;
                w.write_str(")")
            }
        }
    }
}

impl fmt::Display for ThreadLocalPrefixed<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.format(f)
    }
}

crate::zig_enum! {
    /// `Mutability`.
    pub enum Mutability: u8, bits = 1 {
        Global = 0 => "global",
        Constant = 1 => "constant",
    }
}

crate::zig_enum! {
    /// `UnnamedAddr`.
    pub enum UnnamedAddr: u8, bits = 2 {
        Default = 0 => "default",
        UnnamedAddr = 1 => "unnamed_addr",
        LocalUnnamedAddr = 2 => "local_unnamed_addr",
    }
}

impl UnnamedAddr {
    // zig: Builder.zig:2927 format
    pub fn format<W: std::fmt::Write + ?Sized>(self, w: &mut W) -> fmt::Result {
        if self != UnnamedAddr::Default {
            put!(w; " ", self.name())?;
        }
        Ok(())
    }
}

impl fmt::Display for UnnamedAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.format(f)
    }
}

/// `AddrSpace`: `enum(u24) { default, _ }`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(transparent)]
pub struct AddrSpace(pub u32);

crate::impl_packed_newtype!(AddrSpace => 24);
crate::impl_extra_word_newtype!(AddrSpace);

impl AddrSpace {
    /// `@bitSizeOf(AddrSpace)`.
    pub const BITS: u32 = 24;

    pub const DEFAULT: AddrSpace = AddrSpace(0);

    // zig: Builder.zig:3021 format
    pub fn format<W: std::fmt::Write + ?Sized>(self, w: &mut W) -> fmt::Result {
        AddrSpacePrefixed {
            addr_space: self,
            prefix: b"",
        }
        .format(w)
    }

    // zig: Builder.zig:3037 fmt
    pub fn fmt(self, prefix: &[u8]) -> AddrSpacePrefixed<'_> {
        AddrSpacePrefixed {
            addr_space: self,
            prefix,
        }
    }
}

impl fmt::Display for AddrSpace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.format(f)
    }
}

/// `AddrSpace.x86`. See llvm/lib/Target/X86/X86.h
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AddrSpaceX86;

impl AddrSpaceX86 {
    pub const GS: AddrSpace = AddrSpace(256);
    pub const FS: AddrSpace = AddrSpace(257);
    pub const SS: AddrSpace = AddrSpace(258);

    pub const PTR32_SPTR: AddrSpace = AddrSpace(270);
    pub const PTR32_UPTR: AddrSpace = AddrSpace(271);
    pub const PTR64: AddrSpace = AddrSpace(272);
}

/// `AddrSpace.x86_64 = x86`.
pub type AddrSpaceX8664 = AddrSpaceX86;

/// `AddrSpace.avr`. See llvm/lib/Target/AVR/AVR.h
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AddrSpaceAvr;

impl AddrSpaceAvr {
    pub const DATA: AddrSpace = AddrSpace(0);
    pub const PROGRAM: AddrSpace = AddrSpace(1);
    pub const PROGRAM1: AddrSpace = AddrSpace(2);
    pub const PROGRAM2: AddrSpace = AddrSpace(3);
    pub const PROGRAM3: AddrSpace = AddrSpace(4);
    pub const PROGRAM4: AddrSpace = AddrSpace(5);
    pub const PROGRAM5: AddrSpace = AddrSpace(6);
}

/// `AddrSpace.nvptx`. See llvm/lib/Target/NVPTX/NVPTX.h
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AddrSpaceNvptx;

impl AddrSpaceNvptx {
    pub const GENERIC: AddrSpace = AddrSpace(0);
    pub const GLOBAL: AddrSpace = AddrSpace(1);
    pub const CONSTANT: AddrSpace = AddrSpace(2);
    pub const SHARED: AddrSpace = AddrSpace(3);
    pub const PARAM: AddrSpace = AddrSpace(4);
    pub const LOCAL: AddrSpace = AddrSpace(5);
}

/// `AddrSpace.amdgpu`. See llvm/lib/Target/AMDGPU/AMDGPU.h
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AddrSpaceAmdgpu;

impl AddrSpaceAmdgpu {
    pub const FLAT: AddrSpace = AddrSpace(0);
    pub const GLOBAL: AddrSpace = AddrSpace(1);
    pub const REGION: AddrSpace = AddrSpace(2);
    pub const LOCAL: AddrSpace = AddrSpace(3);
    pub const CONSTANT: AddrSpace = AddrSpace(4);
    pub const PRIVATE: AddrSpace = AddrSpace(5);
    pub const CONSTANT_32BIT: AddrSpace = AddrSpace(6);
    pub const BUFFER_FAT_POINTER: AddrSpace = AddrSpace(7);
    pub const BUFFER_RESOURCE: AddrSpace = AddrSpace(8);
    pub const BUFFER_STRIDED_POINTER: AddrSpace = AddrSpace(9);
    pub const PARAM_D: AddrSpace = AddrSpace(6);
    pub const PARAM_I: AddrSpace = AddrSpace(7);
    pub const CONSTANT_BUFFER_0: AddrSpace = AddrSpace(8);
    pub const CONSTANT_BUFFER_1: AddrSpace = AddrSpace(9);
    pub const CONSTANT_BUFFER_2: AddrSpace = AddrSpace(10);
    pub const CONSTANT_BUFFER_3: AddrSpace = AddrSpace(11);
    pub const CONSTANT_BUFFER_4: AddrSpace = AddrSpace(12);
    pub const CONSTANT_BUFFER_5: AddrSpace = AddrSpace(13);
    pub const CONSTANT_BUFFER_6: AddrSpace = AddrSpace(14);
    pub const CONSTANT_BUFFER_7: AddrSpace = AddrSpace(15);
    pub const CONSTANT_BUFFER_8: AddrSpace = AddrSpace(16);
    pub const CONSTANT_BUFFER_9: AddrSpace = AddrSpace(17);
    pub const CONSTANT_BUFFER_10: AddrSpace = AddrSpace(18);
    pub const CONSTANT_BUFFER_11: AddrSpace = AddrSpace(19);
    pub const CONSTANT_BUFFER_12: AddrSpace = AddrSpace(20);
    pub const CONSTANT_BUFFER_13: AddrSpace = AddrSpace(21);
    pub const CONSTANT_BUFFER_14: AddrSpace = AddrSpace(22);
    pub const CONSTANT_BUFFER_15: AddrSpace = AddrSpace(23);
    pub const STREAMOUT_REGISTER: AddrSpace = AddrSpace(128);
}

/// `AddrSpace.spirv`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AddrSpaceSpirv;

impl AddrSpaceSpirv {
    pub const FUNCTION: AddrSpace = AddrSpace(0);
    pub const CROSS_WORKGROUP: AddrSpace = AddrSpace(1);
    pub const UNIFORM_CONSTANT: AddrSpace = AddrSpace(2);
    pub const WORKGROUP: AddrSpace = AddrSpace(3);
    pub const GENERIC: AddrSpace = AddrSpace(4);
    pub const DEVICE_ONLY_INTEL: AddrSpace = AddrSpace(5);
    pub const HOST_ONLY_INTEL: AddrSpace = AddrSpace(6);
    pub const INPUT: AddrSpace = AddrSpace(7);
}

/// `AddrSpace.wasm`. See llvm/include/llvm/CodeGen/WasmAddressSpaces.h
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AddrSpaceWasm;

impl AddrSpaceWasm {
    pub const DEFAULT: AddrSpace = AddrSpace(0);
    pub const VARIABLE: AddrSpace = AddrSpace(1);
    pub const EXTERNREF: AddrSpace = AddrSpace(10);
    pub const FUNCREF: AddrSpace = AddrSpace(20);
}

/// `AddrSpace.Prefixed`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AddrSpacePrefixed<'a> {
    pub addr_space: AddrSpace,
    pub prefix: &'a [u8],
}

impl AddrSpacePrefixed<'_> {
    // zig: Builder.zig:3029 format
    pub fn format<W: std::fmt::Write + ?Sized>(self, w: &mut W) -> fmt::Result {
        match self.addr_space {
            AddrSpace::DEFAULT => Ok(()),
            _ => {
                write_bytes(w, self.prefix)?;
                put!(w; "addrspace(", self.addr_space.0, ")")
            }
        }
    }
}

impl fmt::Display for AddrSpacePrefixed<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.format(f)
    }
}

crate::zig_enum! {
    /// `ExternallyInitialized`.
    pub enum ExternallyInitialized: u8, bits = 1 {
        Default = 0 => "default",
        ExternallyInitialized = 1 => "externally_initialized",
    }
}

impl ExternallyInitialized {
    // zig: Builder.zig:3046 format
    pub fn format<W: std::fmt::Write + ?Sized>(self, w: &mut W) -> fmt::Result {
        if self != ExternallyInitialized::Default {
            put!(w; " ", self.name())?;
        }
        Ok(())
    }
}

impl fmt::Display for ExternallyInitialized {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.format(f)
    }
}

/// `Alignment`: `enum(u6) { default = maxInt(u6), _ }`, the log2 of the byte
/// alignment.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(transparent)]
pub struct Alignment(pub u8);

crate::impl_packed_newtype!(Alignment => 6);
crate::impl_extra_word_newtype!(Alignment);

/// `Alignment.Lazy`: `enum(u32) { _ }`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(transparent)]
pub struct AlignmentLazy(pub u32);

crate::impl_packed_newtype!(AlignmentLazy => 32);
crate::impl_extra_word_newtype!(AlignmentLazy);

/// `maxInt(u6)`.
const MAX_U6: u32 = 63;

impl AlignmentLazy {
    // zig: Builder.zig:3060 wrap
    pub fn wrap(a: Alignment) -> AlignmentLazy {
        AlignmentLazy(a.0 as u32)
    }

    // zig: Builder.zig:3063 resolve
    pub fn resolve(self, b: &Builder) -> Alignment {
        match self.0 {
            raw @ 0..=MAX_U6 => Alignment(raw as u8),
            offset_index => b.alignment_forward_references[(offset_index - MAX_U6) as usize],
        }
    }

    // zig: Builder.zig:3070 fromFwdRefIndex
    pub(crate) fn from_fwd_ref_index(index: usize) -> AlignmentLazy {
        AlignmentLazy(u32::try_from(index + MAX_U6 as usize).unwrap())
    }

    // zig: Builder.zig:3073 toFwdRefIndex
    pub(crate) fn to_fwd_ref_index(self) -> usize {
        (self.0 - MAX_U6) as usize
    }
}

impl Alignment {
    /// `@bitSizeOf(Alignment)`.
    pub const BITS: u32 = 6;

    pub const DEFAULT: Alignment = Alignment(63);

    // zig: Builder.zig:3078 fromByteUnits
    pub fn from_byte_units(bytes: u64) -> Alignment {
        if bytes == 0 {
            return Alignment::DEFAULT;
        }
        assert!(bytes.is_power_of_two());
        assert!(bytes <= 1 << 32);
        Alignment(bytes.trailing_zeros() as u8)
    }

    // zig: Builder.zig:3085 toByteUnits
    pub fn to_byte_units(self) -> Option<u64> {
        match self {
            Alignment::DEFAULT => None,
            _ => Some(1u64 << self.0),
        }
    }

    /// Align an address forward to this alignment. Asserts that `a` is not `.default`.
    // zig: Builder.zig:3093 forward
    pub fn forward(self, addr: u64) -> u64 {
        assert!(self != Alignment::DEFAULT);
        let x = (1u64 << self.0) - 1;
        (addr + x) & !x
    }

    /// Check if an address is aligned to this amount. Asserts that `a` is not `.default`.
    // zig: Builder.zig:3100 check
    pub fn check(self, addr: u64) -> bool {
        assert!(self != Alignment::DEFAULT);
        addr.trailing_zeros() >= self.0 as u32
    }

    /// Asserts that neither `lhs` nor `rhs` is `.default`.
    // zig: Builder.zig:3106 max
    pub fn max(self, rhs: Alignment) -> Alignment {
        let lhs = self;
        assert!(lhs != Alignment::DEFAULT);
        assert!(rhs != Alignment::DEFAULT);
        Alignment(lhs.0.max(rhs.0))
    }

    /// Asserts that neither `lhs` nor `rhs` is `.default`.
    // zig: Builder.zig:3113 order
    pub fn order(self, rhs: Alignment) -> std::cmp::Ordering {
        let lhs = self;
        assert!(lhs != Alignment::DEFAULT);
        assert!(rhs != Alignment::DEFAULT);
        lhs.0.cmp(&rhs.0)
    }

    /// Returns the LLVM encoding (`u6`): 0 for default, else log2 + 1.
    // zig: Builder.zig:3119 toLlvm
    pub fn to_llvm(self) -> u8 {
        match self {
            Alignment::DEFAULT => 0,
            _ => self.0 + 1,
        }
    }

    // zig: Builder.zig:3136 fmt
    pub fn fmt(self, prefix: &[u8]) -> AlignmentPrefixed<'_> {
        AlignmentPrefixed {
            alignment: self,
            prefix,
        }
    }
}

/// `Alignment.Prefixed`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AlignmentPrefixed<'a> {
    pub alignment: Alignment,
    pub prefix: &'a [u8],
}

impl AlignmentPrefixed<'_> {
    // zig: Builder.zig:3130 format
    pub fn format<W: std::fmt::Write + ?Sized>(self, w: &mut W) -> fmt::Result {
        let Some(byte_units) = self.alignment.to_byte_units() else {
            return Ok(());
        };
        write_bytes(w, self.prefix)?;
        put!(w; "align ", byte_units)
    }
}

impl fmt::Display for AlignmentPrefixed<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.format(f)
    }
}

/// `CallConv`: `enum(u10) { ..., _ }`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(transparent)]
pub struct CallConv(pub u16);

crate::impl_packed_newtype!(CallConv => 10);

impl CallConv {
    /// `@bitSizeOf(CallConv)`.
    pub const BITS: u32 = 10;

    pub const CCC: CallConv = CallConv(0);
    pub const FASTCC: CallConv = CallConv(8);
    pub const COLDCC: CallConv = CallConv(9);
    pub const GHCCC: CallConv = CallConv(10);
    pub const WEBKIT_JSCC: CallConv = CallConv(12);
    pub const ANYREGCC: CallConv = CallConv(13);
    pub const PRESERVE_MOSTCC: CallConv = CallConv(14);
    pub const PRESERVE_ALLCC: CallConv = CallConv(15);
    pub const SWIFTCC: CallConv = CallConv(16);
    pub const CXX_FAST_TLSCC: CallConv = CallConv(17);
    pub const TAILCC: CallConv = CallConv(18);
    pub const CFGUARD_CHECKCC: CallConv = CallConv(19);
    pub const SWIFTTAILCC: CallConv = CallConv(20);
    pub const PRESERVE_NONECC: CallConv = CallConv(21);
    pub const X86_STDCALLCC: CallConv = CallConv(64);
    pub const X86_FASTCALLCC: CallConv = CallConv(65);
    pub const ARM_APCSCC: CallConv = CallConv(66);
    pub const ARM_AAPCSCC: CallConv = CallConv(67);
    pub const ARM_AAPCS_VFPCC: CallConv = CallConv(68);
    pub const MSP430_INTRCC: CallConv = CallConv(69);
    pub const X86_THISCALLCC: CallConv = CallConv(70);
    pub const PTX_KERNEL: CallConv = CallConv(71);
    pub const PTX_DEVICE: CallConv = CallConv(72);
    pub const SPIR_FUNC: CallConv = CallConv(75);
    pub const SPIR_KERNEL: CallConv = CallConv(76);
    pub const INTEL_OCL_BICC: CallConv = CallConv(77);
    pub const X86_64_SYSVCC: CallConv = CallConv(78);
    pub const WIN64CC: CallConv = CallConv(79);
    pub const X86_VECTORCALLCC: CallConv = CallConv(80);
    pub const HHVMCC: CallConv = CallConv(81);
    pub const HHVM_CCC: CallConv = CallConv(82);
    pub const X86_INTRCC: CallConv = CallConv(83);
    pub const AVR_INTRCC: CallConv = CallConv(84);
    pub const AVR_SIGNALCC: CallConv = CallConv(85);
    pub const AVR_BUILTINCC: CallConv = CallConv(86);
    pub const AMDGPU_VS: CallConv = CallConv(87);
    pub const AMDGPU_GS: CallConv = CallConv(88);
    pub const AMDGPU_PS: CallConv = CallConv(89);
    pub const AMDGPU_CS: CallConv = CallConv(90);
    pub const AMDGPU_KERNEL: CallConv = CallConv(91);
    pub const X86_REGCALLCC: CallConv = CallConv(92);
    pub const AMDGPU_HS: CallConv = CallConv(93);
    pub const MSP430_BUILTINCC: CallConv = CallConv(94);
    pub const AMDGPU_LS: CallConv = CallConv(95);
    pub const AMDGPU_ES: CallConv = CallConv(96);
    pub const AARCH64_VECTOR_PCS: CallConv = CallConv(97);
    pub const AARCH64_SVE_VECTOR_PCS: CallConv = CallConv(98);
    pub const AMDGPU_GFX: CallConv = CallConv(100);
    pub const M68K_INTRCC: CallConv = CallConv(101);
    pub const AARCH64_SME_PRESERVEMOST_FROM_X0: CallConv = CallConv(102);
    pub const AARCH64_SME_PRESERVEMOST_FROM_X2: CallConv = CallConv(103);
    pub const M68K_RTDCC: CallConv = CallConv(106);
    pub const RISCV_VECTORCALLCC: CallConv = CallConv(110);

    pub const DEFAULT: CallConv = CallConv::CCC;

    /// The named tags with their Zig tag text, in declaration order.
    pub const NAMED: &'static [(CallConv, &'static str)] = &[
        (CallConv::CCC, "ccc"),
        (CallConv::FASTCC, "fastcc"),
        (CallConv::COLDCC, "coldcc"),
        (CallConv::GHCCC, "ghccc"),
        (CallConv::WEBKIT_JSCC, "webkit_jscc"),
        (CallConv::ANYREGCC, "anyregcc"),
        (CallConv::PRESERVE_MOSTCC, "preserve_mostcc"),
        (CallConv::PRESERVE_ALLCC, "preserve_allcc"),
        (CallConv::SWIFTCC, "swiftcc"),
        (CallConv::CXX_FAST_TLSCC, "cxx_fast_tlscc"),
        (CallConv::TAILCC, "tailcc"),
        (CallConv::CFGUARD_CHECKCC, "cfguard_checkcc"),
        (CallConv::SWIFTTAILCC, "swifttailcc"),
        (CallConv::PRESERVE_NONECC, "preserve_nonecc"),
        (CallConv::X86_STDCALLCC, "x86_stdcallcc"),
        (CallConv::X86_FASTCALLCC, "x86_fastcallcc"),
        (CallConv::ARM_APCSCC, "arm_apcscc"),
        (CallConv::ARM_AAPCSCC, "arm_aapcscc"),
        (CallConv::ARM_AAPCS_VFPCC, "arm_aapcs_vfpcc"),
        (CallConv::MSP430_INTRCC, "msp430_intrcc"),
        (CallConv::X86_THISCALLCC, "x86_thiscallcc"),
        (CallConv::PTX_KERNEL, "ptx_kernel"),
        (CallConv::PTX_DEVICE, "ptx_device"),
        (CallConv::SPIR_FUNC, "spir_func"),
        (CallConv::SPIR_KERNEL, "spir_kernel"),
        (CallConv::INTEL_OCL_BICC, "intel_ocl_bicc"),
        (CallConv::X86_64_SYSVCC, "x86_64_sysvcc"),
        (CallConv::WIN64CC, "win64cc"),
        (CallConv::X86_VECTORCALLCC, "x86_vectorcallcc"),
        (CallConv::HHVMCC, "hhvmcc"),
        (CallConv::HHVM_CCC, "hhvm_ccc"),
        (CallConv::X86_INTRCC, "x86_intrcc"),
        (CallConv::AVR_INTRCC, "avr_intrcc"),
        (CallConv::AVR_SIGNALCC, "avr_signalcc"),
        (CallConv::AVR_BUILTINCC, "avr_builtincc"),
        (CallConv::AMDGPU_VS, "amdgpu_vs"),
        (CallConv::AMDGPU_GS, "amdgpu_gs"),
        (CallConv::AMDGPU_PS, "amdgpu_ps"),
        (CallConv::AMDGPU_CS, "amdgpu_cs"),
        (CallConv::AMDGPU_KERNEL, "amdgpu_kernel"),
        (CallConv::X86_REGCALLCC, "x86_regcallcc"),
        (CallConv::AMDGPU_HS, "amdgpu_hs"),
        (CallConv::MSP430_BUILTINCC, "msp430_builtincc"),
        (CallConv::AMDGPU_LS, "amdgpu_ls"),
        (CallConv::AMDGPU_ES, "amdgpu_es"),
        (CallConv::AARCH64_VECTOR_PCS, "aarch64_vector_pcs"),
        (CallConv::AARCH64_SVE_VECTOR_PCS, "aarch64_sve_vector_pcs"),
        (CallConv::AMDGPU_GFX, "amdgpu_gfx"),
        (CallConv::M68K_INTRCC, "m68k_intrcc"),
        (
            CallConv::AARCH64_SME_PRESERVEMOST_FROM_X0,
            "aarch64_sme_preservemost_from_x0",
        ),
        (
            CallConv::AARCH64_SME_PRESERVEMOST_FROM_X2,
            "aarch64_sme_preservemost_from_x2",
        ),
        (CallConv::M68K_RTDCC, "m68k_rtdcc"),
        (CallConv::RISCV_VECTORCALLCC, "riscv_vectorcallcc"),
    ];

    /// `@tagName` for a named tag; `None` for an unnamed value.
    pub fn name(self) -> Option<&'static str> {
        CallConv::NAMED
            .iter()
            .find(|(cc, _)| *cc == self)
            .map(|&(_, name)| name)
    }

    // zig: Builder.zig:3211 format
    pub fn format<W: std::fmt::Write + ?Sized>(self, w: &mut W) -> fmt::Result {
        if self == CallConv::DEFAULT {
            return Ok(());
        }
        match self {
            // gleamx fix: LLVM 22's parser has no keyword for these (WebKit_JS
            // is obsolete; AVR_BUILTIN, MSP430_BUILTIN and M68k_INTR never had
            // one; RISCV_VectorCall is spelled `riscv_vector_cc`), so they are
            // printed in the numeric form `cc<N>` LLVM accepts for any
            // convention. The numbers are LLVM's `CallingConv::ID`s, which the
            // bitcode already records.
            CallConv::WEBKIT_JSCC
            | CallConv::AVR_BUILTINCC
            | CallConv::MSP430_BUILTINCC
            | CallConv::M68K_INTRCC
            | CallConv::RISCV_VECTORCALLCC => put!(w; " cc", self.0),
            _ => match self.name() {
                Some(name) => put!(w; " ", name),
                None => put!(w; " cc", self.0),
            },
        }
    }
}

impl fmt::Display for CallConv {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.format(f)
    }
}

/// `Global`. Zig field defaults: `linkage = .external`,
/// `preemption = .dso_preemptable`, `visibility`, `dll_storage_class`,
/// `unnamed_addr`, `addr_space`, `externally_initialized` = `.default`,
/// `partition = .none`, `dbg = .none`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Global {
    pub linkage: Linkage,
    pub preemption: Preemption,
    pub visibility: Visibility,
    pub dll_storage_class: DllStorageClass,
    pub unnamed_addr: UnnamedAddr,
    pub addr_space: AddrSpace,
    pub externally_initialized: ExternallyInitialized,
    pub type_: Type,
    pub partition: String,
    pub dbg: MetadataOptional,
    pub kind: GlobalKind,
}

/// The anonymous `union(enum)` type of `Global.kind`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum GlobalKind {
    Alias(AliasIndex),
    Variable(VariableIndex),
    Function(FunctionIndex),
    Replaced(GlobalIndex),
}

/// `Global.Index`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(transparent)]
pub struct GlobalIndex(pub u32);

crate::impl_packed_newtype!(GlobalIndex => 32);
crate::impl_extra_word_newtype!(GlobalIndex);

/// The anonymous return type of `Global.Index.strtab`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct GlobalIndexStrtabResult {
    pub offset: u32,
    pub size: u32,
}

/// `Global.Index.FormatData`.
#[derive(Clone, Copy, Debug)]
pub struct GlobalIndexFormatData<'a> {
    pub global: GlobalIndex,
    pub builder: &'a Builder,
}

impl fmt::Display for GlobalIndexFormatData<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        GlobalIndex::format(*self, f)
    }
}

impl GlobalIndex {
    pub const NONE: GlobalIndex = GlobalIndex(u32::MAX);

    // zig: Builder.zig:3403 unwrap
    pub fn unwrap(self, builder: &Builder) -> GlobalIndex {
        let mut cur = self;
        loop {
            match builder.globals[cur.0 as usize].kind {
                // gleamx fix: a deleted global is `Replaced(NONE)`; it unwraps to
                // itself, so the loops over variables, functions and aliases see a
                // `Replaced` kind and skip it instead of indexing `globals` with `NONE`.
                GlobalKind::Replaced(GlobalIndex::NONE) => return cur,
                GlobalKind::Replaced(replacement) => cur = replacement,
                _ => return cur,
            }
        }
    }

    // zig: Builder.zig:3413 eql
    pub fn eql(self, other: GlobalIndex, builder: &Builder) -> bool {
        self.unwrap(builder) == other.unwrap(builder)
    }

    // zig: Builder.zig:3417 ptr
    pub fn ptr(self, builder: &mut Builder) -> &mut Global {
        let index = self.unwrap(builder).0 as usize;
        &mut builder.globals[index]
    }

    // zig: Builder.zig:3421 ptrConst
    pub fn ptr_const(self, builder: &Builder) -> &Global {
        &builder.globals[self.unwrap(builder).0 as usize]
    }

    // zig: Builder.zig:3425 name
    pub fn name(self, builder: &Builder) -> StrtabString {
        *builder
            .globals
            .get_index(self.unwrap(builder).0 as usize)
            .unwrap()
            .0
    }

    // zig: Builder.zig:3429 strtab
    pub fn strtab(self, builder: &Builder) -> GlobalIndexStrtabResult {
        let Some(name_index) = self.name(builder).to_index() else {
            return GlobalIndexStrtabResult { offset: 0, size: 0 };
        };

        GlobalIndexStrtabResult {
            offset: builder.strtab_string_indices[name_index],
            size: builder.strtab_string_indices[name_index + 1]
                - builder.strtab_string_indices[name_index],
        }
    }

    // zig: Builder.zig:3445 typeOf
    pub fn type_of(self, builder: &Builder) -> Type {
        self.ptr_const(builder).type_
    }

    // zig: Builder.zig:3449 toConst
    pub fn to_const(self) -> Constant {
        Constant(Constant::FIRST_GLOBAL.0 + self.0)
    }

    // zig: Builder.zig:3453 toValue
    pub fn to_value(self) -> Value {
        self.to_const().to_value()
    }

    // zig: Builder.zig:3457 setLinkage
    pub fn set_linkage(self, linkage: Linkage, builder: &mut Builder) {
        self.ptr(builder).linkage = linkage;
        self.update_dso_local(builder);
    }

    // zig: Builder.zig:3462 setVisibility
    pub fn set_visibility(self, visibility: Visibility, builder: &mut Builder) {
        self.ptr(builder).visibility = visibility;
        self.update_dso_local(builder);
    }

    // zig: Builder.zig:3467 setDllStorageClass
    pub fn set_dll_storage_class(self, class: DllStorageClass, builder: &mut Builder) {
        self.ptr(builder).dll_storage_class = class;
    }

    // zig: Builder.zig:3471 setUnnamedAddr
    pub fn set_unnamed_addr(self, unnamed_addr: UnnamedAddr, builder: &mut Builder) {
        self.ptr(builder).unnamed_addr = unnamed_addr;
    }

    // zig: Builder.zig:3475 setDebugMetadata
    pub fn set_debug_metadata(self, dbg: Metadata, builder: &mut Builder) {
        self.ptr(builder).dbg = dbg.to_optional();
    }

    // zig: Builder.zig:3479 getDebugMetadata
    pub fn get_debug_metadata(self, builder: &Builder) -> MetadataOptional {
        self.ptr_const(builder).dbg
    }

    // zig: Builder.zig:3487 format
    pub(crate) fn format<W: std::fmt::Write + ?Sized>(
        data: GlobalIndexFormatData<'_>,
        w: &mut W,
    ) -> fmt::Result {
        let global = data.global.unwrap(data.builder);
        // gleamx fix: `print` numbers unnamed globals in print order, as LLVM
        // does, instead of printing the id `addGlobal` assigned.
        if let Some(&slot) = data.builder.print_global_slots.get(global.0 as usize)
            && slot != u32::MAX
        {
            w.write_char('@')?;
            return write_int(w, slot);
        }
        w.write_char('@')?;
        StrtabString::format(
            global.name(data.builder).fmt(
                data.builder,
                Some(QuoteBehavior::QuoteUnlessValidIdentifier),
            ),
            w,
        )
    }

    // zig: Builder.zig:3492 fmt
    pub fn fmt(self, builder: &Builder) -> GlobalIndexFormatData<'_> {
        GlobalIndexFormatData {
            global: self,
            builder,
        }
    }

    // zig: Builder.zig:3496 rename
    pub fn rename(self, new_name: StrtabString, builder: &mut Builder) {
        builder.ensure_unused_global_capacity(new_name);
        self.rename_assume_capacity(new_name, builder);
    }

    // zig: Builder.zig:3501 takeName
    pub fn take_name(self, other: GlobalIndex, builder: &mut Builder) {
        builder.ensure_unused_global_capacity(StrtabString::EMPTY);
        self.take_name_assume_capacity(other, builder);
    }

    // zig: Builder.zig:3506 replace
    pub fn replace(self, other: GlobalIndex, builder: &mut Builder) {
        builder.ensure_unused_global_capacity(StrtabString::EMPTY);
        self.replace_assume_capacity(other, builder);
    }

    // zig: Builder.zig:3511 delete
    pub fn delete(self, builder: &mut Builder) {
        self.ptr(builder).kind = GlobalKind::Replaced(GlobalIndex::NONE);
    }

    /// Replaces whatever this `Global` currently contains with a new `Function`. Similar to
    /// `Builder.addFunction`, but the same `Global` is reused.
    ///
    /// Upstream leaves `strip` `undefined`; it is only read once
    /// `WipFunction.finish` has set it. The port passes `true`.
    // zig: Builder.zig:3517 toNewFunction
    pub fn to_new_function(self, builder: &mut Builder) -> FunctionIndex {
        let global = self;
        builder.functions.reserve(1);
        let function = FunctionIndex(u32::try_from(builder.functions.len()).unwrap());
        builder.functions.push(Function::new(global, true));
        global.ptr(builder).kind = GlobalKind::Function(function);
        function
    }

    /// Replaces whatever this `Global` currently contains with a new `Variable`. Similar to
    /// `Builder.addVariable`, but the same `Global` is reused.
    // zig: Builder.zig:3531 toNewVariable
    pub fn to_new_variable(self, builder: &mut Builder) -> VariableIndex {
        let global = self;
        builder.variables.reserve(1);
        let variable = VariableIndex(u32::try_from(builder.variables.len()).unwrap());
        builder.variables.push(Variable {
            global,
            thread_local: ThreadLocal::Default,
            mutability: Mutability::Global,
            init: Constant::NO_INIT,
            section: String::NONE,
            comdat: ComdatIndex::NONE,
            alignment: Alignment::DEFAULT,
        });
        global.ptr(builder).kind = GlobalKind::Variable(variable);
        variable
    }

    /// Replaces whatever this `Global` currently contains with a new `Alias`. Similar to
    /// `Builder.addAlias`, but the same `Global` is reused.
    // zig: Builder.zig:3542 toNewAlias
    pub fn to_new_alias(self, builder: &mut Builder) -> AliasIndex {
        let global = self;
        builder.aliases.reserve(1);
        let alias = AliasIndex(u32::try_from(builder.aliases.len()).unwrap());
        builder.aliases.push(Alias {
            global,
            thread_local: ThreadLocal::Default,
            aliasee: Constant::NONE,
        });
        global.ptr(builder).kind = GlobalKind::Alias(alias);
        alias
    }

    // zig: Builder.zig:3551 updateDsoLocal
    pub(crate) fn update_dso_local(self, builder: &mut Builder) {
        let self_ptr = self.ptr(builder);
        match self_ptr.linkage {
            Linkage::Private | Linkage::Internal => {
                self_ptr.visibility = Visibility::Default;
                self_ptr.dll_storage_class = DllStorageClass::Default;
                self_ptr.preemption = Preemption::ImplicitDsoLocal;
            }
            Linkage::ExternWeak => {
                if self_ptr.preemption == Preemption::ImplicitDsoLocal {
                    self_ptr.preemption = Preemption::DsoLocal;
                }
            }
            _ => match self_ptr.visibility {
                Visibility::Default => {
                    if self_ptr.preemption == Preemption::ImplicitDsoLocal {
                        self_ptr.preemption = Preemption::DsoLocal;
                    }
                }
                _ => self_ptr.preemption = Preemption::ImplicitDsoLocal,
            },
        }
    }

    /// Zig's `globals.setKey(index, new_name)` is `IndexMap::replace_index`,
    /// which keeps the entry's index (and so the global order).
    // zig: Builder.zig:3571 renameAssumeCapacity
    pub(crate) fn rename_assume_capacity(self, new_name: StrtabString, builder: &mut Builder) {
        let old_name = self.name(builder);
        if new_name == old_name {
            return;
        }
        let index = self.unwrap(builder).0 as usize;
        builder
            .globals
            .replace_index(index, new_name)
            .unwrap_or_else(|_| panic!("global name already in use"));
        if !old_name.is_anon() {
            return;
        }
        builder.next_unnamed_global = StrtabString(builder.next_unnamed_global.0 - 1);
        if builder.next_unnamed_global == old_name {
            return;
        }
        // gleamx fix: move the global with the last unnamed id into the freed
        // id directly. Upstream renamed it recursively, which freed its id a
        // second time (decrementing `next_unnamed_global` again) and cascaded
        // until the counter underflowed, whenever an unnamed global other than
        // the last was renamed (e.g. by `takeName`).
        let last = builder.get_global(builder.next_unnamed_global).unwrap();
        builder
            .globals
            .replace_index(last.0 as usize, old_name)
            .unwrap_or_else(|_| panic!("global name already in use"));
    }

    // zig: Builder.zig:3582 takeNameAssumeCapacity
    pub(crate) fn take_name_assume_capacity(self, other: GlobalIndex, builder: &mut Builder) {
        // gleamx fix: like LLVM's `Value::takeName`, `other` ends up unnamed
        // (numbered, `@N`), not named "" (printed `@`, which is not valid IR),
        // and taking the name of an unnamed global leaves `self` unnamed.
        let other_name = other.name(builder);
        other.make_anon_assume_capacity(builder);
        if other_name.is_anon() || other_name == StrtabString::EMPTY {
            self.make_anon_assume_capacity(builder);
        } else {
            self.rename_assume_capacity(other_name, builder);
        }
    }

    /// gleamx fix: gives a named global the next unnamed id, as `addGlobal`
    /// does for `.empty`. Unnamed globals keep their id.
    // zig: reference/Builder.zig:3778 makeAnonAssumeCapacity (gleamx fix)
    pub(crate) fn make_anon_assume_capacity(self, builder: &mut Builder) {
        if self.name(builder).is_anon() {
            return;
        }
        let id = builder.next_unnamed_global;
        assert!(id != builder.next_replaced_global);
        builder.next_unnamed_global = StrtabString(id.0 + 1);
        self.rename_assume_capacity(id, builder);
    }

    // zig: Builder.zig:3588 replaceAssumeCapacity
    pub(crate) fn replace_assume_capacity(self, other: GlobalIndex, builder: &mut Builder) {
        if self.eql(other, builder) {
            return;
        }
        builder.next_replaced_global = StrtabString(builder.next_replaced_global.0 - 1);
        self.rename_assume_capacity(builder.next_replaced_global, builder);
        let other = other.unwrap(builder);
        self.ptr(builder).kind = GlobalKind::Replaced(other);
    }
}

/// `Alias`. Zig field defaults: `thread_local = .default`,
/// `aliasee = .no_init`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Alias {
    pub global: GlobalIndex,
    pub thread_local: ThreadLocal,
    pub aliasee: Constant,
}

/// `Alias.Index`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(transparent)]
pub struct AliasIndex(pub u32);

crate::impl_packed_newtype!(AliasIndex => 32);
crate::impl_extra_word_newtype!(AliasIndex);

impl AliasIndex {
    pub const NONE: AliasIndex = AliasIndex(u32::MAX);

    // zig: Builder.zig:3606 ptr
    pub fn ptr(self, builder: &mut Builder) -> &mut Alias {
        &mut builder.aliases[self.0 as usize]
    }

    // zig: Builder.zig:3610 ptrConst
    pub fn ptr_const(self, builder: &Builder) -> &Alias {
        &builder.aliases[self.0 as usize]
    }

    // zig: Builder.zig:3614 name
    pub fn name(self, builder: &Builder) -> StrtabString {
        self.ptr_const(builder).global.name(builder)
    }

    // zig: Builder.zig:3618 rename
    pub fn rename(self, new_name: StrtabString, builder: &mut Builder) {
        self.ptr_const(builder).global.rename(new_name, builder)
    }

    // zig: Builder.zig:3622 typeOf
    pub fn type_of(self, builder: &Builder) -> Type {
        self.ptr_const(builder).global.type_of(builder)
    }

    // zig: Builder.zig:3626 toConst
    pub fn to_const(self, builder: &Builder) -> Constant {
        self.ptr_const(builder).global.to_const()
    }

    // zig: Builder.zig:3630 toValue
    pub fn to_value(self, builder: &Builder) -> Value {
        self.to_const(builder).to_value()
    }

    // zig: Builder.zig:3634 getAliasee
    pub fn get_aliasee(self, builder: &Builder) -> GlobalIndex {
        let aliasee = self.ptr_const(builder).aliasee.get_base(builder);
        assert!(aliasee != GlobalIndex::NONE);
        aliasee
    }

    // zig: Builder.zig:3640 setAliasee
    pub fn set_aliasee(self, aliasee: Constant, builder: &mut Builder) {
        self.ptr(builder).aliasee = aliasee;
    }
}

/// `Variable`. Zig field defaults: `thread_local = .default`,
/// `mutability = .global`, `init = .no_init`, `section = .none`,
/// `comdat = .none`, `alignment = .default`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Variable {
    pub global: GlobalIndex,
    pub thread_local: ThreadLocal,
    pub mutability: Mutability,
    pub init: Constant,
    pub section: String,
    // zig: reference/Builder.zig:3850 Variable.comdat (Roc addition)
    pub comdat: ComdatIndex,
    pub alignment: Alignment,
}

/// `Variable.Index`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(transparent)]
pub struct VariableIndex(pub u32);

crate::impl_packed_newtype!(VariableIndex => 32);
crate::impl_extra_word_newtype!(VariableIndex);

impl VariableIndex {
    pub const NONE: VariableIndex = VariableIndex(u32::MAX);

    // zig: Builder.zig:3658 ptr
    pub fn ptr(self, builder: &mut Builder) -> &mut Variable {
        &mut builder.variables[self.0 as usize]
    }

    // zig: Builder.zig:3662 ptrConst
    pub fn ptr_const(self, builder: &Builder) -> &Variable {
        &builder.variables[self.0 as usize]
    }

    // zig: Builder.zig:3666 name
    pub fn name(self, builder: &Builder) -> StrtabString {
        self.ptr_const(builder).global.name(builder)
    }

    // zig: Builder.zig:3670 rename
    pub fn rename(self, new_name: StrtabString, builder: &mut Builder) {
        self.ptr_const(builder).global.rename(new_name, builder)
    }

    // zig: Builder.zig:3674 typeOf
    pub fn type_of(self, builder: &Builder) -> Type {
        self.ptr_const(builder).global.type_of(builder)
    }

    // zig: Builder.zig:3678 toConst
    pub fn to_const(self, builder: &Builder) -> Constant {
        self.ptr_const(builder).global.to_const()
    }

    // zig: Builder.zig:3682 toValue
    pub fn to_value(self, builder: &Builder) -> Value {
        self.to_const(builder).to_value()
    }

    // zig: Builder.zig:3686 setThreadLocal
    pub fn set_thread_local(self, thread_local: ThreadLocal, builder: &mut Builder) {
        self.ptr(builder).thread_local = thread_local;
    }

    // zig: Builder.zig:3690 setMutability
    pub fn set_mutability(self, mutability: Mutability, builder: &mut Builder) {
        self.ptr(builder).mutability = mutability;
    }

    // zig: Builder.zig:3694 setInitializer
    pub fn set_initializer(self, initializer: Constant, builder: &mut Builder) {
        if initializer != Constant::NO_INIT {
            let variable_global = self.ptr_const(builder).global;
            let initializer_type = initializer.type_of(builder);
            let global = variable_global.ptr(builder);
            global.type_ = initializer_type;
        }
        self.ptr(builder).init = initializer;
    }

    // zig: Builder.zig:3708 setSection
    pub fn set_section(self, section: String, builder: &mut Builder) {
        self.ptr(builder).section = section;
    }

    // zig: Builder.zig:3712 setAlignment
    pub fn set_alignment(self, alignment: Alignment, builder: &mut Builder) {
        self.ptr(builder).alignment = alignment;
    }

    // zig: Builder.zig:3716 getAlignment
    pub fn get_alignment(self, builder: &mut Builder) -> Alignment {
        self.ptr(builder).alignment
    }

    // zig: Builder.zig:3720 setGlobalVariableExpression
    pub fn set_global_variable_expression(self, expression: Metadata, builder: &mut Builder) {
        self.ptr_const(builder)
            .global
            .set_debug_metadata(expression, builder);
    }

    // zig: Builder.zig:3724 getGlobalVariableExpression
    pub fn get_global_variable_expression(self, builder: &mut Builder) -> MetadataOptional {
        self.ptr_const(builder).global.get_debug_metadata(builder)
    }

    // zig: reference/Builder.zig:3927 setComdat (Roc addition)
    pub fn set_comdat(self, comdat: ComdatIndex, builder: &mut Builder) {
        self.ptr(builder).comdat = comdat;
    }
}

/// A COMDAT group: the linker keeps one group per name across all objects and
/// discards the sections of every other group with that name.
// zig: reference/Builder.zig:3935 Comdat (Roc addition)
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Comdat {
    pub name: StrtabString,
    pub selection_kind: ComdatSelectionKind,
}

crate::zig_enum! {
    /// `Comdat.SelectionKind`.
    // zig: reference/Builder.zig:3939 Comdat.SelectionKind (Roc addition)
    pub enum ComdatSelectionKind: u8, bits = 3 {
        Any = 1 => "any",
        Exactmatch = 2 => "exactmatch",
        Largest = 3 => "largest",
        Nodeduplicate = 4 => "nodeduplicate",
        Samesize = 5 => "samesize",
    }
}

/// `Comdat.Index`: an index into `Builder.comdats`.
// zig: reference/Builder.zig:3947 Comdat.Index (Roc addition)
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(transparent)]
pub struct ComdatIndex(pub u32);

impl ComdatIndex {
    pub const NONE: ComdatIndex = ComdatIndex(u32::MAX);

    // zig: reference/Builder.zig:3951 ptrConst (Roc addition)
    pub fn ptr_const(self, builder: &Builder) -> &Comdat {
        &builder.comdats[self.0 as usize]
    }
}

impl Builder {
    // zig: Builder.zig:10340 addGlobal
    pub fn add_global(&mut self, name: StrtabString, global: Global) -> GlobalIndex {
        assert!(!name.is_anon());
        self.ensure_unused_type_capacity::<NoExtra>(1, 0);
        self.ensure_unused_global_capacity(name);
        self.add_global_assume_capacity(name, global)
    }

    /// The `strtabStringFmtAssumeCapacity("{s}.{d}", ...)` call appends the
    /// name's raw bytes, so non-UTF-8 names stay byte-exact.
    // zig: Builder.zig:10347 addGlobalAssumeCapacity
    pub fn add_global_assume_capacity(
        &mut self,
        name: StrtabString,
        global: Global,
    ) -> GlobalIndex {
        let _ = self.ptr_type_assume_capacity(global.addr_space);
        let mut id = name;
        if name == StrtabString::EMPTY {
            id = self.next_unnamed_global;
            assert!(id != self.next_replaced_global);
            self.next_unnamed_global = StrtabString(id.0 + 1);
        }
        loop {
            if let indexmap::map::Entry::Vacant(global_gop) = self.globals.entry(id) {
                let global_index = GlobalIndex(u32::try_from(global_gop.index()).unwrap());
                global_gop.insert(global);
                global_index.update_dso_local(self);
                return global_index;
            }

            let unique_gop = self.next_unique_global_id.entry(name).or_insert(2);
            let unique_id = *unique_gop;
            *unique_gop += 1;
            let name_bytes = name.slice(self).unwrap().to_vec();
            self.strtab_string_bytes.extend_from_slice(&name_bytes);
            self.strtab_string_bytes
                .extend_from_slice(format!(".{unique_id}").as_bytes());
            id = self.trailing_strtab_string_assume_capacity();
        }
    }

    // zig: Builder.zig:10371 getGlobal
    pub fn get_global(&self, name: StrtabString) -> Option<GlobalIndex> {
        Some(GlobalIndex(
            u32::try_from(self.globals.get_index_of(&name)?).unwrap(),
        ))
    }

    // zig: Builder.zig:10375 addAlias
    pub fn add_alias(
        &mut self,
        name: StrtabString,
        ty: Type,
        addr_space: AddrSpace,
        aliasee: Constant,
    ) -> AliasIndex {
        assert!(!name.is_anon());
        self.ensure_unused_type_capacity::<NoExtra>(1, 0);
        self.ensure_unused_global_capacity(name);
        self.aliases.reserve(1);
        self.add_alias_assume_capacity(name, ty, addr_space, aliasee)
    }

    // zig: Builder.zig:10389 addAliasAssumeCapacity
    pub fn add_alias_assume_capacity(
        &mut self,
        name: StrtabString,
        ty: Type,
        addr_space: AddrSpace,
        aliasee: Constant,
    ) -> AliasIndex {
        let alias_index = AliasIndex(u32::try_from(self.aliases.len()).unwrap());
        let global = self.add_global_assume_capacity(
            name,
            Global {
                linkage: Linkage::External,
                preemption: Preemption::DsoPreemptable,
                visibility: Visibility::Default,
                dll_storage_class: DllStorageClass::Default,
                unnamed_addr: UnnamedAddr::Default,
                addr_space,
                externally_initialized: ExternallyInitialized::Default,
                type_: ty,
                partition: String::NONE,
                dbg: MetadataOptional::NONE,
                kind: GlobalKind::Alias(alias_index),
            },
        );
        self.aliases.push(Alias {
            global,
            thread_local: ThreadLocal::Default,
            aliasee,
        });
        alias_index
    }

    // zig: Builder.zig:10405 addVariable
    pub fn add_variable(
        &mut self,
        name: StrtabString,
        ty: Type,
        addr_space: AddrSpace,
    ) -> VariableIndex {
        assert!(!name.is_anon());
        self.ensure_unused_type_capacity::<NoExtra>(1, 0);
        self.ensure_unused_global_capacity(name);
        self.variables.reserve(1);
        self.add_variable_assume_capacity(ty, name, addr_space)
    }

    // zig: Builder.zig:10418 addVariableAssumeCapacity
    pub fn add_variable_assume_capacity(
        &mut self,
        ty: Type,
        name: StrtabString,
        addr_space: AddrSpace,
    ) -> VariableIndex {
        let variable_index = VariableIndex(u32::try_from(self.variables.len()).unwrap());
        let global = self.add_global_assume_capacity(
            name,
            Global {
                linkage: Linkage::External,
                preemption: Preemption::DsoPreemptable,
                visibility: Visibility::Default,
                dll_storage_class: DllStorageClass::Default,
                unnamed_addr: UnnamedAddr::Default,
                addr_space,
                externally_initialized: ExternallyInitialized::Default,
                type_: ty,
                partition: String::NONE,
                dbg: MetadataOptional::NONE,
                kind: GlobalKind::Variable(variable_index),
            },
        );
        self.variables.push(Variable {
            global,
            thread_local: ThreadLocal::Default,
            mutability: Mutability::Global,
            init: Constant::NO_INIT,
            section: String::NONE,
            comdat: ComdatIndex::NONE,
            alignment: Alignment::DEFAULT,
        });
        variable_index
    }

    // zig: Builder.zig:10433 addFunction
    pub fn add_function(
        &mut self,
        ty: Type,
        name: StrtabString,
        addr_space: AddrSpace,
    ) -> FunctionIndex {
        assert!(!name.is_anon());
        self.ensure_unused_type_capacity::<NoExtra>(1, 0);
        self.ensure_unused_global_capacity(name);
        self.functions.reserve(1);
        self.add_function_assume_capacity(ty, name, addr_space)
    }

    // zig: Builder.zig:10446 addFunctionAssumeCapacity
    pub fn add_function_assume_capacity(
        &mut self,
        ty: Type,
        name: StrtabString,
        addr_space: AddrSpace,
    ) -> FunctionIndex {
        assert!(ty.is_function(self));
        let function_index = FunctionIndex(u32::try_from(self.functions.len()).unwrap());
        let global = self.add_global_assume_capacity(
            name,
            Global {
                linkage: Linkage::External,
                preemption: Preemption::DsoPreemptable,
                visibility: Visibility::Default,
                dll_storage_class: DllStorageClass::Default,
                unnamed_addr: UnnamedAddr::Default,
                addr_space,
                externally_initialized: ExternallyInitialized::Default,
                type_: ty,
                partition: String::NONE,
                dbg: MetadataOptional::NONE,
                kind: GlobalKind::Function(function_index),
            },
        );
        // Upstream leaves `strip` `undefined`; see `GlobalIndex::to_new_function`.
        self.functions.push(Function::new(global, true));
        function_index
    }

    /// Adds a COMDAT group to the module.
    // zig: reference/Builder.zig:11100 addComdat (Roc addition)
    pub fn add_comdat(
        &mut self,
        name: StrtabString,
        selection_kind: ComdatSelectionKind,
    ) -> ComdatIndex {
        assert!(!name.is_anon());
        let comdat_index = ComdatIndex(u32::try_from(self.comdats.len()).unwrap());
        self.comdats.push(Comdat {
            name,
            selection_kind,
        });
        comdat_index
    }

    // zig: Builder.zig:12025 ensureUnusedGlobalCapacity
    pub(crate) fn ensure_unused_global_capacity(&mut self, name: StrtabString) {
        self.strtab_string_map.ensure_unused_capacity(1);
        if let Some(id_len) = name.slice(self).map(|id| id.len()) {
            // `std.fmt.count("{d}", .{maxInt(u32)})`
            let count: usize = u32::MAX.to_string().len();
            self.strtab_string_bytes.reserve(id_len + count);
        }
        self.strtab_string_indices.reserve(1);
        self.globals.reserve(1);
        self.next_unique_global_id.reserve(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn display(f: impl fmt::Display) -> std::string::String {
        f.to_string()
    }

    #[test]
    fn alignment_byte_units() {
        assert_eq!(Alignment::from_byte_units(0), Alignment::DEFAULT);
        assert_eq!(Alignment::from_byte_units(1), Alignment(0));
        assert_eq!(Alignment::from_byte_units(8), Alignment(3));
        assert_eq!(Alignment::from_byte_units(1 << 32), Alignment(32));
        assert_eq!(Alignment(3).to_byte_units(), Some(8));
        assert_eq!(Alignment::DEFAULT.to_byte_units(), None);
        assert_eq!(Alignment::DEFAULT.to_llvm(), 0);
        assert_eq!(Alignment(3).to_llvm(), 4);
        assert_eq!(Alignment(3).forward(9), 16);
        assert_eq!(Alignment(3).forward(16), 16);
        assert!(Alignment(2).check(12));
        assert!(!Alignment(3).check(12));
        assert_eq!(Alignment(2).max(Alignment(5)), Alignment(5));
        assert_eq!(Alignment(2).order(Alignment(5)), std::cmp::Ordering::Less);
        assert_eq!(display(Alignment(4).fmt(b", ")), ", align 16");
        assert_eq!(display(Alignment::DEFAULT.fmt(b", ")), "");
    }

    #[test]
    #[should_panic]
    fn alignment_from_byte_units_rejects_non_powers_of_two() {
        let _ = Alignment::from_byte_units(12);
    }

    #[test]
    fn alignment_lazy() {
        assert_eq!(AlignmentLazy::wrap(Alignment(5)), AlignmentLazy(5));
        assert_eq!(AlignmentLazy::wrap(Alignment::DEFAULT), AlignmentLazy(63));
        assert_eq!(AlignmentLazy::from_fwd_ref_index(2), AlignmentLazy(65));
        assert_eq!(AlignmentLazy(65).to_fwd_ref_index(), 2);
    }

    #[test]
    fn linkage_values_and_names() {
        assert_eq!(Linkage::Private as u8, 9);
        assert_eq!(Linkage::External as u8, 0);
        assert_eq!(Linkage::from_raw(10), Linkage::WeakOdr);
        assert_eq!(Linkage::AvailableExternally.name(), "available_externally");
        assert_eq!(Linkage::BITS, 4);
        assert_eq!(display(Linkage::External), "");
        assert_eq!(display(Linkage::Internal), " internal");
        assert_eq!(
            display(Linkage::fmt_optional(Some(Linkage::External))),
            " external"
        );
        assert_eq!(display(Linkage::fmt_optional(None)), "");
    }

    #[test]
    fn call_conv_values_and_names() {
        assert_eq!(CallConv::DEFAULT, CallConv::CCC);
        assert_eq!(CallConv::GHCCC, CallConv(10));
        assert_eq!(CallConv::X86_STDCALLCC, CallConv(64));
        assert_eq!(CallConv::PTX_DEVICE, CallConv(72));
        assert_eq!(CallConv::AVR_BUILTINCC, CallConv(86));
        assert_eq!(CallConv::MSP430_BUILTINCC, CallConv(94));
        assert_eq!(CallConv::AARCH64_SVE_VECTOR_PCS, CallConv(98));
        assert_eq!(CallConv::AARCH64_SME_PRESERVEMOST_FROM_X2, CallConv(103));
        assert_eq!(CallConv::RISCV_VECTORCALLCC, CallConv(110));
        assert_eq!(CallConv::NAMED.len(), 53);
        assert_eq!(CallConv::BITS, 10);
        assert_eq!(display(CallConv::CCC), "");
        assert_eq!(display(CallConv::FASTCC), " fastcc");
        assert_eq!(display(CallConv::HHVM_CCC), " hhvm_ccc");
        assert_eq!(display(CallConv(1)), " cc1");
    }

    #[test]
    fn enum_widths_and_formatting() {
        assert_eq!(Preemption::BITS, 2);
        assert_eq!(Visibility::BITS, 2);
        assert_eq!(DllStorageClass::BITS, 2);
        assert_eq!(ThreadLocal::BITS, 3);
        assert_eq!(UnnamedAddr::BITS, 2);
        assert_eq!(ExternallyInitialized::BITS, 1);
        assert_eq!(Mutability::BITS, 1);
        assert_eq!(<AddrSpace as crate::packed::PackedField>::BITS, 24);
        assert_eq!(<Alignment as crate::packed::PackedField>::BITS, 6);
        assert_eq!(display(Preemption::DsoLocal), " dso_local");
        assert_eq!(display(Preemption::ImplicitDsoLocal), "");
        assert_eq!(display(Visibility::Hidden), " hidden");
        assert_eq!(display(DllStorageClass::Dllexport), " dllexport");
        assert_eq!(
            display(UnnamedAddr::LocalUnnamedAddr),
            " local_unnamed_addr"
        );
        assert_eq!(
            display(ExternallyInitialized::ExternallyInitialized),
            " externally_initialized"
        );
        assert_eq!(display(ThreadLocal::Default), "");
        assert_eq!(
            display(ThreadLocal::Generaldynamic.fmt(b" ")),
            " thread_local"
        );
        assert_eq!(
            display(ThreadLocal::Initialexec.fmt(b" ")),
            " thread_local(initialexec)"
        );
        assert_eq!(display(AddrSpace::DEFAULT), "");
        assert_eq!(display(AddrSpace(4).fmt(b" ")), " addrspace(4)");
        assert_eq!(AddrSpaceAmdgpu::CONSTANT, AddrSpace(4));
        assert_eq!(AddrSpaceX8664::GS, AddrSpace(256));
        assert_eq!(
            Visibility::from_symbol_visibility(SymbolVisibility::Protected),
            Visibility::Protected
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

    fn builder() -> Builder {
        let target = Target::x86_64_linux_gnu();
        Builder::init(Options {
            strip: true,
            name: b"",
            ..Options::new(&target)
        })
    }

    fn global(linkage: Linkage, preemption: Preemption, visibility: Visibility) -> Global {
        Global {
            linkage,
            preemption,
            visibility,
            dll_storage_class: DllStorageClass::Default,
            unnamed_addr: UnnamedAddr::Default,
            addr_space: AddrSpace::DEFAULT,
            externally_initialized: ExternallyInitialized::Default,
            type_: Type::I32,
            partition: String::NONE,
            dbg: MetadataOptional::NONE,
            kind: GlobalKind::Variable(VariableIndex(0)),
        }
    }

    fn global_name(out: &mut std::string::String, b: &Builder, g: GlobalIndex) {
        let name = g.name(b);
        match name.slice(b) {
            Some(s) => write!(out, "\"{}\"", std::str::from_utf8(s).unwrap()).unwrap(),
            None => write!(out, "anon{}", name.0).unwrap(),
        }
    }

    /// gleamx fix: `takeName` leaves the donor unnamed, and taking the name of
    /// an unnamed global leaves the receiver unnamed. Unnamed ids stay dense.
    /// Mirrors the test in `oracle/reference/gleamx_test.zig`.
    #[test]
    fn take_name_leaves_donor_unnamed() {
        let mut b = builder();
        let b = &mut b;
        let names = |b: &Builder, globals: &[VariableIndex]| {
            let mut out = std::string::String::new();
            for &v in globals {
                global_name(&mut out, b, v.ptr_const(b).global);
                out.push(' ');
            }
            out
        };
        let a_name = b.strtab_string(b"a");
        let a = b.add_variable(a_name, Type::I32, AddrSpace::DEFAULT);
        let anon = b.add_variable(StrtabString::EMPTY, Type::I32, AddrSpace::DEFAULT);
        let taker_name = b.strtab_string(b"taker");
        let taker = b.add_variable(taker_name, Type::I32, AddrSpace::DEFAULT);
        let all = [a, anon, taker];
        assert_eq!(names(b, &all), "\"a\" anon0 \"taker\" ");

        // A named donor: the donor gets the next id, the receiver its name.
        let a_global = a.ptr_const(b).global;
        taker.ptr_const(b).global.take_name(a_global, b);
        assert_eq!(names(b, &all), "anon1 anon0 \"a\" ");

        // An unnamed donor: both end up unnamed; the donor keeps its id.
        let anon_global = anon.ptr_const(b).global;
        taker.ptr_const(b).global.take_name(anon_global, b);
        assert_eq!(names(b, &all), "anon1 anon0 anon2 ");

        // An unnamed receiver: its id is released and the last id moves into it.
        let x_name = b.strtab_string(b"x");
        let x = b.add_variable(x_name, Type::I32, AddrSpace::DEFAULT);
        let x_global = x.ptr_const(b).global;
        anon.ptr_const(b).global.take_name(x_global, b);
        assert_eq!(names(b, &[a, anon, taker, x]), "anon1 \"x\" anon2 anon0 ");
        assert_eq!(b.next_unnamed_global, StrtabString(3));
    }

    /// gleamx fix: `print` numbers unnamed globals in print order without
    /// changing the ids `addGlobal` assigned. Mirrors the test in
    /// `oracle/reference/gleamx_test.zig`.
    #[test]
    fn print_numbers_unnamed_globals_in_print_order() {
        let mut b = builder();
        let b = &mut b;
        let ty = b.fn_type(Type::VOID, &[], TypeFunctionKind::Normal);
        let f = b.add_function(ty, StrtabString::EMPTY, AddrSpace::DEFAULT);
        let late = b.add_variable(StrtabString::EMPTY, Type::I32, AddrSpace::DEFAULT);
        let named_name = b.strtab_string(b"named");
        let named = b.add_variable(named_name, Type::PTR, AddrSpace::DEFAULT);
        let init = f.to_const(b);
        named.set_initializer(init, b);
        let late_global = late.ptr_const(b).global;
        assert_eq!(late_global.name(b), StrtabString(1));

        let mut text = std::string::String::new();
        b.print(&mut text).unwrap();
        // The variable prints first, so it is `@0` and the function `@1`.
        assert!(text.contains("@0 = external global i32\n"), "{text}");
        assert!(text.contains("@named = global ptr @1\n"), "{text}");
        assert!(text.contains("declare void @1()"), "{text}");
        // The ids `addGlobal` assigned are unchanged, and the numbering is gone.
        assert_eq!(late_global.name(b), StrtabString(1));
        assert!(b.print_global_slots.is_empty());
    }

    /// The probe's `globals` section: name uniquification, anonymous names,
    /// `updateDsoLocal` on insertion, `toNewFunction` and replacement.
    #[test]
    fn add_global_names_and_replacement() {
        let mut b = builder();
        let b = &mut b;
        let mut out = std::string::String::new();
        let foo = b.strtab_string(b"foo");
        let v0 = b.add_variable(foo, Type::I32, AddrSpace::DEFAULT);
        let v1 = b.add_variable(foo, Type::I32, AddrSpace::DEFAULT);
        let v2 = b.add_variable(foo, Type::I32, AddrSpace::DEFAULT);
        let foo_2 = b.strtab_string(b"foo.2");
        let v3 = b.add_variable(foo_2, Type::I32, AddrSpace::DEFAULT);
        let v4 = b.add_variable(StrtabString::EMPTY, Type::I8, AddrSpace::DEFAULT);
        let v5 = b.add_variable(StrtabString::EMPTY, Type::I8, AddrSpace(5));
        let fty = b.fn_type(Type::VOID, &[], TypeFunctionKind::Normal);
        let f = b.strtab_string(b"f");
        let f0 = b.add_function(fty, f, AddrSpace::DEFAULT);
        let f1 = b.add_function(fty, f, AddrSpace::DEFAULT);
        let name = b.strtab_string(b"internal");
        let g_internal = b.add_global(
            name,
            global(
                Linkage::Internal,
                Preemption::DsoPreemptable,
                Visibility::Hidden,
            ),
        );
        let name = b.strtab_string(b"hidden");
        let g_hidden = b.add_global(
            name,
            global(
                Linkage::External,
                Preemption::DsoPreemptable,
                Visibility::Hidden,
            ),
        );
        let name = b.strtab_string(b"weak");
        let g_weak = b.add_global(
            name,
            global(
                Linkage::ExternWeak,
                Preemption::ImplicitDsoLocal,
                Visibility::Default,
            ),
        );
        for (i, v) in [v0, v1, v2, v3, v4, v5].into_iter().enumerate() {
            let g = v.ptr_const(b).global;
            write!(out, "var{i} global={} name=", g.0).unwrap();
            global_name(&mut out, b, g);
            let p = g.ptr_const(b);
            writeln!(
                out,
                " addr_space={} preemption={}",
                p.addr_space.0,
                p.preemption.name()
            )
            .unwrap();
        }
        for (i, f) in [f0, f1].into_iter().enumerate() {
            let g = f.ptr_const(b).global;
            write!(out, "fn{i} index={} global={} name=", f.0, g.0).unwrap();
            global_name(&mut out, b, g);
            out.push('\n');
        }
        for g in [g_internal, g_hidden, g_weak] {
            write!(out, "global {} name=", g.0).unwrap();
            global_name(&mut out, b, g);
            let p = g.ptr_const(b);
            writeln!(
                out,
                " preemption={} visibility={}",
                p.preemption.name(),
                p.visibility.name()
            )
            .unwrap();
        }
        writeln!(
            out,
            "types {} next_unnamed_global={}",
            b.type_items.len(),
            b.next_unnamed_global.0
        )
        .unwrap();
        let v5_global = v5.ptr_const(b).global;
        let ptr5 = b.ptr_type(AddrSpace(5));
        writeln!(out, "type ptr5 {}", ptr5.0).unwrap();
        let v5_type = v5_global.to_const().type_of(b);
        writeln!(out, "v5 const type {}", v5_type.0).unwrap();
        let v4_global = v4.ptr_const(b).global;
        let nf = v4_global.to_new_function(b);
        let kind = match v4_global.ptr_const(b).kind {
            GlobalKind::Alias(_) => "alias",
            GlobalKind::Variable(_) => "variable",
            GlobalKind::Function(_) => "function",
            GlobalKind::Replaced(_) => "replaced",
        };
        writeln!(
            out,
            "toNewFunction index={} functions={} kind={kind} fn.global={}",
            nf.0,
            b.functions.len(),
            nf.ptr_const(b).global.0
        )
        .unwrap();
        let v1_global = v1.ptr_const(b).global;
        let v0_global = v0.ptr_const(b).global;
        v1_global.replace(v0_global, b);
        writeln!(
            out,
            "after replace v1 name={} unwrap={}",
            b.globals.get_index(v1_global.0 as usize).unwrap().0.0,
            v1_global.unwrap(b).0
        )
        .unwrap();
        let v6 = b.add_variable(foo, Type::I32, AddrSpace::DEFAULT);
        write!(out, "var6 global={} name=", v6.ptr_const(b).global.0).unwrap();
        global_name(&mut out, b, v6.ptr_const(b).global);
        out.push('\n');
        let v7 = b.add_variable(StrtabString::EMPTY, Type::I8, AddrSpace::DEFAULT);
        write!(out, "var7 global={} name=", v7.ptr_const(b).global.0).unwrap();
        global_name(&mut out, b, v7.ptr_const(b).global);
        out.push('\n');
        writeln!(out, "globals {}", b.globals.len()).unwrap();
        assert_eq!(out, probe_section("globals"));

        assert_eq!(b.next_unique_global_id.get(&foo), Some(&5));
        assert_eq!(b.next_unique_global_id.get(&foo_2), Some(&3));
        assert_eq!(b.next_unique_global_id.get(&f), Some(&3));
    }

    #[test]
    fn to_new_function_replaces_the_global_kind() {
        let mut b = builder();
        let name = b.strtab_string(b"a");
        let alias = b.add_alias(name, Type::PTR, AddrSpace::DEFAULT, Constant::NO_INIT);
        let g = alias.ptr_const(&b).global;
        let function = g.to_new_function(&mut b);
        assert_eq!(function, FunctionIndex(0));
        assert_eq!(b.functions.len(), 1);
        assert_eq!(g.ptr_const(&b).kind, GlobalKind::Function(function));
        let new_function = &b.functions[0];
        assert_eq!(new_function.global, g);
        assert_eq!(new_function.call_conv, CallConv::DEFAULT);
        assert_eq!(new_function.attributes, FunctionAttributes::NONE);
        assert!(new_function.blocks.is_empty());
        // The alias entry stays behind, still pointing at the global.
        assert_eq!(b.aliases.len(), 1);
        assert_eq!(g.name(&b), name);
    }

    #[test]
    fn add_global_keeps_non_utf8_names_exact() {
        let mut b = builder();
        let name = b.strtab_string(b"\xff");
        let first = b.add_variable(name, Type::I8, AddrSpace::DEFAULT);
        let second = b.add_variable(name, Type::I8, AddrSpace::DEFAULT);
        let second_name = second.ptr_const(&b).global.name(&b);
        assert_eq!(second_name.slice(&b), Some(&b"\xff.2"[..]));
        assert_ne!(first.ptr_const(&b).global, second.ptr_const(&b).global);
    }

    #[test]
    #[should_panic]
    fn add_function_requires_a_function_type() {
        let mut b = builder();
        let name = b.strtab_string(b"f");
        let _ = b.add_function(Type::I32, name, AddrSpace::DEFAULT);
    }

    #[test]
    #[should_panic]
    fn add_global_asserts_the_unnamed_id_is_not_a_replaced_name() {
        let mut b = builder();
        b.next_replaced_global = b.next_unnamed_global;
        let _ = b.add_variable(StrtabString::EMPTY, Type::I8, AddrSpace::DEFAULT);
    }
}
