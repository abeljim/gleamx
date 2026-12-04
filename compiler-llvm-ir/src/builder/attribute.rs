//! Attributes: `Attribute`, `Attributes`, `FunctionAttributes` (Builder.zig 1843-2822, 10307-10340, 12380-12404).
//!
//! Ported from the Zig compiler's `lib/std/zig/llvm/Builder.zig` (Zig 0.17.1),
//! https://codeberg.org/ziglang/zig, MIT licensed. See `UPSTREAM.md`.

use super::*;

use crate::intern::IndexMap;

/// `Attribute = union(Kind)`: an LLVM attribute with its payload.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Attribute {
    // Parameter Attributes
    Zeroext,
    Signext,
    Noext,
    Inreg,
    Byval(Type),
    Byref(Type),
    Preallocated(Type),
    Inalloca(Type),
    Sret(Type),
    Elementtype(Type),
    Align(AlignmentLazy),
    Noalias,
    Nocapture,
    Captures(AttributeCaptures),
    Nofree,
    Nest,
    Returned,
    Nonnull,
    Dereferenceable(u32),
    DereferenceableOrNull(u32),
    Swiftself,
    Swiftasync,
    Swifterror,
    Immarg,
    Noundef,
    Nofpclass(AttributeFpClass),
    Alignstack(AlignmentLazy),
    Allocalign,
    Allocptr,
    Readnone,
    Readonly,
    Writeonly,
    Writable,
    /// gleamx fix: interned ranges (`Builder::initializes_ranges`) instead of
    /// a slice, so the attribute can be read back from its storage.
    Initializes(AttributeInitializes),
    DeadOnUnwind,
    /// gleamx fix: must be `None`; LLVM 22's dead_on_return takes no
    /// argument.
    DeadOnReturn(Option<u32>),
    /// gleamx fix: the bounds [lower, upper): integer constants of the
    /// argument's or result's (scalar) integer type.
    Range([Constant; 2]),

    // Function Attributes
    //alignstack: Alignment.Lazy,
    Allockind(AttributeAllocKind),
    Allocsize(AttributeAllocSize),
    Alwaysinline,
    Builtin,
    Cold,
    Convergent,
    DisableSanitizerInstrumentation,
    FnRetThunkExtern,
    Hot,
    Inlinehint,
    Jumptable,
    Memory(AttributeMemory),
    Minsize,
    Naked,
    Nobuiltin,
    Nocallback,
    Nodivergencesource,
    Noduplicate,
    //nofree,
    Noimplicitfloat,
    Noinline,
    Nomerge,
    Nonlazybind,
    Noprofile,
    Skipprofile,
    Noredzone,
    Noreturn,
    Norecurse,
    Willreturn,
    Nosync,
    Nounwind,
    NosanitizeBounds,
    NosanitizeCoverage,
    NullPointerIsValid,
    Optdebug,
    Optforfuzzing,
    Optnone,
    Optsize,
    //preallocated: Type,
    ReturnsTwice,
    Safestack,
    SanitizeAddress,
    SanitizeMemory,
    SanitizeThread,
    SanitizeHwaddress,
    SanitizeMemtag,
    SanitizeRealtime,
    SanitizeRealtimeBlocking,
    SanitizeAllocToken,
    SpeculativeLoadHardening,
    Speculatable,
    Ssp,
    Sspstrong,
    Sspreq,
    Strictfp,
    DenormalFpenv,
    Uwtable(AttributeUwTable),
    NocfCheck,
    Shadowcallstack,
    Mustprogress,
    VscaleRange(AttributeVScaleRange),
    Nooutline,
    Nocreateundeforpoison,

    String(AttributeString),
    /// `none: noreturn`: never constructed.
    None(std::convert::Infallible),
}

impl Attribute {
    /// The union tag (`@as(Kind, self)`).
    pub(crate) fn union_tag(self) -> AttributeKind {
        match self {
            Attribute::Zeroext => AttributeKind::ZEROEXT,
            Attribute::Signext => AttributeKind::SIGNEXT,
            Attribute::Noext => AttributeKind::NOEXT,
            Attribute::Inreg => AttributeKind::INREG,
            Attribute::Byval(_) => AttributeKind::BYVAL,
            Attribute::Byref(_) => AttributeKind::BYREF,
            Attribute::Preallocated(_) => AttributeKind::PREALLOCATED,
            Attribute::Inalloca(_) => AttributeKind::INALLOCA,
            Attribute::Sret(_) => AttributeKind::SRET,
            Attribute::Elementtype(_) => AttributeKind::ELEMENTTYPE,
            Attribute::Align(_) => AttributeKind::ALIGN,
            Attribute::Noalias => AttributeKind::NOALIAS,
            Attribute::Nocapture => AttributeKind::NOCAPTURE,
            Attribute::Captures(_) => AttributeKind::CAPTURES,
            Attribute::Nofree => AttributeKind::NOFREE,
            Attribute::Nest => AttributeKind::NEST,
            Attribute::Returned => AttributeKind::RETURNED,
            Attribute::Nonnull => AttributeKind::NONNULL,
            Attribute::Dereferenceable(_) => AttributeKind::DEREFERENCEABLE,
            Attribute::DereferenceableOrNull(_) => AttributeKind::DEREFERENCEABLE_OR_NULL,
            Attribute::Swiftself => AttributeKind::SWIFTSELF,
            Attribute::Swiftasync => AttributeKind::SWIFTASYNC,
            Attribute::Swifterror => AttributeKind::SWIFTERROR,
            Attribute::Immarg => AttributeKind::IMMARG,
            Attribute::Noundef => AttributeKind::NOUNDEF,
            Attribute::Nofpclass(_) => AttributeKind::NOFPCLASS,
            Attribute::Alignstack(_) => AttributeKind::ALIGNSTACK,
            Attribute::Allocalign => AttributeKind::ALLOCALIGN,
            Attribute::Allocptr => AttributeKind::ALLOCPTR,
            Attribute::Readnone => AttributeKind::READNONE,
            Attribute::Readonly => AttributeKind::READONLY,
            Attribute::Writeonly => AttributeKind::WRITEONLY,
            Attribute::Writable => AttributeKind::WRITABLE,
            Attribute::Initializes(_) => AttributeKind::INITIALIZES,
            Attribute::DeadOnUnwind => AttributeKind::DEAD_ON_UNWIND,
            Attribute::DeadOnReturn(_) => AttributeKind::DEAD_ON_RETURN,
            Attribute::Range(_) => AttributeKind::RANGE,
            Attribute::Allockind(_) => AttributeKind::ALLOCKIND,
            Attribute::Allocsize(_) => AttributeKind::ALLOCSIZE,
            Attribute::Alwaysinline => AttributeKind::ALWAYSINLINE,
            Attribute::Builtin => AttributeKind::BUILTIN,
            Attribute::Cold => AttributeKind::COLD,
            Attribute::Convergent => AttributeKind::CONVERGENT,
            Attribute::DisableSanitizerInstrumentation => {
                AttributeKind::DISABLE_SANITIZER_INSTRUMENTATION
            }
            Attribute::FnRetThunkExtern => AttributeKind::FN_RET_THUNK_EXTERN,
            Attribute::Hot => AttributeKind::HOT,
            Attribute::Inlinehint => AttributeKind::INLINEHINT,
            Attribute::Jumptable => AttributeKind::JUMPTABLE,
            Attribute::Memory(_) => AttributeKind::MEMORY,
            Attribute::Minsize => AttributeKind::MINSIZE,
            Attribute::Naked => AttributeKind::NAKED,
            Attribute::Nobuiltin => AttributeKind::NOBUILTIN,
            Attribute::Nocallback => AttributeKind::NOCALLBACK,
            Attribute::Nodivergencesource => AttributeKind::NODIVERGENCESOURCE,
            Attribute::Noduplicate => AttributeKind::NODUPLICATE,
            Attribute::Noimplicitfloat => AttributeKind::NOIMPLICITFLOAT,
            Attribute::Noinline => AttributeKind::NOINLINE,
            Attribute::Nomerge => AttributeKind::NOMERGE,
            Attribute::Nonlazybind => AttributeKind::NONLAZYBIND,
            Attribute::Noprofile => AttributeKind::NOPROFILE,
            Attribute::Skipprofile => AttributeKind::SKIPPROFILE,
            Attribute::Noredzone => AttributeKind::NOREDZONE,
            Attribute::Noreturn => AttributeKind::NORETURN,
            Attribute::Norecurse => AttributeKind::NORECURSE,
            Attribute::Willreturn => AttributeKind::WILLRETURN,
            Attribute::Nosync => AttributeKind::NOSYNC,
            Attribute::Nounwind => AttributeKind::NOUNWIND,
            Attribute::NosanitizeBounds => AttributeKind::NOSANITIZE_BOUNDS,
            Attribute::NosanitizeCoverage => AttributeKind::NOSANITIZE_COVERAGE,
            Attribute::NullPointerIsValid => AttributeKind::NULL_POINTER_IS_VALID,
            Attribute::Optdebug => AttributeKind::OPTDEBUG,
            Attribute::Optforfuzzing => AttributeKind::OPTFORFUZZING,
            Attribute::Optnone => AttributeKind::OPTNONE,
            Attribute::Optsize => AttributeKind::OPTSIZE,
            Attribute::ReturnsTwice => AttributeKind::RETURNS_TWICE,
            Attribute::Safestack => AttributeKind::SAFESTACK,
            Attribute::SanitizeAddress => AttributeKind::SANITIZE_ADDRESS,
            Attribute::SanitizeMemory => AttributeKind::SANITIZE_MEMORY,
            Attribute::SanitizeThread => AttributeKind::SANITIZE_THREAD,
            Attribute::SanitizeHwaddress => AttributeKind::SANITIZE_HWADDRESS,
            Attribute::SanitizeMemtag => AttributeKind::SANITIZE_MEMTAG,
            Attribute::SanitizeRealtime => AttributeKind::SANITIZE_REALTIME,
            Attribute::SanitizeRealtimeBlocking => AttributeKind::SANITIZE_REALTIME_BLOCKING,
            Attribute::SanitizeAllocToken => AttributeKind::SANITIZE_ALLOC_TOKEN,
            Attribute::SpeculativeLoadHardening => AttributeKind::SPECULATIVE_LOAD_HARDENING,
            Attribute::Speculatable => AttributeKind::SPECULATABLE,
            Attribute::Ssp => AttributeKind::SSP,
            Attribute::Sspstrong => AttributeKind::SSPSTRONG,
            Attribute::Sspreq => AttributeKind::SSPREQ,
            Attribute::Strictfp => AttributeKind::STRICTFP,
            Attribute::DenormalFpenv => AttributeKind::DENORMAL_FPENV,
            Attribute::Uwtable(_) => AttributeKind::UWTABLE,
            Attribute::NocfCheck => AttributeKind::NOCF_CHECK,
            Attribute::Shadowcallstack => AttributeKind::SHADOWCALLSTACK,
            Attribute::Mustprogress => AttributeKind::MUSTPROGRESS,
            Attribute::VscaleRange(_) => AttributeKind::VSCALE_RANGE,
            Attribute::Nooutline => AttributeKind::NOOUTLINE,
            Attribute::Nocreateundeforpoison => AttributeKind::NOCREATEUNDEFORPOISON,
            Attribute::String(_) => AttributeKind::STRING,
            Attribute::None(never) => match never {},
        }
    }
}

/// `FunctionAttributes`: an index into `Builder.function_attributes_set`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(transparent)]
pub struct FunctionAttributes(pub u32);

impl FunctionAttributes {
    pub const NONE: FunctionAttributes = FunctionAttributes(0);
}

crate::impl_extra_word_newtype!(FunctionAttributes);
crate::impl_packed_newtype!(FunctionAttributes => 32);

/// `Attribute.string`'s anonymous payload: a string attribute `"kind"="value"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AttributeString {
    pub kind: String,
    pub value: String,
}

/// `Attribute.Index`: an index into `Builder.attributes`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(transparent)]
pub struct AttributeIndex(pub u32);

crate::impl_extra_word_newtype!(AttributeIndex);
crate::impl_packed_newtype!(AttributeIndex => 32);

impl AttributeIndex {
    // zig: Builder.zig:1955 getKind
    pub fn get_kind(self, builder: &Builder) -> AttributeKind {
        self.to_storage(builder).kind
    }

