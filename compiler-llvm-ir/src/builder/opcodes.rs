//! Instruction opcodes, predicates, orderings and fast-math flags (Builder.zig 937-998, 8306-8468).
//!
//! Ported from the Zig compiler's `lib/std/zig/llvm/Builder.zig` (Zig 0.17.1),
//! https://codeberg.org/ziglang/zig, MIT licensed. See `UPSTREAM.md`.

use super::*;

crate::zig_enum! {
    /// `BinaryOpcode`.
    pub enum BinaryOpcode: u8, bits = 4 {
        Add = 0 => "add",
        Sub = 1 => "sub",
        Mul = 2 => "mul",
        Udiv = 3 => "udiv",
        Sdiv = 4 => "sdiv",
        Urem = 5 => "urem",
        Srem = 6 => "srem",
        Shl = 7 => "shl",
        Lshr = 8 => "lshr",
        Ashr = 9 => "ashr",
        And = 10 => "and",
        Or = 11 => "or",
        Xor = 12 => "xor",
    }
}

crate::zig_enum! {
    /// `CastOpcode`.
    pub enum CastOpcode: u8, bits = 4 {
        Trunc = 0 => "trunc",
        Zext = 1 => "zext",
        Sext = 2 => "sext",
        Fptoui = 3 => "fptoui",
        Fptosi = 4 => "fptosi",
        Uitofp = 5 => "uitofp",
        Sitofp = 6 => "sitofp",
        Fptrunc = 7 => "fptrunc",
        Fpext = 8 => "fpext",
        Ptrtoint = 9 => "ptrtoint",
        Inttoptr = 10 => "inttoptr",
        Bitcast = 11 => "bitcast",
        Addrspacecast = 12 => "addrspacecast",
    }
}

crate::zig_enum! {
    /// `CmpPredicate`.
    pub enum CmpPredicate: u8, bits = 6 {
        FcmpFalse = 0 => "fcmp_false",
        FcmpOeq = 1 => "fcmp_oeq",
        FcmpOgt = 2 => "fcmp_ogt",
        FcmpOge = 3 => "fcmp_oge",
        FcmpOlt = 4 => "fcmp_olt",
        FcmpOle = 5 => "fcmp_ole",
        FcmpOne = 6 => "fcmp_one",
        FcmpOrd = 7 => "fcmp_ord",
        FcmpUno = 8 => "fcmp_uno",
        FcmpUeq = 9 => "fcmp_ueq",
        FcmpUgt = 10 => "fcmp_ugt",
        FcmpUge = 11 => "fcmp_uge",
        FcmpUlt = 12 => "fcmp_ult",
        FcmpUle = 13 => "fcmp_ule",
        FcmpUne = 14 => "fcmp_une",
        FcmpTrue = 15 => "fcmp_true",
        IcmpEq = 32 => "icmp_eq",
        IcmpNe = 33 => "icmp_ne",
        IcmpUgt = 34 => "icmp_ugt",
        IcmpUge = 35 => "icmp_uge",
        IcmpUlt = 36 => "icmp_ult",
        IcmpUle = 37 => "icmp_ule",
        IcmpSgt = 38 => "icmp_sgt",
        IcmpSge = 39 => "icmp_sge",
        IcmpSlt = 40 => "icmp_slt",
        IcmpSle = 41 => "icmp_sle",
    }
}

crate::zig_enum! {
    /// `FloatCondition`.
    pub enum FloatCondition: u8, bits = 4 {
        // gleamx fix: upstream had no condition for `fcmp false` and `fcmp true`
        // (predicates 0 and 15), so `fcmp` could not produce those tags.
        False = 0 => "false",
        Oeq = 1 => "oeq",
        Ogt = 2 => "ogt",
        Oge = 3 => "oge",
        Olt = 4 => "olt",
        Ole = 5 => "ole",
        One = 6 => "one",
        Ord = 7 => "ord",
        Uno = 8 => "uno",
        Ueq = 9 => "ueq",
        Ugt = 10 => "ugt",
        Uge = 11 => "uge",
        Ult = 12 => "ult",
        Ule = 13 => "ule",
        Une = 14 => "une",
        // gleamx fix: see `False`.
        True = 15 => "true",
    }
}

crate::zig_enum! {
    /// `IntegerCondition`.
    pub enum IntegerCondition: u8, bits = 6 {
        Eq = 32 => "eq",
        Ne = 33 => "ne",
        Ugt = 34 => "ugt",
        Uge = 35 => "uge",
        Ult = 36 => "ult",
        Ule = 37 => "ule",
        Sgt = 38 => "sgt",
        Sge = 39 => "sge",
        Slt = 40 => "slt",
        Sle = 41 => "sle",
    }
}

/// Writes `prefix` then `text` (Zig's `w.writeVecAll(&.{ prefix, text })`).
fn write_prefixed<W: std::fmt::Write + ?Sized>(
    w: &mut W,
    prefix: &[u8],
    text: &str,
) -> std::fmt::Result {
    w.write_str(std::str::from_utf8(prefix).map_err(|_| std::fmt::Error)?)?;
    w.write_str(text)
}