    // zig: Builder.zig:1959 toAttribute
    pub fn to_attribute(self, builder: &Builder) -> Attribute {
        let storage = self.to_storage(builder);
        if let Some(kind) = storage.kind.to_string() {
            return Attribute::String(AttributeString {
                kind,
                value: String(storage.value),
            });
        }
        match storage.kind {
            AttributeKind::ZEROEXT => Attribute::Zeroext,
            AttributeKind::SIGNEXT => Attribute::Signext,
            AttributeKind::NOEXT => Attribute::Noext,
            AttributeKind::INREG => Attribute::Inreg,
            AttributeKind::BYVAL => Attribute::Byval(Type(storage.value)),
            AttributeKind::BYREF => Attribute::Byref(Type(storage.value)),
            AttributeKind::PREALLOCATED => Attribute::Preallocated(Type(storage.value)),
            AttributeKind::INALLOCA => Attribute::Inalloca(Type(storage.value)),
            AttributeKind::SRET => Attribute::Sret(Type(storage.value)),
            AttributeKind::ELEMENTTYPE => Attribute::Elementtype(Type(storage.value)),
            AttributeKind::ALIGN => Attribute::Align(AlignmentLazy(storage.value)),
            AttributeKind::NOALIAS => Attribute::Noalias,
            AttributeKind::NOCAPTURE => Attribute::Nocapture,
            AttributeKind::CAPTURES => {
                Attribute::Captures(AttributeCaptures::from_bits(storage.value))
            }
            AttributeKind::NOFREE => Attribute::Nofree,
            AttributeKind::NEST => Attribute::Nest,
            AttributeKind::RETURNED => Attribute::Returned,
            AttributeKind::NONNULL => Attribute::Nonnull,
            AttributeKind::DEREFERENCEABLE => Attribute::Dereferenceable(storage.value),
            AttributeKind::DEREFERENCEABLE_OR_NULL => {
                Attribute::DereferenceableOrNull(storage.value)
            }
            AttributeKind::SWIFTSELF => Attribute::Swiftself,
            AttributeKind::SWIFTASYNC => Attribute::Swiftasync,
            AttributeKind::SWIFTERROR => Attribute::Swifterror,
            AttributeKind::IMMARG => Attribute::Immarg,
            AttributeKind::NOUNDEF => Attribute::Noundef,
            AttributeKind::NOFPCLASS => {
                Attribute::Nofpclass(AttributeFpClass::from_bits(storage.value))
            }
            AttributeKind::ALIGNSTACK => Attribute::Alignstack(AlignmentLazy(storage.value)),
            AttributeKind::ALLOCALIGN => Attribute::Allocalign,
            AttributeKind::ALLOCPTR => Attribute::Allocptr,
            AttributeKind::READNONE => Attribute::Readnone,
            AttributeKind::READONLY => Attribute::Readonly,
            AttributeKind::WRITEONLY => Attribute::Writeonly,
            AttributeKind::WRITABLE => Attribute::Writable,
            AttributeKind::DEAD_ON_UNWIND => Attribute::DeadOnUnwind,
            AttributeKind::ALLOCKIND => {
                Attribute::Allockind(AttributeAllocKind::from_bits(storage.value))
            }
            AttributeKind::ALLOCSIZE => {
                Attribute::Allocsize(AttributeAllocSize::from_bits(storage.value))
            }
            AttributeKind::ALWAYSINLINE => Attribute::Alwaysinline,
            AttributeKind::BUILTIN => Attribute::Builtin,
            AttributeKind::COLD => Attribute::Cold,
            AttributeKind::CONVERGENT => Attribute::Convergent,
            AttributeKind::DISABLE_SANITIZER_INSTRUMENTATION => {
                Attribute::DisableSanitizerInstrumentation
            }
            AttributeKind::FN_RET_THUNK_EXTERN => Attribute::FnRetThunkExtern,
            AttributeKind::HOT => Attribute::Hot,
            AttributeKind::INLINEHINT => Attribute::Inlinehint,
            AttributeKind::JUMPTABLE => Attribute::Jumptable,
            AttributeKind::MEMORY => Attribute::Memory(AttributeMemory::from_bits(storage.value)),
            AttributeKind::MINSIZE => Attribute::Minsize,
            AttributeKind::NAKED => Attribute::Naked,
            AttributeKind::NOBUILTIN => Attribute::Nobuiltin,
            AttributeKind::NOCALLBACK => Attribute::Nocallback,
            AttributeKind::NODIVERGENCESOURCE => Attribute::Nodivergencesource,
            AttributeKind::NODUPLICATE => Attribute::Noduplicate,
            AttributeKind::NOIMPLICITFLOAT => Attribute::Noimplicitfloat,
            AttributeKind::NOINLINE => Attribute::Noinline,
            AttributeKind::NOMERGE => Attribute::Nomerge,
            AttributeKind::NONLAZYBIND => Attribute::Nonlazybind,
            AttributeKind::NOPROFILE => Attribute::Noprofile,
            AttributeKind::SKIPPROFILE => Attribute::Skipprofile,
            AttributeKind::NOREDZONE => Attribute::Noredzone,
            AttributeKind::NORETURN => Attribute::Noreturn,
            AttributeKind::NORECURSE => Attribute::Norecurse,
            AttributeKind::WILLRETURN => Attribute::Willreturn,
            AttributeKind::NOSYNC => Attribute::Nosync,
            AttributeKind::NOUNWIND => Attribute::Nounwind,
            AttributeKind::NOSANITIZE_BOUNDS => Attribute::NosanitizeBounds,
            AttributeKind::NOSANITIZE_COVERAGE => Attribute::NosanitizeCoverage,
            AttributeKind::NULL_POINTER_IS_VALID => Attribute::NullPointerIsValid,
            AttributeKind::OPTDEBUG => Attribute::Optdebug,
            AttributeKind::OPTFORFUZZING => Attribute::Optforfuzzing,
            AttributeKind::OPTNONE => Attribute::Optnone,
            AttributeKind::OPTSIZE => Attribute::Optsize,
            AttributeKind::RETURNS_TWICE => Attribute::ReturnsTwice,
            AttributeKind::SAFESTACK => Attribute::Safestack,
            AttributeKind::SANITIZE_ADDRESS => Attribute::SanitizeAddress,
            AttributeKind::SANITIZE_MEMORY => Attribute::SanitizeMemory,
            AttributeKind::SANITIZE_THREAD => Attribute::SanitizeThread,
            AttributeKind::SANITIZE_HWADDRESS => Attribute::SanitizeHwaddress,
            AttributeKind::SANITIZE_MEMTAG => Attribute::SanitizeMemtag,
            AttributeKind::SANITIZE_REALTIME => Attribute::SanitizeRealtime,
            AttributeKind::SANITIZE_REALTIME_BLOCKING => Attribute::SanitizeRealtimeBlocking,
            AttributeKind::SANITIZE_ALLOC_TOKEN => Attribute::SanitizeAllocToken,
            AttributeKind::SPECULATIVE_LOAD_HARDENING => Attribute::SpeculativeLoadHardening,
            AttributeKind::SPECULATABLE => Attribute::Speculatable,
            AttributeKind::SSP => Attribute::Ssp,
            AttributeKind::SSPSTRONG => Attribute::Sspstrong,
            AttributeKind::SSPREQ => Attribute::Sspreq,
            AttributeKind::STRICTFP => Attribute::Strictfp,
            AttributeKind::DENORMAL_FPENV => Attribute::DenormalFpenv,
            AttributeKind::UWTABLE => Attribute::Uwtable(AttributeUwTable::from_raw(storage.value)),
            AttributeKind::NOCF_CHECK => Attribute::NocfCheck,
            AttributeKind::SHADOWCALLSTACK => Attribute::Shadowcallstack,
            AttributeKind::MUSTPROGRESS => Attribute::Mustprogress,
            AttributeKind::VSCALE_RANGE => {
                Attribute::VscaleRange(AttributeVScaleRange::from_bits(storage.value))
            }
            AttributeKind::NOOUTLINE => Attribute::Nooutline,
            AttributeKind::NOCREATEUNDEFORPOISON => Attribute::Nocreateundeforpoison,
            // gleamx fix: `Initializes` is an index like the others.
            AttributeKind::INITIALIZES => {
                Attribute::Initializes(AttributeInitializes(storage.value))
            }
            // gleamx fix: LLVM 22's dead_on_return has no argument (see `to_storage`).
            AttributeKind::DEAD_ON_RETURN => Attribute::DeadOnReturn(None),
            // gleamx fix: the bounds are interned in `attributes_extra` (see `Builder::attr`).
            AttributeKind::RANGE => {
                let start = builder.attributes_indices[storage.value as usize] as usize;
                let bounds = &builder.attributes_extra[start..start + 2];
                Attribute::Range([Constant(bounds[0]), Constant(bounds[1])])
            }
            _ => unreachable!(),
        }
    }

    /// `format`: writes the attribute in LLVM assembly syntax.
    // zig: Builder.zig:2002 format
    pub fn format<W: std::fmt::Write + ?Sized>(
        data: AttributeIndexFormatData<'_>,
        w: &mut W,
    ) -> std::fmt::Result {
        let attribute = data.attribute_index.to_attribute(data.builder);
        // `@tagName(attribute)`.
        let tag_name = attribute.union_tag().name();
        match attribute {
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
            | Attribute::Nocreateundeforpoison => put!(w; " ", tag_name),
            // gleamx fix: the `nooutline` enum attribute is LLVM 23's; LLVM 22
            // spells it as the string attribute "nooutline" (which LLVM 23
            // upgrades to the enum), so it is printed, like other string
            // attributes, only when quoting.
            Attribute::Nooutline => {
                if data.flags.quote {
                    w.write_str(" \"nooutline\"")?;
                }
                Ok(())
            }
            Attribute::Byval(ty)
            | Attribute::Byref(ty)
            | Attribute::Preallocated(ty)
            | Attribute::Inalloca(ty)
            | Attribute::Sret(ty)
            | Attribute::Elementtype(ty) => {
                put!(w; " ", tag_name, "(", ty.fmt(data.builder, TypeFormatDataMode::Percent), ")")
            }
            Attribute::Align(alignment) => {
                put!(w; alignment.resolve(data.builder).fmt(b" "))
            }
            Attribute::Dereferenceable(size) | Attribute::DereferenceableOrNull(size) => {
                put!(w; " ", tag_name, "(", size, ")")
            }
            // gleamx fix: printed like LLVM's operator<<(CaptureInfo). When `ret:` is
            // missing, LLVM's parser gives `ret` the other components, so `ret:` must
            // be printed whenever the two differ (also as `ret: none`), and the other
            // components when they are not none or equal `ret`. Upstream omitted
            // `ret: none`, so `captures(address)` with `ret = none` read back with
            // `ret = address`.
            Attribute::Captures(captures) => {
                put!(w; " ", tag_name, "(")?;
                let same = captures.other.to_llvm() == captures.ret.to_llvm();
                let print_other = captures.other != AttributeCapturesComponents::NONE || same;
                if print_other {
                    captures.other.format(w)?;
                }
                if !same {
                    if print_other {
                        w.write_str(", ")?;
                    }
                    w.write_str("ret: ")?;
                    captures.ret.format(w)?;
                }
                w.write_char(')')
            }
            Attribute::Nofpclass(fpclass) => {
                put!(w; " ", tag_name, "(")?;
                let mut any = false;
                let mut remaining = fpclass.to_bits();
                for &(decl_name, decl) in AttributeFpClass::DECLS {
                    let pattern = decl.to_bits();
                    if remaining & pattern == pattern {
                        // gleamx fix: LLVM separates the class names with
                        // spaces (`nofpclass(inf zero)`); upstream wrote a
                        // space before the first name and none after it.
                        if any {
                            w.write_char(' ')?;
                        }
                        any = true;
                        w.write_str(decl_name)?;
                        remaining &= !pattern;
                    }
                }
                w.write_char(')')
            }
            Attribute::Alignstack(alignment) => {
                put!(w; " ", tag_name)?;
                let Some(alignment_bytes) = alignment.resolve(data.builder).to_byte_units() else {
                    return Ok(());
                };
                if data.flags.pound {
                    put!(w; "=", alignment_bytes)
                } else {
                    put!(w; "(", alignment_bytes, ")")
                }
            }
            // gleamx fix: `initializes((lo, hi), ...)`, as LLVM 22 prints it.
            Attribute::Initializes(initializes) => {
                put!(w; " ", tag_name, "(")?;
                for index in 0..initializes.len(data.builder) {
                    if index > 0 {
                        w.write_str(", ")?;
                    }
                    let [lower, upper] = initializes.get(index, data.builder);
                    put!(w; "(", lower, ", ", upper, ")")?;
                }
                w.write_char(')')
            }
            // gleamx fix: LLVM 22's dead_on_return has no argument.
            Attribute::DeadOnReturn(_) => put!(w; " ", tag_name),
            // gleamx fix: `range(<ty> <lower>, <upper>)`.
            Attribute::Range(range) => {
                let lower = Attribute::range_bound(range[0], data.builder);
                let upper = Attribute::range_bound(range[1], data.builder);
                put!(
                    w;
                    " ",
                    tag_name,
                    "(",
                    lower.type_.fmt(data.builder, TypeFormatDataMode::Percent),
                    " ",
                    lower.to_big_int(),
                    ", ",
                    upper.to_big_int(),
                    ")",
                )
            }
            Attribute::Allockind(allockind) => {
                put!(w; " ", tag_name, "(\"")?;
                let mut any = false;
                let fields = [
                    allockind.alloc,
                    allockind.realloc,
                    allockind.free,
                    allockind.uninitialized,
                    allockind.zeroed,
                    allockind.aligned,
                ];
                for (&field_name, set) in AttributeAllocKind::FIELD_NAMES.iter().zip(fields) {
                    if set {
                        // gleamx fix: LLVM separates the kinds with commas
                        // (`allockind("alloc,uninitialized")`); upstream wrote
                        // a comma before the first kind only.
                        if any {
                            w.write_char(',')?;
                        }
                        any = true;
                        w.write_str(field_name)?;
                    }
                }
                w.write_str("\")")
            }
            Attribute::Allocsize(allocsize) => {
                put!(w; " ", tag_name, "(", allocsize.elem_size)?;
                if allocsize.num_elems != AttributeAllocSize::NONE {
                    put!(w; ",", allocsize.num_elems)?;
                }
                w.write_char(')')
            }
            Attribute::Memory(memory) => {
                put!(w; " ", tag_name, "(")?;
                let mut any = memory.other != AttributeMemoryEffect::None
                    || (memory.argmem == AttributeMemoryEffect::None
                        && memory.inaccessiblemem == AttributeMemoryEffect::None);
                if any {
                    w.write_str(memory.other.name())?;
                }
                for (kind, effect) in [
                    ("argmem", memory.argmem),
                    ("inaccessiblemem", memory.inaccessiblemem),
                ] {
                    if effect != memory.other {
                        if any {
                            w.write_str(", ")?;
                        }
                        put!(w; kind, ": ", effect.name())?;
                        any = true;
                    }
                }
                w.write_char(')')
            }
            Attribute::Uwtable(uwtable) => {
                if uwtable != AttributeUwTable::None {
                    put!(w; " ", tag_name)?;
                    if uwtable != AttributeUwTable::DEFAULT {
                        put!(w; "(", uwtable.name(), ")")?;
                    }
                }
                Ok(())
            }
            Attribute::VscaleRange(vscale_range) => put!(
                w;
                " ",
                tag_name,
                "(",
                vscale_range.min.to_byte_units().unwrap(),
                ",",
                vscale_range.max.to_byte_units().unwrap_or(0),
                ")",
            ),
            Attribute::String(string_attr) => {
                if data.flags.quote {
                    put!(w; " ", string_attr.kind.fmt_q(data.builder))?;
                    if string_attr.value != String::EMPTY {
                        put!(w; "=", string_attr.value.fmt_q(data.builder))?;
                    }
                }
                Ok(())
            }
            Attribute::None(never) => match never {},
        }
    }

    // zig: Builder.zig:2216 fmt
    pub fn fmt(
        self,
        builder: &Builder,
        flags: AttributeIndexFormatDataFlags,
    ) -> AttributeIndexFormatData<'_> {
        AttributeIndexFormatData {
            attribute_index: self,
            builder,
            flags,
        }
    }

    // zig: Builder.zig:2220 toStorage
    pub(crate) fn to_storage(self, builder: &Builder) -> AttributeStorage {
        *builder.attributes.get_index(self.0 as usize).unwrap().0
    }
}

/// `Attribute.Index.FormatData`.
#[derive(Clone, Copy)]
pub struct AttributeIndexFormatData<'a> {
    pub attribute_index: AttributeIndex,
    pub builder: &'a Builder,
    pub flags: AttributeIndexFormatDataFlags,
}

/// `Attribute.Index.FormatData.Flags`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct AttributeIndexFormatDataFlags {
    pub pound: bool,
    pub quote: bool,
}

impl std::fmt::Display for AttributeIndexFormatData<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        AttributeIndex::format(*self, f)
    }
}

/// `Attribute.Kind`: an attribute kind. Values below `STRING` are LLVM's
/// `AttributeKindCodes`; string attributes use the backing integer of their
/// kind `String`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(transparent)]
pub struct AttributeKind(pub u32);

crate::impl_extra_word_newtype!(AttributeKind);
crate::impl_packed_newtype!(AttributeKind => 32);

impl AttributeKind {
    pub const ZEROEXT: AttributeKind = AttributeKind(AttributeKindAttrKind::ZExt as u32);
    pub const SIGNEXT: AttributeKind = AttributeKind(AttributeKindAttrKind::SExt as u32);
    pub const NOEXT: AttributeKind = AttributeKind(AttributeKindAttrKind::NoExt as u32);
    pub const INREG: AttributeKind = AttributeKind(AttributeKindAttrKind::InReg as u32);
    pub const BYVAL: AttributeKind = AttributeKind(AttributeKindAttrKind::ByVal as u32);
    pub const BYREF: AttributeKind = AttributeKind(AttributeKindAttrKind::Byref as u32);
    pub const PREALLOCATED: AttributeKind =
        AttributeKind(AttributeKindAttrKind::Preallocated as u32);
    pub const INALLOCA: AttributeKind = AttributeKind(AttributeKindAttrKind::InAlloca as u32);
    pub const SRET: AttributeKind = AttributeKind(AttributeKindAttrKind::StructRet as u32);
    pub const ELEMENTTYPE: AttributeKind = AttributeKind(AttributeKindAttrKind::Elementtype as u32);
    pub const ALIGN: AttributeKind = AttributeKind(AttributeKindAttrKind::Alignment as u32);
    pub const NOALIAS: AttributeKind = AttributeKind(AttributeKindAttrKind::NoAlias as u32);
    pub const NOCAPTURE: AttributeKind = AttributeKind(AttributeKindAttrKind::NoCapture as u32);
    pub const CAPTURES: AttributeKind = AttributeKind(AttributeKindAttrKind::Captures as u32);
    pub const NOFREE: AttributeKind = AttributeKind(AttributeKindAttrKind::Nofree as u32);
    pub const NEST: AttributeKind = AttributeKind(AttributeKindAttrKind::Nest as u32);
    pub const RETURNED: AttributeKind = AttributeKind(AttributeKindAttrKind::Returned as u32);
    pub const NONNULL: AttributeKind = AttributeKind(AttributeKindAttrKind::NonNull as u32);
    pub const DEREFERENCEABLE: AttributeKind =
        AttributeKind(AttributeKindAttrKind::Dereferenceable as u32);
    pub const DEREFERENCEABLE_OR_NULL: AttributeKind =
        AttributeKind(AttributeKindAttrKind::DereferenceableOrNull as u32);
    pub const SWIFTSELF: AttributeKind = AttributeKind(AttributeKindAttrKind::SwiftSelf as u32);
    pub const SWIFTASYNC: AttributeKind = AttributeKind(AttributeKindAttrKind::SwiftAsync as u32);
    pub const SWIFTERROR: AttributeKind = AttributeKind(AttributeKindAttrKind::SwiftError as u32);
    pub const IMMARG: AttributeKind = AttributeKind(AttributeKindAttrKind::Immarg as u32);
    pub const NOUNDEF: AttributeKind = AttributeKind(AttributeKindAttrKind::Noundef as u32);
    pub const NOFPCLASS: AttributeKind = AttributeKind(AttributeKindAttrKind::Nofpclass as u32);
    pub const ALIGNSTACK: AttributeKind =
        AttributeKind(AttributeKindAttrKind::StackAlignment as u32);
    pub const ALLOCALIGN: AttributeKind = AttributeKind(AttributeKindAttrKind::AllocAlign as u32);
    pub const ALLOCPTR: AttributeKind =
        AttributeKind(AttributeKindAttrKind::AllocatedPointer as u32);
    pub const READNONE: AttributeKind = AttributeKind(AttributeKindAttrKind::ReadNone as u32);
    pub const READONLY: AttributeKind = AttributeKind(AttributeKindAttrKind::ReadOnly as u32);
    pub const WRITEONLY: AttributeKind = AttributeKind(AttributeKindAttrKind::Writeonly as u32);
    pub const WRITABLE: AttributeKind = AttributeKind(AttributeKindAttrKind::Writable as u32);
    pub const INITIALIZES: AttributeKind = AttributeKind(AttributeKindAttrKind::Initializes as u32);
    pub const DEAD_ON_UNWIND: AttributeKind =
        AttributeKind(AttributeKindAttrKind::DeadOnUnwind as u32);
    pub const DEAD_ON_RETURN: AttributeKind =
        AttributeKind(AttributeKindAttrKind::DeadOnReturn as u32);
    pub const RANGE: AttributeKind = AttributeKind(AttributeKindAttrKind::Range as u32);
    pub const ALLOCKIND: AttributeKind = AttributeKind(AttributeKindAttrKind::AllocKind as u32);
    pub const ALLOCSIZE: AttributeKind = AttributeKind(AttributeKindAttrKind::AllocSize as u32);
    pub const ALWAYSINLINE: AttributeKind =
        AttributeKind(AttributeKindAttrKind::AlwaysInline as u32);
    pub const BUILTIN: AttributeKind = AttributeKind(AttributeKindAttrKind::Builtin as u32);
    pub const COLD: AttributeKind = AttributeKind(AttributeKindAttrKind::Cold as u32);
    pub const CONVERGENT: AttributeKind = AttributeKind(AttributeKindAttrKind::Convergent as u32);
    pub const DISABLE_SANITIZER_INSTRUMENTATION: AttributeKind =
        AttributeKind(AttributeKindAttrKind::DisableSanitizerInstrumentation as u32);
    pub const FN_RET_THUNK_EXTERN: AttributeKind =
        AttributeKind(AttributeKindAttrKind::FnretthunkExtern as u32);
    pub const HOT: AttributeKind = AttributeKind(AttributeKindAttrKind::Hot as u32);
    pub const INLINEHINT: AttributeKind = AttributeKind(AttributeKindAttrKind::InlineHint as u32);
    pub const JUMPTABLE: AttributeKind = AttributeKind(AttributeKindAttrKind::JumpTable as u32);
    pub const MEMORY: AttributeKind = AttributeKind(AttributeKindAttrKind::Memory as u32);
    pub const MINSIZE: AttributeKind = AttributeKind(AttributeKindAttrKind::MinSize as u32);
    pub const NAKED: AttributeKind = AttributeKind(AttributeKindAttrKind::Naked as u32);
    pub const NOBUILTIN: AttributeKind = AttributeKind(AttributeKindAttrKind::NoBuiltin as u32);
    pub const NOCALLBACK: AttributeKind = AttributeKind(AttributeKindAttrKind::NoCallback as u32);
    pub const NODIVERGENCESOURCE: AttributeKind =
        AttributeKind(AttributeKindAttrKind::NoDivergenceSource as u32);
    pub const NODUPLICATE: AttributeKind = AttributeKind(AttributeKindAttrKind::NoDuplicate as u32);
    pub const NOIMPLICITFLOAT: AttributeKind =
        AttributeKind(AttributeKindAttrKind::NoImplicitFloat as u32);
    pub const NOINLINE: AttributeKind = AttributeKind(AttributeKindAttrKind::NoInline as u32);
    pub const NOMERGE: AttributeKind = AttributeKind(AttributeKindAttrKind::NoMerge as u32);
    pub const NONLAZYBIND: AttributeKind = AttributeKind(AttributeKindAttrKind::NonLazyBind as u32);
    pub const NOPROFILE: AttributeKind = AttributeKind(AttributeKindAttrKind::NoProfile as u32);
    pub const SKIPPROFILE: AttributeKind = AttributeKind(AttributeKindAttrKind::SkipProfile as u32);
    pub const NOREDZONE: AttributeKind = AttributeKind(AttributeKindAttrKind::NoRedZone as u32);
    pub const NORETURN: AttributeKind = AttributeKind(AttributeKindAttrKind::NoReturn as u32);
    pub const NORECURSE: AttributeKind = AttributeKind(AttributeKindAttrKind::NoRecurse as u32);
    pub const WILLRETURN: AttributeKind = AttributeKind(AttributeKindAttrKind::Willreturn as u32);
    pub const NOSYNC: AttributeKind = AttributeKind(AttributeKindAttrKind::Nosync as u32);
    pub const NOUNWIND: AttributeKind = AttributeKind(AttributeKindAttrKind::NoUnwind as u32);
    pub const NOSANITIZE_BOUNDS: AttributeKind =
        AttributeKind(AttributeKindAttrKind::NoSanitizeBounds as u32);
    pub const NOSANITIZE_COVERAGE: AttributeKind =
        AttributeKind(AttributeKindAttrKind::NoSanitizeCoverage as u32);
    pub const NULL_POINTER_IS_VALID: AttributeKind =
        AttributeKind(AttributeKindAttrKind::NullPointerIsValid as u32);
    pub const OPTDEBUG: AttributeKind =
        AttributeKind(AttributeKindAttrKind::OptimizeForDebugging as u32);
    pub const OPTFORFUZZING: AttributeKind =
        AttributeKind(AttributeKindAttrKind::OptForFuzzing as u32);
    pub const OPTNONE: AttributeKind = AttributeKind(AttributeKindAttrKind::OptimizeNone as u32);
    pub const OPTSIZE: AttributeKind = AttributeKind(AttributeKindAttrKind::OptimizeForSize as u32);
    pub const RETURNS_TWICE: AttributeKind =
        AttributeKind(AttributeKindAttrKind::ReturnsTwice as u32);
    pub const SAFESTACK: AttributeKind = AttributeKind(AttributeKindAttrKind::Safestack as u32);
    pub const SANITIZE_ADDRESS: AttributeKind =
        AttributeKind(AttributeKindAttrKind::SanitizeAddress as u32);
    pub const SANITIZE_MEMORY: AttributeKind =
        AttributeKind(AttributeKindAttrKind::SanitizeMemory as u32);
    pub const SANITIZE_THREAD: AttributeKind =
        AttributeKind(AttributeKindAttrKind::SanitizeThread as u32);
    pub const SANITIZE_HWADDRESS: AttributeKind =
        AttributeKind(AttributeKindAttrKind::SanitizeHwaddress as u32);
    pub const SANITIZE_MEMTAG: AttributeKind =
        AttributeKind(AttributeKindAttrKind::SanitizeMemtag as u32);
    pub const SANITIZE_REALTIME: AttributeKind =
        AttributeKind(AttributeKindAttrKind::SanitizeRealtime as u32);
    pub const SANITIZE_REALTIME_BLOCKING: AttributeKind =
        AttributeKind(AttributeKindAttrKind::SanitizeRealtimeBlocking as u32);
    pub const SANITIZE_ALLOC_TOKEN: AttributeKind =
        AttributeKind(AttributeKindAttrKind::SanitizeAllocToken as u32);
    pub const SPECULATIVE_LOAD_HARDENING: AttributeKind =
        AttributeKind(AttributeKindAttrKind::SpeculativeLoadHardening as u32);
    pub const SPECULATABLE: AttributeKind =
        AttributeKind(AttributeKindAttrKind::Speculatable as u32);
    pub const SSP: AttributeKind = AttributeKind(AttributeKindAttrKind::StackProtect as u32);
    pub const SSPSTRONG: AttributeKind =
        AttributeKind(AttributeKindAttrKind::StackProtectStrong as u32);
    pub const SSPREQ: AttributeKind = AttributeKind(AttributeKindAttrKind::StackProtectReq as u32);
    pub const STRICTFP: AttributeKind = AttributeKind(AttributeKindAttrKind::StrictFp as u32);
    pub const DENORMAL_FPENV: AttributeKind =
        AttributeKind(AttributeKindAttrKind::DenormalFpenv as u32);
    pub const UWTABLE: AttributeKind = AttributeKind(AttributeKindAttrKind::UwTable as u32);
    pub const NOCF_CHECK: AttributeKind = AttributeKind(AttributeKindAttrKind::NocfCheck as u32);
    pub const SHADOWCALLSTACK: AttributeKind =
        AttributeKind(AttributeKindAttrKind::Shadowcallstack as u32);
    pub const MUSTPROGRESS: AttributeKind =
        AttributeKind(AttributeKindAttrKind::Mustprogress as u32);
    pub const VSCALE_RANGE: AttributeKind =
        AttributeKind(AttributeKindAttrKind::VscaleRange as u32);
    pub const NOOUTLINE: AttributeKind = AttributeKind(AttributeKindAttrKind::Nooutline as u32);
    pub const NOCREATEUNDEFORPOISON: AttributeKind =
        AttributeKind(AttributeKindAttrKind::NoCreateUndefOrPoison as u32);
    pub const STRING: AttributeKind = AttributeKind(0x7fff_ffff);
    pub const NONE: AttributeKind = AttributeKind(u32::MAX);