crate::zig_enum! {
    /// `MemoryAccessKind`.
    pub enum MemoryAccessKind: u8, bits = 1 {
        Normal = 0 => "normal",
        Volatile = 1 => "volatile",
    }
}

impl MemoryAccessKind {
    // zig: Builder.zig:8340 format
    pub fn format<W: std::fmt::Write + ?Sized>(self, w: &mut W) -> std::fmt::Result {
        MemoryAccessKindPrefixed::format(
            MemoryAccessKindPrefixed {
                memory_access_kind: self,
                prefix: b"",
            },
            w,
        )
    }

    // zig: Builder.zig:8359 fmt
    pub fn fmt(self, prefix: &[u8]) -> MemoryAccessKindPrefixed<'_> {
        MemoryAccessKindPrefixed {
            memory_access_kind: self,
            prefix,
        }
    }
}

impl std::fmt::Display for MemoryAccessKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        MemoryAccessKind::format(*self, f)
    }
}

/// `MemoryAccessKind.Prefixed`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct MemoryAccessKindPrefixed<'a> {
    pub memory_access_kind: MemoryAccessKind,
    pub prefix: &'a [u8],
}

impl MemoryAccessKindPrefixed<'_> {
    // zig: Builder.zig:8348 format
    pub fn format<W: std::fmt::Write + ?Sized>(p: Self, w: &mut W) -> std::fmt::Result {
        match p.memory_access_kind {
            MemoryAccessKind::Normal => Ok(()),
            MemoryAccessKind::Volatile => write_prefixed(w, p.prefix, "volatile"),
        }
    }
}

impl std::fmt::Display for MemoryAccessKindPrefixed<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        MemoryAccessKindPrefixed::format(*self, f)
    }
}

crate::zig_enum! {
    /// `SyncScope`.
    pub enum SyncScope: u8, bits = 1 {
        Singlethread = 0 => "singlethread",
        System = 1 => "system",
    }
}

impl SyncScope {
    // zig: Builder.zig:8368 format
    pub fn format<W: std::fmt::Write + ?Sized>(self, w: &mut W) -> std::fmt::Result {
        SyncScopePrefixed::format(
            SyncScopePrefixed {
                sync_scope: self,
                prefix: b"",
            },
            w,
        )
    }

    // zig: Builder.zig:8387 fmt
    pub fn fmt(self, prefix: &[u8]) -> SyncScopePrefixed<'_> {
        SyncScopePrefixed {
            sync_scope: self,
            prefix,
        }
    }
}

impl std::fmt::Display for SyncScope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        SyncScope::format(*self, f)
    }
}

/// `SyncScope.Prefixed`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SyncScopePrefixed<'a> {
    pub sync_scope: SyncScope,
    pub prefix: &'a [u8],
}

impl SyncScopePrefixed<'_> {
    // zig: Builder.zig:8376 format
    pub fn format<W: std::fmt::Write + ?Sized>(p: Self, w: &mut W) -> std::fmt::Result {
        match p.sync_scope {
            SyncScope::System => Ok(()),
            SyncScope::Singlethread => write_prefixed(w, p.prefix, "syncscope(\"singlethread\")"),
        }
    }
}

impl std::fmt::Display for SyncScopePrefixed<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        SyncScopePrefixed::format(*self, f)
    }
}

crate::zig_enum! {
    /// `AtomicOrdering`.
    pub enum AtomicOrdering: u8, bits = 3 {
        None = 0 => "none",
        Unordered = 1 => "unordered",
        Monotonic = 2 => "monotonic",
        Acquire = 3 => "acquire",
        Release = 4 => "release",
        AcqRel = 5 => "acq_rel",
        SeqCst = 6 => "seq_cst",
    }
}

crate::impl_extra_word_enum!(AtomicOrdering);

impl AtomicOrdering {
    // zig: Builder.zig:8401 format
    pub fn format<W: std::fmt::Write + ?Sized>(self, w: &mut W) -> std::fmt::Result {
        AtomicOrderingPrefixed::format(
            AtomicOrderingPrefixed {
                atomic_ordering: self,
                prefix: b"",
            },
            w,
        )
    }

    // zig: Builder.zig:8420 fmt
    pub fn fmt(self, prefix: &[u8]) -> AtomicOrderingPrefixed<'_> {
        AtomicOrderingPrefixed {
            atomic_ordering: self,
            prefix,
        }
    }
}

impl std::fmt::Display for AtomicOrdering {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        AtomicOrdering::format(*self, f)
    }
}

/// `AtomicOrdering.Prefixed`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AtomicOrderingPrefixed<'a> {
    pub atomic_ordering: AtomicOrdering,
    pub prefix: &'a [u8],
}

impl AtomicOrderingPrefixed<'_> {
    // zig: Builder.zig:8409 format
    pub fn format<W: std::fmt::Write + ?Sized>(p: Self, w: &mut W) -> std::fmt::Result {
        match p.atomic_ordering {
            AtomicOrdering::None => Ok(()),
            _ => write_prefixed(w, p.prefix, p.atomic_ordering.name()),
        }
    }
}

impl std::fmt::Display for AtomicOrderingPrefixed<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        AtomicOrderingPrefixed::format(*self, f)
    }
}