    /// The named tags in declaration order, with their Zig tag text.
    pub const NAMED: &'static [(AttributeKind, &'static str)] = &[
        (AttributeKind::ZEROEXT, "zeroext"),
        (AttributeKind::SIGNEXT, "signext"),
        (AttributeKind::NOEXT, "noext"),
        (AttributeKind::INREG, "inreg"),
        (AttributeKind::BYVAL, "byval"),
        (AttributeKind::BYREF, "byref"),
        (AttributeKind::PREALLOCATED, "preallocated"),
        (AttributeKind::INALLOCA, "inalloca"),
        (AttributeKind::SRET, "sret"),
        (AttributeKind::ELEMENTTYPE, "elementtype"),
        (AttributeKind::ALIGN, "align"),
        (AttributeKind::NOALIAS, "noalias"),
        (AttributeKind::NOCAPTURE, "nocapture"),
        (AttributeKind::CAPTURES, "captures"),
        (AttributeKind::NOFREE, "nofree"),
        (AttributeKind::NEST, "nest"),
        (AttributeKind::RETURNED, "returned"),
        (AttributeKind::NONNULL, "nonnull"),
        (AttributeKind::DEREFERENCEABLE, "dereferenceable"),
        (
            AttributeKind::DEREFERENCEABLE_OR_NULL,
            "dereferenceable_or_null",
        ),
        (AttributeKind::SWIFTSELF, "swiftself"),
        (AttributeKind::SWIFTASYNC, "swiftasync"),
        (AttributeKind::SWIFTERROR, "swifterror"),
        (AttributeKind::IMMARG, "immarg"),
        (AttributeKind::NOUNDEF, "noundef"),
        (AttributeKind::NOFPCLASS, "nofpclass"),
        (AttributeKind::ALIGNSTACK, "alignstack"),
        (AttributeKind::ALLOCALIGN, "allocalign"),
        (AttributeKind::ALLOCPTR, "allocptr"),
        (AttributeKind::READNONE, "readnone"),
        (AttributeKind::READONLY, "readonly"),
        (AttributeKind::WRITEONLY, "writeonly"),
        (AttributeKind::WRITABLE, "writable"),
        (AttributeKind::INITIALIZES, "initializes"),
        (AttributeKind::DEAD_ON_UNWIND, "dead_on_unwind"),
        (AttributeKind::DEAD_ON_RETURN, "dead_on_return"),
        (AttributeKind::RANGE, "range"),
        (AttributeKind::ALLOCKIND, "allockind"),
        (AttributeKind::ALLOCSIZE, "allocsize"),
        (AttributeKind::ALWAYSINLINE, "alwaysinline"),
        (AttributeKind::BUILTIN, "builtin"),
        (AttributeKind::COLD, "cold"),
        (AttributeKind::CONVERGENT, "convergent"),
        (
            AttributeKind::DISABLE_SANITIZER_INSTRUMENTATION,
            "disable_sanitizer_instrumentation",
        ),
        (AttributeKind::FN_RET_THUNK_EXTERN, "fn_ret_thunk_extern"),
        (AttributeKind::HOT, "hot"),
        (AttributeKind::INLINEHINT, "inlinehint"),
        (AttributeKind::JUMPTABLE, "jumptable"),
        (AttributeKind::MEMORY, "memory"),
        (AttributeKind::MINSIZE, "minsize"),
        (AttributeKind::NAKED, "naked"),
        (AttributeKind::NOBUILTIN, "nobuiltin"),
        (AttributeKind::NOCALLBACK, "nocallback"),
        (AttributeKind::NODIVERGENCESOURCE, "nodivergencesource"),
        (AttributeKind::NODUPLICATE, "noduplicate"),
        (AttributeKind::NOIMPLICITFLOAT, "noimplicitfloat"),
        (AttributeKind::NOINLINE, "noinline"),
        (AttributeKind::NOMERGE, "nomerge"),
        (AttributeKind::NONLAZYBIND, "nonlazybind"),
        (AttributeKind::NOPROFILE, "noprofile"),
        (AttributeKind::SKIPPROFILE, "skipprofile"),
        (AttributeKind::NOREDZONE, "noredzone"),
        (AttributeKind::NORETURN, "noreturn"),
        (AttributeKind::NORECURSE, "norecurse"),
        (AttributeKind::WILLRETURN, "willreturn"),
        (AttributeKind::NOSYNC, "nosync"),
        (AttributeKind::NOUNWIND, "nounwind"),
        (AttributeKind::NOSANITIZE_BOUNDS, "nosanitize_bounds"),
        (AttributeKind::NOSANITIZE_COVERAGE, "nosanitize_coverage"),
        (
            AttributeKind::NULL_POINTER_IS_VALID,
            "null_pointer_is_valid",
        ),
        (AttributeKind::OPTDEBUG, "optdebug"),
        (AttributeKind::OPTFORFUZZING, "optforfuzzing"),
        (AttributeKind::OPTNONE, "optnone"),
        (AttributeKind::OPTSIZE, "optsize"),
        (AttributeKind::RETURNS_TWICE, "returns_twice"),
        (AttributeKind::SAFESTACK, "safestack"),
        (AttributeKind::SANITIZE_ADDRESS, "sanitize_address"),
        (AttributeKind::SANITIZE_MEMORY, "sanitize_memory"),
        (AttributeKind::SANITIZE_THREAD, "sanitize_thread"),
        (AttributeKind::SANITIZE_HWADDRESS, "sanitize_hwaddress"),
        (AttributeKind::SANITIZE_MEMTAG, "sanitize_memtag"),
        (AttributeKind::SANITIZE_REALTIME, "sanitize_realtime"),
        (
            AttributeKind::SANITIZE_REALTIME_BLOCKING,
            "sanitize_realtime_blocking",
        ),
        (AttributeKind::SANITIZE_ALLOC_TOKEN, "sanitize_alloc_token"),
        (
            AttributeKind::SPECULATIVE_LOAD_HARDENING,
            "speculative_load_hardening",
        ),
        (AttributeKind::SPECULATABLE, "speculatable"),
        (AttributeKind::SSP, "ssp"),
        (AttributeKind::SSPSTRONG, "sspstrong"),
        (AttributeKind::SSPREQ, "sspreq"),
        (AttributeKind::STRICTFP, "strictfp"),
        (AttributeKind::DENORMAL_FPENV, "denormal_fpenv"),
        (AttributeKind::UWTABLE, "uwtable"),
        (AttributeKind::NOCF_CHECK, "nocf_check"),
        (AttributeKind::SHADOWCALLSTACK, "shadowcallstack"),
        (AttributeKind::MUSTPROGRESS, "mustprogress"),
        (AttributeKind::VSCALE_RANGE, "vscale_range"),
        (AttributeKind::NOOUTLINE, "nooutline"),
        (
            AttributeKind::NOCREATEUNDEFORPOISON,
            "nocreateundeforpoison",
        ),
        (AttributeKind::STRING, "string"),
        (AttributeKind::NONE, "none"),
    ];
}

impl AttributeKind {
    /// The number of enum attribute kinds (every named tag except `string` and `none`).
    pub const LEN: usize = AttributeKind::NAMED.len() - 2;

    /// `@tagName`. Panics for a value with no tag, as Zig does.
    pub fn name(self) -> &'static str {
        AttributeKind::NAMED
            .iter()
            .find(|(kind, _)| *kind == self)
            .map(|(_, name)| *name)
            .unwrap_or_else(|| panic!("invalid Attribute.Kind value {}", self.0))
    }

    // zig: Builder.zig:2337 fromString
    pub fn from_string(str: String) -> AttributeKind {
        assert!(!str.is_anon());
        let kind = AttributeKind(str.0);
        assert!(kind != AttributeKind::NONE);
        kind
    }

    // zig: Builder.zig:2344 toString
    #[allow(clippy::wrong_self_convention, clippy::inherent_to_string)]
    pub(crate) fn to_string(self) -> Option<String> {
        assert!(self != AttributeKind::NONE);
        let str = String(self.0);
        if str.is_anon() { None } else { Some(str) }
    }
}

crate::zig_enum! {
    /// enum AttributeKindCodes
    pub(crate) enum AttributeKindAttrKind: u32, bits = 32 {
        Alignment = 1 => "ALIGNMENT",
        AlwaysInline = 2 => "ALWAYS_INLINE",
        ByVal = 3 => "BY_VAL",
        InlineHint = 4 => "INLINE_HINT",
        InReg = 5 => "IN_REG",
        MinSize = 6 => "MIN_SIZE",
        Naked = 7 => "NAKED",
        Nest = 8 => "NEST",
        NoAlias = 9 => "NO_ALIAS",
        NoBuiltin = 10 => "NO_BUILTIN",
        NoCapture = 11 => "NO_CAPTURE",
        NoDuplicate = 12 => "NO_DUPLICATE",
        NoImplicitFloat = 13 => "NO_IMPLICIT_FLOAT",
        NoInline = 14 => "NO_INLINE",
        NonLazyBind = 15 => "NON_LAZY_BIND",
        NoRedZone = 16 => "NO_RED_ZONE",
        NoReturn = 17 => "NO_RETURN",
        NoUnwind = 18 => "NO_UNWIND",
        OptimizeForSize = 19 => "OPTIMIZE_FOR_SIZE",
        ReadNone = 20 => "READ_NONE",
        ReadOnly = 21 => "READ_ONLY",
        Returned = 22 => "RETURNED",
        ReturnsTwice = 23 => "RETURNS_TWICE",
        SExt = 24 => "S_EXT",
        StackAlignment = 25 => "STACK_ALIGNMENT",
        StackProtect = 26 => "STACK_PROTECT",
        StackProtectReq = 27 => "STACK_PROTECT_REQ",
        StackProtectStrong = 28 => "STACK_PROTECT_STRONG",
        StructRet = 29 => "STRUCT_RET",
        SanitizeAddress = 30 => "SANITIZE_ADDRESS",
        SanitizeThread = 31 => "SANITIZE_THREAD",
        SanitizeMemory = 32 => "SANITIZE_MEMORY",
        UwTable = 33 => "UW_TABLE",
        ZExt = 34 => "Z_EXT",
        Builtin = 35 => "BUILTIN",
        Cold = 36 => "COLD",
        OptimizeNone = 37 => "OPTIMIZE_NONE",
        InAlloca = 38 => "IN_ALLOCA",
        NonNull = 39 => "NON_NULL",
        JumpTable = 40 => "JUMP_TABLE",
        Dereferenceable = 41 => "DEREFERENCEABLE",
        DereferenceableOrNull = 42 => "DEREFERENCEABLE_OR_NULL",
        Convergent = 43 => "CONVERGENT",
        Safestack = 44 => "SAFESTACK",
        Argmemonly = 45 => "ARGMEMONLY",
        SwiftSelf = 46 => "SWIFT_SELF",
        SwiftError = 47 => "SWIFT_ERROR",
        NoRecurse = 48 => "NO_RECURSE",
        InaccessiblememOnly = 49 => "INACCESSIBLEMEM_ONLY",
        InaccessiblememOrArgmemonly = 50 => "INACCESSIBLEMEM_OR_ARGMEMONLY",
        AllocSize = 51 => "ALLOC_SIZE",
        Writeonly = 52 => "WRITEONLY",
        Speculatable = 53 => "SPECULATABLE",
        StrictFp = 54 => "STRICT_FP",
        SanitizeHwaddress = 55 => "SANITIZE_HWADDRESS",
        NocfCheck = 56 => "NOCF_CHECK",
        OptForFuzzing = 57 => "OPT_FOR_FUZZING",
        Shadowcallstack = 58 => "SHADOWCALLSTACK",
        SpeculativeLoadHardening = 59 => "SPECULATIVE_LOAD_HARDENING",
        Immarg = 60 => "IMMARG",
        Willreturn = 61 => "WILLRETURN",
        Nofree = 62 => "NOFREE",
        Nosync = 63 => "NOSYNC",
        SanitizeMemtag = 64 => "SANITIZE_MEMTAG",
        Preallocated = 65 => "PREALLOCATED",
        NoMerge = 66 => "NO_MERGE",
        NullPointerIsValid = 67 => "NULL_POINTER_IS_VALID",
        Noundef = 68 => "NOUNDEF",
        Byref = 69 => "BYREF",
        Mustprogress = 70 => "MUSTPROGRESS",
        NoCallback = 71 => "NO_CALLBACK",
        Hot = 72 => "HOT",
        NoProfile = 73 => "NO_PROFILE",
        VscaleRange = 74 => "VSCALE_RANGE",
        SwiftAsync = 75 => "SWIFT_ASYNC",
        NoSanitizeCoverage = 76 => "NO_SANITIZE_COVERAGE",
        Elementtype = 77 => "ELEMENTTYPE",
        DisableSanitizerInstrumentation = 78 => "DISABLE_SANITIZER_INSTRUMENTATION",
        NoSanitizeBounds = 79 => "NO_SANITIZE_BOUNDS",
        AllocAlign = 80 => "ALLOC_ALIGN",
        AllocatedPointer = 81 => "ALLOCATED_POINTER",
        AllocKind = 82 => "ALLOC_KIND",
        PresplitCoroutine = 83 => "PRESPLIT_COROUTINE",
        FnretthunkExtern = 84 => "FNRETTHUNK_EXTERN",
        SkipProfile = 85 => "SKIP_PROFILE",
        Memory = 86 => "MEMORY",
        Nofpclass = 87 => "NOFPCLASS",
        OptimizeForDebugging = 88 => "OPTIMIZE_FOR_DEBUGGING",
        Writable = 89 => "WRITABLE",
        CoroOnlyDestroyWhenComplete = 90 => "CORO_ONLY_DESTROY_WHEN_COMPLETE",
        DeadOnUnwind = 91 => "DEAD_ON_UNWIND",
        Range = 92 => "RANGE",
        SanitizeNumericalStability = 93 => "SANITIZE_NUMERICAL_STABILITY",
        Initializes = 94 => "INITIALIZES",
        HybridPatchable = 95 => "HYBRID_PATCHABLE",
        SanitizeRealtime = 96 => "SANITIZE_REALTIME",
        SanitizeRealtimeBlocking = 97 => "SANITIZE_REALTIME_BLOCKING",
        CoroElideSafe = 98 => "CORO_ELIDE_SAFE",
        NoExt = 99 => "NO_EXT",
        NoDivergenceSource = 100 => "NO_DIVERGENCE_SOURCE",
        SanitizeType = 101 => "SANITIZE_TYPE",
        Captures = 102 => "CAPTURES",
        DeadOnReturn = 103 => "DEAD_ON_RETURN",
        SanitizeAllocToken = 104 => "SANITIZE_ALLOC_TOKEN",
        NoCreateUndefOrPoison = 105 => "NO_CREATE_UNDEF_OR_POISON",
        DenormalFpenv = 106 => "DENORMAL_FPENV",
        Nooutline = 107 => "NOOUTLINE",
        Flatten = 108 => "FLATTEN",
    }
}

crate::packed_struct! {
    /// `Attribute.FpClass`.
    pub struct AttributeFpClass: u32 {
        pub signaling_nan: bool,
        pub quiet_nan: bool,
        pub negative_infinity: bool,
        pub negative_normal: bool,
        pub negative_subnormal: bool,
        pub negative_zero: bool,
        pub positive_zero: bool,
        pub positive_subnormal: bool,
        pub positive_normal: bool,
        pub positive_infinity: bool,
        /// Zig `_: u22 = 0`.
        pub _padding: u32 => 22,
    }
}

impl Default for AttributeFpClass {
    fn default() -> Self {
        AttributeFpClass::NONE_SET
    }
}

impl AttributeFpClass {
    /// Every field at its Zig default (`.{}`).
    const NONE_SET: AttributeFpClass = AttributeFpClass {
        signaling_nan: false,
        quiet_nan: false,
        negative_infinity: false,
        negative_normal: false,
        negative_subnormal: false,
        negative_zero: false,
        positive_zero: false,
        positive_subnormal: false,
        positive_normal: false,
        positive_infinity: false,
        _padding: 0,
    };

    pub const ALL: AttributeFpClass = AttributeFpClass {
        signaling_nan: true,
        quiet_nan: true,
        negative_infinity: true,
        negative_normal: true,
        negative_subnormal: true,
        negative_zero: true,
        positive_zero: true,
        positive_subnormal: true,
        positive_normal: true,
        positive_infinity: true,
        _padding: 0,
    };

    pub const NAN: AttributeFpClass = AttributeFpClass {
        signaling_nan: true,
        quiet_nan: true,
        ..Self::NONE_SET
    };
    pub const SNAN: AttributeFpClass = AttributeFpClass {
        signaling_nan: true,
        ..Self::NONE_SET
    };
    pub const QNAN: AttributeFpClass = AttributeFpClass {
        quiet_nan: true,
        ..Self::NONE_SET
    };

    pub const INF: AttributeFpClass = AttributeFpClass {
        negative_infinity: true,
        positive_infinity: true,
        ..Self::NONE_SET
    };
    pub const NINF: AttributeFpClass = AttributeFpClass {
        negative_infinity: true,
        ..Self::NONE_SET
    };
    pub const PINF: AttributeFpClass = AttributeFpClass {
        positive_infinity: true,
        ..Self::NONE_SET
    };

    pub const ZERO: AttributeFpClass = AttributeFpClass {
        positive_zero: true,
        negative_zero: true,
        ..Self::NONE_SET
    };
    pub const NZERO: AttributeFpClass = AttributeFpClass {
        negative_zero: true,
        ..Self::NONE_SET
    };
    pub const PZERO: AttributeFpClass = AttributeFpClass {
        positive_zero: true,
        ..Self::NONE_SET
    };

    pub const SUB: AttributeFpClass = AttributeFpClass {
        positive_subnormal: true,
        negative_subnormal: true,
        ..Self::NONE_SET
    };
    pub const NSUB: AttributeFpClass = AttributeFpClass {
        negative_subnormal: true,
        ..Self::NONE_SET
    };
    pub const PSUB: AttributeFpClass = AttributeFpClass {
        positive_subnormal: true,
        ..Self::NONE_SET
    };

    pub const NORM: AttributeFpClass = AttributeFpClass {
        positive_normal: true,
        negative_normal: true,
        ..Self::NONE_SET
    };
    pub const NNORM: AttributeFpClass = AttributeFpClass {
        negative_normal: true,
        ..Self::NONE_SET
    };
    pub const PNORM: AttributeFpClass = AttributeFpClass {
        positive_normal: true,
        ..Self::NONE_SET
    };

    /// The public decls in declaration order with their Zig names
    /// (`@typeInfo(FpClass).@"struct".decl_names`), as `format` iterates them.
    pub(crate) const DECLS: &'static [(&'static str, AttributeFpClass)] = &[
        ("all", AttributeFpClass::ALL),
        ("nan", AttributeFpClass::NAN),
        ("snan", AttributeFpClass::SNAN),
        ("qnan", AttributeFpClass::QNAN),
        ("inf", AttributeFpClass::INF),
        ("ninf", AttributeFpClass::NINF),
        ("pinf", AttributeFpClass::PINF),
        ("zero", AttributeFpClass::ZERO),
        ("nzero", AttributeFpClass::NZERO),
        ("pzero", AttributeFpClass::PZERO),
        ("sub", AttributeFpClass::SUB),
        ("nsub", AttributeFpClass::NSUB),
        ("psub", AttributeFpClass::PSUB),
        ("norm", AttributeFpClass::NORM),
        ("nnorm", AttributeFpClass::NNORM),
        ("pnorm", AttributeFpClass::PNORM),
    ];
}

crate::packed_struct! {
    /// `Attribute.Captures`.
    pub struct AttributeCaptures: u32 {
        pub other: AttributeCapturesComponents,
        pub ret: AttributeCapturesComponents,
        /// Zig `_: u24 = 0`.
        pub _padding: u32 => 24,
    }
}

impl AttributeCaptures {
    pub const NONE: AttributeCaptures = AttributeCaptures {
        other: AttributeCapturesComponents::NONE,
        ret: AttributeCapturesComponents::NONE,
        _padding: 0,
    };