crate::packed_struct! {
    /// `MemoryAccessInfo`.
    pub struct MemoryAccessInfo: u32 {
        /// Zig default: `.normal`.
        pub access_kind: MemoryAccessKind,
        /// Zig default: `.none`.
        pub atomic_rmw_operation: FunctionInstructionAtomicRmwOperation,
        pub sync_scope: SyncScope,
        pub success_ordering: AtomicOrdering,
        /// Zig default: `.none`.
        pub failure_ordering: AtomicOrdering,
        /// Zig default: `.default`.
        pub alignment: Alignment,
        /// Zig `_: u13 = undefined`.
        pub unused: u16 => 13,
    }
}

crate::impl_extra_word_packed!(MemoryAccessInfo);

crate::packed_struct! {
    /// `FastMath`. Every field defaults to `false` in Zig.
    pub struct FastMath: u8 {
        /// Legacy
        pub unsafe_algebra: bool,
        pub nnan: bool,
        pub ninf: bool,
        pub nsz: bool,
        pub arcp: bool,
        pub contract: bool,
        pub afn: bool,
        pub reassoc: bool,
    }
}

impl FastMath {
    /// The all-`false` value (Zig's `.{}`).
    pub const NONE: FastMath = FastMath {
        unsafe_algebra: false,
        nnan: false,
        ninf: false,
        nsz: false,
        arcp: false,
        contract: false,
        afn: false,
        reassoc: false,
    };

    pub const FAST: FastMath = FastMath {
        unsafe_algebra: false,
        nnan: true,
        ninf: true,
        nsz: true,
        arcp: true,
        contract: true,
        afn: true,
        reassoc: true,
    };
}

crate::zig_enum! {
    /// `FastMathKind`.
    pub enum FastMathKind: u8, bits = 1 {
        Normal = 0 => "normal",
        Fast = 1 => "fast",
    }
}

impl FastMathKind {
    // zig: Builder.zig:8460 toCallKind
    pub fn to_call_kind(self) -> FunctionInstructionCallKind {
        match self {
            FastMathKind::Normal => FunctionInstructionCallKind::Normal,
            FastMathKind::Fast => FunctionInstructionCallKind::Fast,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_access_info_layout() {
        let info = MemoryAccessInfo {
            access_kind: MemoryAccessKind::Volatile,
            atomic_rmw_operation: FunctionInstructionAtomicRmwOperation::from_raw(3),
            sync_scope: SyncScope::System,
            success_ordering: AtomicOrdering::Acquire,
            failure_ordering: AtomicOrdering::SeqCst,
            alignment: Alignment(0x2a),
            unused: 0x1001,
        };
        assert_eq!(MemoryAccessInfo::BITS, 32);
        assert_eq!(
            info.to_bits(),
            1 | 3 << 1 | 1 << 6 | 3 << 7 | 6 << 10 | 0x2a << 13 | 0x1001 << 19
        );
        assert_eq!(MemoryAccessInfo::from_bits(info.to_bits()), info);
    }

    #[test]
    fn fast_math_layout() {
        assert_eq!(FastMath::BITS, 8);
        assert_eq!(FastMath::FAST.to_bits(), 0b1111_1110);
        assert_eq!(FastMath::NONE.to_bits(), 0);
        let flags = FastMath {
            unsafe_algebra: true,
            nsz: true,
            ..FastMath::NONE
        };
        assert_eq!(flags.to_bits(), 0b1001);
        assert_eq!(FastMath::from_bits(0b1001), flags);
    }

    #[test]
    fn prefixed_formatting() {
        assert_eq!(MemoryAccessKind::Normal.fmt(b" ").to_string(), "");
        assert_eq!(
            MemoryAccessKind::Volatile.fmt(b" ").to_string(),
            " volatile"
        );
        assert_eq!(SyncScope::System.fmt(b" ").to_string(), "");
        assert_eq!(
            SyncScope::Singlethread.to_string(),
            "syncscope(\"singlethread\")"
        );
        assert_eq!(AtomicOrdering::None.fmt(b" ").to_string(), "");
        assert_eq!(AtomicOrdering::AcqRel.fmt(b" ").to_string(), " acq_rel");
        assert_eq!(AtomicOrdering::SeqCst.to_string(), "seq_cst");
    }

    #[test]
    fn opcode_values() {
        assert_eq!(BinaryOpcode::Xor as u8, 12);
        assert_eq!(CastOpcode::Addrspacecast as u8, 12);
        assert_eq!(CmpPredicate::IcmpSle as u8, 41);
        assert_eq!(FloatCondition::from_raw(14), FloatCondition::Une);
        // gleamx fix: predicates 0 and 15.
        assert_eq!(FloatCondition::from_raw(0), FloatCondition::False);
        assert_eq!(FloatCondition::from_raw(15), FloatCondition::True);
        assert_eq!(FloatCondition::True.name(), "true");
        assert_eq!(IntegerCondition::Eq as u8, 32);
        assert_eq!(
            FastMathKind::Fast.to_call_kind(),
            FunctionInstructionCallKind::Fast
        );
    }
}