    /// gleamx fix: LLVM's CaptureInfo::toIntValue, `other << 4 | ret`.
    // zig: reference/Builder.zig:2587 toLlvm (gleamx fix)
    pub(crate) fn to_llvm(self) -> u32 {
        (self.other.to_llvm() as u32) << 4 | self.ret.to_llvm() as u32
    }
}

impl Default for AttributeCaptures {
    fn default() -> Self {
        AttributeCaptures::NONE
    }
}

crate::packed_struct! {
    /// `Attribute.Captures.Components`.
    pub struct AttributeCapturesComponents: u8 {
        pub address_is_null: bool,
        pub address: bool,
        pub read_provenance: bool,
        pub provenance: bool,
    }
}

impl AttributeCapturesComponents {
    pub const NONE: AttributeCapturesComponents = AttributeCapturesComponents {
        address_is_null: false,
        address: false,
        read_provenance: false,
        provenance: false,
    };
    pub const ALL: AttributeCapturesComponents = AttributeCapturesComponents {
        address_is_null: true,
        address: true,
        read_provenance: true,
        provenance: true,
    };

    /// gleamx fix: LLVM's CaptureComponents value, in which `address`
    /// includes `address_is_null` and `provenance` includes
    /// `read_provenance`.
    // zig: reference/Builder.zig:2607 toLlvm (gleamx fix)
    pub(crate) fn to_llvm(self) -> u8 {
        let mut components = self;
        if components.address {
            components.address_is_null = true;
        }
        if components.provenance {
            components.read_provenance = true;
        }
        components.to_bits()
    }

    /// gleamx fix: LLVM's operator<<(CaptureComponents).
    // zig: reference/Builder.zig:2615 format (gleamx fix)
    pub(crate) fn format<W: std::fmt::Write + ?Sized>(self, w: &mut W) -> std::fmt::Result {
        if self == AttributeCapturesComponents::NONE {
            return w.write_str("none");
        }
        if self.address {
            w.write_str("address")?;
        } else if self.address_is_null {
            w.write_str("address_is_null")?;
        }
        if self.provenance || self.read_provenance {
            if self.address || self.address_is_null {
                w.write_str(", ")?;
            }
            w.write_str(if self.provenance {
                "provenance"
            } else {
                "read_provenance"
            })?;
        }
        Ok(())
    }
}

/// gleamx fix: `Attribute.Initializes`, the ranges of an `initializes`
/// attribute, interned in `attributes_extra` by
/// `Builder::initializes_ranges`. Each range is a pair of byte offsets
/// [lower, upper) stored as four words (low half first).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(transparent)]
pub struct AttributeInitializes(pub u32);

impl AttributeInitializes {
    // zig: reference/Builder.zig:2636 len (gleamx fix)
    pub fn len(self, builder: &Builder) -> usize {
        let words = self.words(builder);
        assert_eq!(words.len() % 4, 0);
        words.len() / 4
    }

    // zig: reference/Builder.zig:2640 get (gleamx fix)
    pub fn get(self, index: usize, builder: &Builder) -> [i64; 2] {
        let range = &self.words(builder)[index * 4..index * 4 + 4];
        [
            ((range[1] as u64) << 32 | range[0] as u64) as i64,
            ((range[3] as u64) << 32 | range[2] as u64) as i64,
        ]
    }

    // zig: reference/Builder.zig:2648 words (gleamx fix)
    fn words(self, builder: &Builder) -> &[u32] {
        let start = builder.attributes_indices[self.0 as usize] as usize;
        let end = builder.attributes_indices[self.0 as usize + 1] as usize;
        &builder.attributes_extra[start..end]
    }
}

/// gleamx fix: `Attribute.RangeBound`, a bound of a `range` attribute, which
/// must be an integer constant: its type and its value's magnitude limbs and
/// sign (Zig: a `std.math.big.int.Const`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct AttributeRangeBound<'a> {
    pub type_: Type,
    pub limbs: &'a [u64],
    pub positive: bool,
}

impl AttributeRangeBound<'_> {
    /// The value as a `BigInt` (Zig formats the `big.int.Const` in base 10).
    pub(crate) fn to_big_int(self) -> num_bigint::BigInt {
        let magnitude = num_bigint::BigUint::from_slice(
            &self
                .limbs
                .iter()
                .flat_map(|&limb| [limb as u32, (limb >> 32) as u32])
                .collect::<Vec<_>>(),
        );
        let sign = if self.positive {
            num_bigint::Sign::Plus
        } else {
            num_bigint::Sign::Minus
        };
        num_bigint::BigInt::from_biguint(sign, magnitude)
    }
}

impl Attribute {
    // zig: reference/Builder.zig:2658 rangeBound (gleamx fix)
    pub(crate) fn range_bound(constant: Constant, builder: &Builder) -> AttributeRangeBound<'_> {
        let ConstantUnwrapResult::Constant(index) = constant.unwrap() else {
            panic!("range bound is not an integer constant");
        };
        let item = builder.constant_items[index as usize];
        let extra = ConstantInteger::from_bits(builder.constant_limbs[item.data as usize]);
        let limbs_start = item.data as usize + ConstantInteger::LIMBS;
        AttributeRangeBound {
            type_: extra.type_,
            limbs: &builder.constant_limbs[limbs_start..limbs_start + extra.limbs_len as usize],
            positive: match item.tag {
                ConstantTag::PositiveInteger => true,
                ConstantTag::NegativeInteger => false,
                _ => unreachable!(),
            },
        }
    }
}

impl Default for AttributeCapturesComponents {
    fn default() -> Self {
        AttributeCapturesComponents::NONE
    }
}

crate::packed_struct! {
    /// `Attribute.AllocKind`.
    pub struct AttributeAllocKind: u32 {
        pub alloc: bool,
        pub realloc: bool,
        pub free: bool,
        pub uninitialized: bool,
        pub zeroed: bool,
        pub aligned: bool,
        /// Zig `_: u26 = 0`.
        pub _padding: u32 => 26,
    }
}

impl AttributeAllocKind {
    /// The field names in declaration order (excluding `_`), as `format` iterates them.
    pub(crate) const FIELD_NAMES: &'static [&'static str] = &[
        "alloc",
        "realloc",
        "free",
        "uninitialized",
        "zeroed",
        "aligned",
    ];
}

crate::packed_struct! {
    /// `Attribute.AllocSize`.
    pub struct AttributeAllocSize: u32 {
        pub elem_size: u16,
        pub num_elems: u16,
    }
}

impl AttributeAllocSize {
    pub const NONE: u16 = u16::MAX;

    // zig: Builder.zig:2549 toLlvm
    pub(crate) fn to_llvm(self) -> AttributeAllocSizeToLlvmResult {
        AttributeAllocSizeToLlvmResult {
            num_elems: match self.num_elems {
                AttributeAllocSize::NONE => u32::MAX,
                _ => self.num_elems as u32,
            },
            elem_size: self.elem_size as u32,
        }
    }
}

crate::packed_struct! {
    /// The anonymous `packed struct(u64)` returned by `Attribute.AllocSize.toLlvm`.
    pub struct AttributeAllocSizeToLlvmResult: u64 {
        pub num_elems: u32,
        pub elem_size: u32,
    }
}

crate::packed_struct! {
    /// `Attribute.Memory`.
    pub struct AttributeMemory: u32 {
        pub argmem: AttributeMemoryEffect,
        pub inaccessiblemem: AttributeMemoryEffect,
        pub other: AttributeMemoryEffect,
        /// Zig `_: u26 = 0`.
        pub _padding: u32 => 26,
    }
}

impl Default for AttributeMemory {
    fn default() -> Self {
        AttributeMemory {
            argmem: AttributeMemoryEffect::None,
            inaccessiblemem: AttributeMemoryEffect::None,
            other: AttributeMemoryEffect::None,
            _padding: 0,
        }
    }
}

crate::zig_enum! {
    /// `Attribute.Memory.Effect`.
    pub enum AttributeMemoryEffect: u8, bits = 2 {
        None = 0 => "none",
        Read = 1 => "read",
        Write = 2 => "write",
        Readwrite = 3 => "readwrite",
    }
}

impl AttributeMemory {
    // zig: Builder.zig:2565 all
    pub fn all(effect: AttributeMemoryEffect) -> AttributeMemory {
        AttributeMemory {
            argmem: effect,
            inaccessiblemem: effect,
            other: effect,
            _padding: 0,
        }
    }

    /// gleamx fix: the value of LLVM 22's `memory` attribute record. LLVM
    /// 22's MemoryEffects has six 2-bit locations (argmem, inaccessiblemem,
    /// errnomem, other, target_mem0, target_mem1), and its writer tags the
    /// value with version 1 in bits 56-63. A version 0 value is read with the
    /// older layout, which leaves target_mem0 and target_mem1 at `none`, while
    /// the text gives every location not named the default access kind
    /// (`other` here).
    // zig: reference/Builder.zig:2715 toLlvm (gleamx fix)
    pub(crate) fn to_llvm(self) -> u64 {
        let version: u64 = 1;
        let other = self.other as u64;
        version << 56
            | self.argmem as u64
            | (self.inaccessiblemem as u64) << 2
            | other << 4 // errnomem
            | other << 6 // other
            | other << 8 // target_mem0
            | other << 10 // target_mem1
    }
}

crate::zig_enum! {
    /// `Attribute.UwTable`.
    pub enum AttributeUwTable: u32, bits = 32 {
        None = 0 => "none",
        Sync = 1 => "sync",
        Async = 2 => "async",
    }
}

crate::impl_extra_word_enum!(AttributeUwTable);

impl AttributeUwTable {
    pub const DEFAULT: AttributeUwTable = AttributeUwTable::Async;
}

crate::packed_struct! {
    /// `Attribute.VScaleRange`.
    pub struct AttributeVScaleRange: u32 {
        pub min: Alignment,
        pub max: Alignment,
        /// Zig `_: u20 = 0`.
        pub _padding: u32 => 20,
    }
}

impl AttributeVScaleRange {
    // zig: Builder.zig:2583 toLlvm
    pub(crate) fn to_llvm(self) -> AttributeVScaleRangeToLlvmResult {
        AttributeVScaleRangeToLlvmResult {
            max: u32::try_from(self.max.to_byte_units().unwrap_or(0)).unwrap(),
            min: u32::try_from(self.min.to_byte_units().unwrap()).unwrap(),
        }
    }
}

crate::packed_struct! {
    /// The anonymous `packed struct(u64)` returned by `Attribute.VScaleRange.toLlvm`.
    pub struct AttributeVScaleRangeToLlvmResult: u64 {
        pub max: u32,
        pub min: u32,
    }
}

impl Attribute {
    // zig: Builder.zig:2591 getKind
    pub fn get_kind(self) -> AttributeKind {
        match self {
            Attribute::String(string_attr) => AttributeKind::from_string(string_attr.kind),
            _ => self.union_tag(),
        }
    }

    // zig: Builder.zig:2603 toStorage
    pub(crate) fn to_storage(self) -> AttributeStorage {
        let value = match self {
            Attribute::Zeroext => 0,
            Attribute::Signext => 0,
            Attribute::Noext => 0,
            Attribute::Inreg => 0,
            Attribute::Byval(value) => value.0,
            Attribute::Byref(value) => value.0,
            Attribute::Preallocated(value) => value.0,
            Attribute::Inalloca(value) => value.0,
            Attribute::Sret(value) => value.0,
            Attribute::Elementtype(value) => value.0,
            Attribute::Align(value) => value.0,
            Attribute::Noalias => 0,
            Attribute::Nocapture => 0,
            Attribute::Captures(value) => value.to_bits(),
            Attribute::Nofree => 0,
            Attribute::Nest => 0,
            Attribute::Returned => 0,
            Attribute::Nonnull => 0,
            Attribute::Dereferenceable(value) => value,
            Attribute::DereferenceableOrNull(value) => value,
            Attribute::Swiftself => 0,
            Attribute::Swiftasync => 0,
            Attribute::Swifterror => 0,
            Attribute::Immarg => 0,
            Attribute::Noundef => 0,
            Attribute::Nofpclass(value) => value.to_bits(),
            Attribute::Alignstack(value) => value.0,
            Attribute::Allocalign => 0,
            Attribute::Allocptr => 0,
            Attribute::Readnone => 0,
            Attribute::Readonly => 0,
            Attribute::Writeonly => 0,
            Attribute::Writable => 0,
            Attribute::DeadOnUnwind => 0,
            Attribute::Allockind(value) => value.to_bits(),
            Attribute::Allocsize(value) => value.to_bits(),
            Attribute::Alwaysinline => 0,
            Attribute::Builtin => 0,
            Attribute::Cold => 0,
            Attribute::Convergent => 0,
            Attribute::DisableSanitizerInstrumentation => 0,
            Attribute::FnRetThunkExtern => 0,
            Attribute::Hot => 0,
            Attribute::Inlinehint => 0,
            Attribute::Jumptable => 0,
            Attribute::Memory(value) => value.to_bits(),
            Attribute::Minsize => 0,
            Attribute::Naked => 0,
            Attribute::Nobuiltin => 0,
            Attribute::Nocallback => 0,
            Attribute::Nodivergencesource => 0,
            Attribute::Noduplicate => 0,
            Attribute::Noimplicitfloat => 0,
            Attribute::Noinline => 0,
            Attribute::Nomerge => 0,
            Attribute::Nonlazybind => 0,
            Attribute::Noprofile => 0,
            Attribute::Skipprofile => 0,
            Attribute::Noredzone => 0,
            Attribute::Noreturn => 0,
            Attribute::Norecurse => 0,
            Attribute::Willreturn => 0,
            Attribute::Nosync => 0,
            Attribute::Nounwind => 0,
            Attribute::NosanitizeBounds => 0,
            Attribute::NosanitizeCoverage => 0,
            Attribute::NullPointerIsValid => 0,
            Attribute::Optdebug => 0,
            Attribute::Optforfuzzing => 0,
            Attribute::Optnone => 0,
            Attribute::Optsize => 0,
            Attribute::ReturnsTwice => 0,
            Attribute::Safestack => 0,
            Attribute::SanitizeAddress => 0,
            Attribute::SanitizeMemory => 0,
            Attribute::SanitizeThread => 0,
            Attribute::SanitizeHwaddress => 0,
            Attribute::SanitizeMemtag => 0,
            Attribute::SanitizeRealtime => 0,
            Attribute::SanitizeRealtimeBlocking => 0,
            Attribute::SanitizeAllocToken => 0,
            Attribute::SpeculativeLoadHardening => 0,
            Attribute::Speculatable => 0,
            Attribute::Ssp => 0,
            Attribute::Sspstrong => 0,
            Attribute::Sspreq => 0,
            Attribute::Strictfp => 0,
            Attribute::DenormalFpenv => 0,
            Attribute::Uwtable(value) => value as u32,
            Attribute::NocfCheck => 0,
            Attribute::Shadowcallstack => 0,
            Attribute::Mustprogress => 0,
            Attribute::VscaleRange(value) => value.to_bits(),
            Attribute::Nooutline => 0,
            Attribute::Nocreateundeforpoison => 0,
            // gleamx fix: `Initializes` is an index like the others.
            Attribute::Initializes(value) => value.0,
            // gleamx fix: LLVM 22's dead_on_return is an enum attribute; a size
            // cannot be expressed.
            Attribute::DeadOnReturn(size) => {
                assert!(size.is_none());
                0
            }
            // gleamx fix: interned by `Builder::attr`, which needs the builder.
            Attribute::Range(_) => unreachable!(),
            Attribute::String(string_attr) => {
                return AttributeStorage {
                    kind: AttributeKind::from_string(string_attr.kind),
                    value: string_attr.value.0,
                };
            }
            Attribute::None(never) => match never {},
        };
        AttributeStorage {
            kind: self.union_tag(),
            value,
        }
    }
}

/// `Attribute.Storage`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AttributeStorage {
    pub kind: AttributeKind,
    pub value: u32,
}

/// `Attributes`: an index into `Builder.attributes_indices`, naming a sorted
/// set of attributes.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(transparent)]
pub struct Attributes(pub u32);

impl Attributes {
    pub const NONE: Attributes = Attributes(0);
}

crate::impl_extra_word_newtype!(Attributes);
crate::impl_packed_newtype!(Attributes => 32);

impl Attributes {
    // zig: Builder.zig:2629 slice
    pub fn slice(self, builder: &Builder) -> Vec<AttributeIndex> {
        let start = builder.attributes_indices[self.0 as usize] as usize;
        let end = builder.attributes_indices[self.0 as usize + 1] as usize;
        builder.attributes_extra[start..end]
            .iter()
            .map(|&word| AttributeIndex(word))
            .collect()
    }

    // zig: Builder.zig:2641 format
    pub(crate) fn format<W: std::fmt::Write + ?Sized>(
        data: AttributesFormatData<'_>,
        w: &mut W,
    ) -> std::fmt::Result {
        for attribute_index in data.attributes.slice(data.builder) {
            AttributeIndex::format(
                AttributeIndexFormatData {
                    attribute_index,
                    builder: data.builder,
                    flags: data.flags,
                },
                w,
            )?;
        }
        Ok(())
    }

    // zig: Builder.zig:2648 fmt
    pub fn fmt(
        self,
        builder: &Builder,
        flags: AttributesFormatDataFlags,
    ) -> AttributesFormatData<'_> {
        AttributesFormatData {
            attributes: self,
            builder,
            flags,
        }
    }
}

/// `Attributes.FormatData`.
#[derive(Clone, Copy)]
pub struct AttributesFormatData<'a> {
    pub attributes: Attributes,
    pub builder: &'a Builder,
    pub flags: AttributesFormatDataFlags,
}

/// `Attributes.FormatData.Flags`.
pub type AttributesFormatDataFlags = AttributeIndexFormatDataFlags;

impl std::fmt::Display for AttributesFormatData<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        Attributes::format(*self, f)
    }
}

impl FunctionAttributes {
    pub(crate) const FUNCTION_INDEX: usize = 0;
    pub(crate) const RETURN_INDEX: usize = 1;
    pub(crate) const PARAMS_INDEX: usize = 2;

    // zig: Builder.zig:2782 func
    pub fn func(self, builder: &Builder) -> Attributes {
        self.get(FunctionAttributes::FUNCTION_INDEX, builder)
    }

    // zig: Builder.zig:2786 ret
    pub fn ret(self, builder: &Builder) -> Attributes {
        self.get(FunctionAttributes::RETURN_INDEX, builder)
    }

    // zig: Builder.zig:2790 param
    pub fn param(self, param_index: usize, builder: &Builder) -> Attributes {
        self.get(FunctionAttributes::PARAMS_INDEX + param_index, builder)
    }

    // zig: Builder.zig:2794 toWip
    #[allow(clippy::wrong_self_convention)]
    pub fn to_wip(self, builder: &Builder) -> FunctionAttributesWip {
        let mut wip = FunctionAttributesWip::default();
        let attributes_slice = self.slice(builder);
        wip.maps.reserve_exact(attributes_slice.len());
        for attributes in attributes_slice {
            let attribute_slice = attributes.slice(builder);
            let mut map = FunctionAttributesWipMap::with_capacity_and_hasher(
                attribute_slice.len(),
                Default::default(),
            );
            for attribute in attributes.slice(builder) {
                let previous = map.insert(attribute.get_kind(builder), attribute);
                assert!(previous.is_none());
            }
            wip.maps.push(map);
        }
        wip
    }

    // zig: Builder.zig:2810 get
    pub(crate) fn get(self, index: usize, builder: &Builder) -> Attributes {
        let attribute_slice = self.slice(builder);
        if index < attribute_slice.len() {
            attribute_slice[index]
        } else {
            Attributes::NONE
        }
    }

    // zig: Builder.zig:2815 slice
    pub(crate) fn slice(self, builder: &Builder) -> Vec<Attributes> {
        let start = builder.attributes_indices[self.0 as usize] as usize;
        let end = builder.attributes_indices[self.0 as usize + 1] as usize;
        builder.attributes_extra[start..end]
            .iter()
            .map(|&word| Attributes(word))
            .collect()
    }
}

/// `FunctionAttributes.Wip.Map`.
pub type FunctionAttributesWipMap = IndexMap<AttributeKind, AttributeIndex>;
/// `FunctionAttributes.Wip.Maps`.
pub type FunctionAttributesWipMaps = Vec<FunctionAttributesWipMap>;

/// `FunctionAttributes.Wip`: function attributes under construction, one
/// map from kind to attribute per index (function, return, parameters).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FunctionAttributesWip {
    pub maps: FunctionAttributesWipMaps,
}

impl FunctionAttributesWip {
    // zig: Builder.zig:2667 deinit
    pub fn deinit(&mut self, _builder: &Builder) {
        self.maps = Vec::new();
    }

    // zig: Builder.zig:2673 addFnAttr
    pub fn add_fn_attr(&mut self, attribute: Attribute, builder: &mut Builder) {
        self.add_attr(FunctionAttributes::FUNCTION_INDEX, attribute, builder);
    }

    // zig: Builder.zig:2677 addFnAttrIndex
    pub fn add_fn_attr_index(&mut self, attribute_index: AttributeIndex, builder: &Builder) {
        self.add_attr_index(FunctionAttributes::FUNCTION_INDEX, attribute_index, builder);
    }

    // zig: Builder.zig:2685 removeFnAttr
    pub fn remove_fn_attr(&mut self, attribute_kind: AttributeKind) -> bool {
        self.remove_attr(FunctionAttributes::FUNCTION_INDEX, attribute_kind)
    }

    // zig: Builder.zig:2689 addRetAttr
    pub fn add_ret_attr(&mut self, attribute: Attribute, builder: &mut Builder) {
        self.add_attr(FunctionAttributes::RETURN_INDEX, attribute, builder);
    }

    // zig: Builder.zig:2693 addRetAttrIndex
    pub fn add_ret_attr_index(&mut self, attribute_index: AttributeIndex, builder: &Builder) {
        self.add_attr_index(FunctionAttributes::RETURN_INDEX, attribute_index, builder);
    }

    // zig: Builder.zig:2701 removeRetAttr
    pub fn remove_ret_attr(&mut self, attribute_kind: AttributeKind) -> bool {
        self.remove_attr(FunctionAttributes::RETURN_INDEX, attribute_kind)
    }

    // zig: Builder.zig:2705 addParamAttr
    pub fn add_param_attr(
        &mut self,
        param_index: usize,
        attribute: Attribute,
        builder: &mut Builder,
    ) {
        self.add_attr(
            FunctionAttributes::PARAMS_INDEX + param_index,
            attribute,
            builder,
        );
    }

    // zig: Builder.zig:2714 addParamAttrIndex
    pub fn add_param_attr_index(
        &mut self,
        param_index: usize,
        attribute_index: AttributeIndex,
        builder: &Builder,
    ) {
        self.add_attr_index(
            FunctionAttributes::PARAMS_INDEX + param_index,
            attribute_index,
            builder,
        );
    }

    // zig: Builder.zig:2723 removeParamAttr
    pub fn remove_param_attr(&mut self, param_index: usize, attribute_kind: AttributeKind) -> bool {
        self.remove_attr(
            FunctionAttributes::PARAMS_INDEX + param_index,
            attribute_kind,
        )
    }

    /// `finish`. Upstream takes `*const Wip`, but `builder.attrs` sorts each
    /// map's value array in place (through the copied map's shared storage),
    /// leaving the values sorted by kind while the keys keep their order. This
    /// takes `&mut self` to reproduce that effect.
    // zig: Builder.zig:2731 finish
    pub fn finish(&mut self, builder: &mut Builder) -> FunctionAttributes {
        let mut attributes = Vec::with_capacity(self.maps.len());
        for map in &mut self.maps {
            let mut values: Vec<AttributeIndex> = map.values().copied().collect();
            attributes.push(builder.attrs(&mut values));
            for (slot, value) in map.values_mut().zip(values) {
                *slot = value;
            }
        }
        builder.fn_attrs(&attributes)
    }

    // zig: Builder.zig:2739 addAttr
    pub(crate) fn add_attr(&mut self, index: usize, attribute: Attribute, builder: &mut Builder) {
        let kind = attribute.get_kind();
        let attribute_index = builder.attr(attribute);
        let map = self.get_or_put_map(index);
        map.insert(kind, attribute_index);
    }

    // zig: Builder.zig:2749 addAttrIndex
    pub(crate) fn add_attr_index(
        &mut self,
        index: usize,
        attribute_index: AttributeIndex,
        builder: &Builder,
    ) {
        let map = self.get_or_put_map(index);
        map.insert(attribute_index.get_kind(builder), attribute_index);
    }

    // zig: Builder.zig:2759 removeAttr
    pub(crate) fn remove_attr(&mut self, index: usize, attribute_kind: AttributeKind) -> bool {
        let Some(map) = self.get_map(index) else {
            return false;
        };
        map.swap_remove(&attribute_kind).is_some()
    }

    // zig: Builder.zig:2764 getOrPutMap
    pub(crate) fn get_or_put_map(&mut self, index: usize) -> &mut FunctionAttributesWipMap {
        if index >= self.maps.len() {
            self.maps
                .resize_with(index + 1, FunctionAttributesWipMap::default);
        }
        &mut self.maps[index]
    }

    // zig: Builder.zig:2770 getMap
    pub(crate) fn get_map(&mut self, index: usize) -> Option<&mut FunctionAttributesWipMap> {
        if index >= self.maps.len() {
            None
        } else {
            Some(&mut self.maps[index])
        }
    }

    // zig: Builder.zig:2774 ensureTotalLength
    #[allow(dead_code)] // Unused upstream as well; ported like every other fn.
    pub(crate) fn ensure_total_length(&mut self, new_len: usize) {
        let Some(additional) = new_len.checked_sub(self.maps.len()) else {
            return;
        };
        for _ in 0..additional {
            self.maps.push(FunctionAttributesWipMap::default());
        }
    }
}

impl Builder {
    // zig: Builder.zig:10307 attr
    pub fn attr(&mut self, attribute: Attribute) -> AttributeIndex {
        // gleamx fix: `denormal_fpenv` is an LLVM 23 attribute (an int
        // attribute holding the denormal modes, which this payload-less tag
        // cannot express). LLVM 22 rejects it in both text and bitcode and has
        // no equivalent without a mode, so the builder refuses it. Use the
        // LLVM 22 string attributes "denormal-fp-math" /
        // "denormal-fp-math-f32" instead.
        if attribute == Attribute::DenormalFpenv {
            panic!(
                "denormal_fpenv is not an LLVM 22 attribute; use the \"denormal-fp-math\" string attribute"
            );
        }
        self.attributes.reserve(1);

        // gleamx fix: a range's two bounds do not fit the storage's value, so they
        // are interned in `attributes_extra` and the value is their index there.
        let storage = match attribute {
            Attribute::Range(range) => {
                let lower = Attribute::range_bound(range[0], self);
                let upper = Attribute::range_bound(range[1], self);
                assert!(lower.type_ == upper.type_ && lower.type_.is_integer(self));
                AttributeStorage {
                    kind: AttributeKind::RANGE,
                    value: self.attr_generic(&[range[0].0, range[1].0]),
                }
            }
            _ => attribute.to_storage(),
        };
        let (index, _) = self.attributes.insert_full(storage, ());
        AttributeIndex(u32::try_from(index).unwrap())
    }

    /// gleamx fix: interns the ranges of an `initializes` attribute: byte
    /// offsets [lower, upper), each range non-empty, sorted and separated by a
    /// gap, as LLVM requires.
    // zig: reference/Builder.zig:10939 initializesRanges (gleamx fix)
    pub fn initializes_ranges(&mut self, ranges: &[[i64; 2]]) -> AttributeInitializes {
        assert!(!ranges.is_empty());
        for (index, range) in ranges.iter().enumerate() {
            assert!(range[0] < range[1]);
            if index > 0 {
                assert!(ranges[index - 1][1] < range[0]);
            }
        }
        let words: Vec<u32> = ranges
            .iter()
            .flatten()
            .flat_map(|&bound| [bound as u32, (bound as u64 >> 32) as u32])
            .collect();
        AttributeInitializes(self.attr_generic(&words))
    }

    // zig: Builder.zig:10315 attrs
    pub fn attrs(&mut self, attributes: &mut [AttributeIndex]) -> Attributes {
        let builder: &Builder = self;
        attributes.sort_unstable_by(|&lhs, &rhs| {
            let lhs_kind = lhs.get_kind(builder);
            let rhs_kind = rhs.get_kind(builder);
            assert!(lhs_kind != rhs_kind);
            lhs_kind.0.cmp(&rhs_kind.0)
        });
        let data: Vec<u32> = attributes.iter().map(|attribute| attribute.0).collect();
        Attributes(self.attr_generic(&data))
    }

    // zig: Builder.zig:10327 fnAttrs
    pub fn fn_attrs(&mut self, fn_attributes: &[Attributes]) -> FunctionAttributes {
        self.function_attributes_set.reserve(1);
        let len = match fn_attributes
            .iter()
            .rposition(|&attributes| attributes != Attributes::NONE)
        {
            Some(last) => last + 1,
            None => 0,
        };
        let data: Vec<u32> = fn_attributes[..len]
            .iter()
            .map(|attributes| attributes.0)
            .collect();
        let function_attributes = FunctionAttributes(self.attr_generic(&data));

        self.function_attributes_set
            .entry(function_attributes)
            .or_insert(());
        function_attributes
    }

    // zig: Builder.zig:12380 attrGeneric
    pub(crate) fn attr_generic(&mut self, data: &[u32]) -> u32 {
        self.attributes_map.ensure_unused_capacity(1);
        self.attributes_indices.reserve(1);
        self.attributes_extra.reserve(data.len());

        let hash = crate::intern::hash_of(data);
        let found = self.attributes_map.get_index_adapted(hash, |rhs_index| {
            let start = self.attributes_indices[rhs_index] as usize;
            let end = self.attributes_indices[rhs_index + 1] as usize;
            data == &self.attributes_extra[start..end]
        });
        let index = match found {
            Some(index) => index,
            None => {
                let index = self.attributes_map.put_new_assume_capacity(hash);
                self.attributes_extra.extend_from_slice(data);
                self.attributes_indices
                    .push(u32::try_from(self.attributes_extra.len()).unwrap());
                index
            }
        };
        u32::try_from(index).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fp_class_layout() {
        let value = AttributeFpClass {
            signaling_nan: true,
            quiet_nan: false,
            negative_infinity: true,
            negative_normal: false,
            negative_subnormal: false,
            negative_zero: true,
            positive_zero: false,
            positive_subnormal: false,
            positive_normal: true,
            positive_infinity: true,
            _padding: 0,
        };
        assert_eq!(AttributeFpClass::BITS, 32);
        assert_eq!(value.to_bits(), 0b11_0010_0101);
        assert_eq!(AttributeFpClass::from_bits(0b11_0010_0101), value);
        assert_eq!(AttributeFpClass::ALL.to_bits(), 0x3ff);
        assert_eq!(AttributeFpClass::NAN.to_bits(), 0b11);
        assert_eq!(AttributeFpClass::ZERO.to_bits(), 0b110_0000);
        assert_eq!(AttributeFpClass::PNORM.to_bits(), 1 << 8);
        assert_eq!(AttributeFpClass::default().to_bits(), 0);
    }

    #[test]
    fn captures_layout() {
        let components = AttributeCapturesComponents {
            address_is_null: true,
            address: false,
            read_provenance: true,
            provenance: false,
        };
        assert_eq!(AttributeCapturesComponents::BITS, 4);
        assert_eq!(components.to_bits(), 0b0101);
        assert_eq!(AttributeCapturesComponents::from_bits(0b0101), components);
        assert_eq!(AttributeCapturesComponents::ALL.to_bits(), 0b1111);
        let captures = AttributeCaptures {
            other: components,
            ret: AttributeCapturesComponents::ALL,
            _padding: 0,
        };
        assert_eq!(AttributeCaptures::BITS, 32);
        assert_eq!(captures.to_bits(), 0b1111_0101);
        assert_eq!(AttributeCaptures::from_bits(0b1111_0101), captures);
        assert_eq!(AttributeCaptures::NONE.to_bits(), 0);
    }

    #[test]
    fn alloc_kind_layout() {
        let value = AttributeAllocKind {
            alloc: true,
            realloc: false,
            free: true,
            uninitialized: false,
            zeroed: false,
            aligned: true,
            _padding: 0,
        };
        assert_eq!(AttributeAllocKind::BITS, 32);
        assert_eq!(value.to_bits(), 0b10_0101);
        assert_eq!(AttributeAllocKind::from_bits(0b10_0101), value);
    }

    #[test]
    fn alloc_size_layout_and_to_llvm() {
        let value = AttributeAllocSize {
            elem_size: 0x1234,
            num_elems: 0xabcd,
        };
        assert_eq!(AttributeAllocSize::BITS, 32);
        assert_eq!(value.to_bits(), 0xabcd_1234);
        assert_eq!(AttributeAllocSize::from_bits(0xabcd_1234), value);
        let llvm = value.to_llvm();
        assert_eq!(AttributeAllocSizeToLlvmResult::BITS, 64);
        assert_eq!(llvm.to_bits(), 0x0000_1234_0000_abcd);
        assert_eq!(
            AttributeAllocSizeToLlvmResult::from_bits(0x0000_1234_0000_abcd),
            llvm
        );
        let none = AttributeAllocSize {
            elem_size: 8,
            num_elems: AttributeAllocSize::NONE,
        };
        assert_eq!(none.to_llvm().num_elems, u32::MAX);
    }

    #[test]
    fn memory_layout() {
        let value = AttributeMemory {
            argmem: AttributeMemoryEffect::Read,
            inaccessiblemem: AttributeMemoryEffect::Write,
            other: AttributeMemoryEffect::Readwrite,
            _padding: 0,
        };
        assert_eq!(AttributeMemory::BITS, 32);
        assert_eq!(value.to_bits(), 0b11_10_01);
        assert_eq!(AttributeMemory::from_bits(0b11_10_01), value);
        assert_eq!(
            AttributeMemory::all(AttributeMemoryEffect::Write).to_bits(),
            0b10_10_10
        );
        assert_eq!(AttributeMemory::default().to_bits(), 0);
    }

    #[test]
    fn vscale_range_layout() {
        let value = AttributeVScaleRange {
            min: Alignment(3),
            max: Alignment(63),
            _padding: 0,
        };
        assert_eq!(AttributeVScaleRange::BITS, 32);
        assert_eq!(value.to_bits(), 63 << 6 | 3);
        assert_eq!(AttributeVScaleRange::from_bits(63 << 6 | 3), value);
        let llvm = AttributeVScaleRangeToLlvmResult {
            max: 0x1111,
            min: 0x2222,
        };
        assert_eq!(AttributeVScaleRangeToLlvmResult::BITS, 64);
        assert_eq!(llvm.to_bits(), 0x0000_2222_0000_1111);
        assert_eq!(
            AttributeVScaleRangeToLlvmResult::from_bits(0x0000_2222_0000_1111),
            llvm
        );
    }

    #[test]
    fn kind_values_match_llvm_attribute_kind_codes() {
        assert_eq!(AttributeKind::ZEROEXT, AttributeKind(34));
        assert_eq!(AttributeKind::ALIGN, AttributeKind(1));
        assert_eq!(AttributeKind::NOALIAS, AttributeKind(9));
        assert_eq!(AttributeKind::NOINLINE, AttributeKind(14));
        assert_eq!(AttributeKind::DEAD_ON_RETURN, AttributeKind(103));
        assert_eq!(AttributeKind::NOCREATEUNDEFORPOISON, AttributeKind(105));
        assert_eq!(AttributeKind::NOOUTLINE, AttributeKind(107));
        assert_eq!(AttributeKind::STRING, AttributeKind(0x7fff_ffff));
        assert_eq!(AttributeKind::NONE, AttributeKind(u32::MAX));
        assert_eq!(AttributeKind::LEN, 98);
        assert_eq!(AttributeKind::NOALIAS.name(), "noalias");
        assert_eq!(AttributeKind::VSCALE_RANGE.name(), "vscale_range");
        assert_eq!(AttributeKindAttrKind::ALL.len(), 108);
        assert_eq!(
            AttributeKindAttrKind::from_raw(108),
            AttributeKindAttrKind::Flatten
        );
        assert_eq!(AttributeKindAttrKind::ZExt.name(), "Z_EXT");
    }

    #[test]
    fn storage_round_trips_payloads() {
        let attribute = Attribute::Dereferenceable(16);
        assert_eq!(attribute.get_kind(), AttributeKind::DEREFERENCEABLE);
        assert_eq!(
            attribute.to_storage(),
            AttributeStorage {
                kind: AttributeKind::DEREFERENCEABLE,
                value: 16
            }
        );
        let attribute = Attribute::Memory(AttributeMemory::all(AttributeMemoryEffect::Read));
        assert_eq!(attribute.to_storage().value, 0b01_01_01);
        assert_eq!(Attribute::Nounwind.to_storage().value, 0);
        assert_eq!(
            Attribute::Uwtable(AttributeUwTable::DEFAULT)
                .to_storage()
                .value,
            2
        );
        assert_eq!(Attribute::Byval(Type::I32).to_storage().value, Type::I32.0);
    }
}
