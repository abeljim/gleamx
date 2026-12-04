//! Textual IR output: `dump`, `print` and identifier escaping (Builder.zig 10918-12025, 16674-16682).
//!
//! Ported from the Zig compiler's `lib/std/zig/llvm/Builder.zig` (Zig 0.17.1),
//! https://codeberg.org/ziglang/zig, MIT licensed. See `UPSTREAM.md`.

use super::*;

use crate::intern::IndexMap;

/// `if (need_newline) try w.writeByte('\n') else need_newline = true;`: the
/// blank line `print` writes between non-empty sections.
fn separate_section<W: std::fmt::Write + ?Sized>(
    need_newline: &mut bool,
    w: &mut W,
) -> std::fmt::Result {
    if *need_newline {
        w.write_char('\n')
    } else {
        *need_newline = true;
        Ok(())
    }
}

/// Zig's `{d}` of an integer: the decimal digits, written with one
/// `write_str` (no `core::fmt` machinery, like Zig's comptime-specialised
/// `printInt`).
pub(crate) fn write_int<I: itoa::Integer, W: std::fmt::Write + ?Sized>(
    w: &mut W,
    value: I,
) -> std::fmt::Result {
    w.write_str(itoa::Buffer::new().format(value))
}

/// One argument of [`put!`]: a value that writes its text to a writer
/// directly. Every formatter (`fmt` result) of the builder implements it by
/// calling the same `format` fn as its `Display` impl, so `put!` skips
/// `core::fmt`'s runtime argument handling.
pub(crate) trait FormatTo {
    fn format_to<W: std::fmt::Write + ?Sized>(&self, w: &mut W) -> std::fmt::Result;
}

/// `w.print(fmt, args)` with the format string split at its placeholders:
/// `put!(w; "  %", name.fmt(self), " = ", tag.name())` writes each piece in
/// order through [`FormatTo`], stopping at the first error. It evaluates to a
/// `std::fmt::Result`.
macro_rules! put {
    ($w:expr; $($item:expr),+ $(,)?) => {{
        let w = &mut *$w;
        'put: {
            $(
                if let Err(error) = $crate::builder::print::FormatTo::format_to(&$item, w) {
                    break 'put Err(error);
                }
            )+
            Ok(())
        }
    }};
}
pub(crate) use put;

impl FormatTo for str {
    fn format_to<W: std::fmt::Write + ?Sized>(&self, w: &mut W) -> std::fmt::Result {
        w.write_str(self)
    }
}

impl<T: FormatTo + ?Sized> FormatTo for &T {
    fn format_to<W: std::fmt::Write + ?Sized>(&self, w: &mut W) -> std::fmt::Result {
        (**self).format_to(w)
    }
}

impl FormatTo for std::borrow::Cow<'_, str> {
    fn format_to<W: std::fmt::Write + ?Sized>(&self, w: &mut W) -> std::fmt::Result {
        w.write_str(self)
    }
}

impl FormatTo for std::string::String {
    fn format_to<W: std::fmt::Write + ?Sized>(&self, w: &mut W) -> std::fmt::Result {
        w.write_str(self)
    }
}

impl FormatTo for char {
    fn format_to<W: std::fmt::Write + ?Sized>(&self, w: &mut W) -> std::fmt::Result {
        w.write_char(*self)
    }
}

impl FormatTo for bool {
    fn format_to<W: std::fmt::Write + ?Sized>(&self, w: &mut W) -> std::fmt::Result {
        w.write_str(if *self { "true" } else { "false" })
    }
}

macro_rules! impl_format_to_int {
    ($($ty:ty),*) => {$(
        impl FormatTo for $ty {
            fn format_to<W: std::fmt::Write + ?Sized>(&self, w: &mut W) -> std::fmt::Result {
                write_int(w, *self)
            }
        }
    )*};
}
impl_format_to_int!(u8, u16, u32, u64, usize, i8, i16, i32, i64, isize);

impl FormatTo for num_bigint::BigInt {
    fn format_to<W: std::fmt::Write + ?Sized>(&self, w: &mut W) -> std::fmt::Result {
        write!(w, "{self}")
    }
}

/// Implements [`FormatTo`] with the body of the type's `Display` impl.
macro_rules! impl_format_to {
    ($($ty:ty: |$this:ident, $w:ident| $body:expr;)*) => {$(
        impl FormatTo for $ty {
            fn format_to<W: std::fmt::Write + ?Sized>(&self, $w: &mut W) -> std::fmt::Result {
                let $this = self;
                $body
            }
        }
    )*};
}
impl_format_to! {
    FunctionInstructionIndexFormatData<'_>: |this, w| FunctionInstructionIndex::format(this, w);
    MemoryAccessKind: |this, w| MemoryAccessKind::format(*this, w);
    MemoryAccessKindPrefixed<'_>: |this, w| MemoryAccessKindPrefixed::format(*this, w);
    SyncScope: |this, w| SyncScope::format(*this, w);
    SyncScopePrefixed<'_>: |this, w| SyncScopePrefixed::format(*this, w);
    AtomicOrdering: |this, w| AtomicOrdering::format(*this, w);
    AtomicOrderingPrefixed<'_>: |this, w| AtomicOrderingPrefixed::format(*this, w);
    AttributeIndexFormatData<'_>: |this, w| AttributeIndex::format(*this, w);
    AttributesFormatData<'_>: |this, w| Attributes::format(*this, w);
    TypeFormatData<'_>: |this, w| Type::format(*this, w);
    Linkage: |this, w| this.format(w);
    LinkageFmtOptionalResult: |this, w| Linkage::format_optional(this.data, w);
    Preemption: |this, w| this.format(w);
    Visibility: |this, w| this.format(w);
    DllStorageClass: |this, w| this.format(w);
    ThreadLocal: |this, w| this.format(w);
    ThreadLocalPrefixed<'_>: |this, w| this.format(w);
    UnnamedAddr: |this, w| this.format(w);
    AddrSpace: |this, w| this.format(w);
    AddrSpacePrefixed<'_>: |this, w| this.format(w);
    ExternallyInitialized: |this, w| this.format(w);
    AlignmentPrefixed<'_>: |this, w| this.format(w);
    CallConv: |this, w| this.format(w);
    GlobalIndexFormatData<'_>: |this, w| GlobalIndex::format(*this, w);
    StringFormatData<'_>: |this, w| String::format(*this, w);
    StrtabStringFormatData<'_>: |this, w| StrtabString::format(*this, w);
    ConstantFormatData<'_>: |this, w| Constant::format(this, w);
    ValueFormatData<'_>: |this, w| Value::format(this, w);
    MetadataStringFormatData<'_>: |this, w| MetadataString::format(this, w);
    MetadataDIFlags: |this, w| this.format(w);
    MetadataSubprogramDISPFlags: |this, w| this.format(w);
    MetadataFormatterFormatData<'_>: |this, w| MetadataFormatter::format(this, w);
}

/// Zig's `{s}` of a byte slice, through `from_utf8_lossy` (see `PORTING.md`).
fn lossy(bytes: &[u8]) -> std::borrow::Cow<'_, str> {
    std::string::String::from_utf8_lossy(bytes)
}

/// gleamx fix: `if (line == 0) null else line`, the `line:` field of
/// `DICompositeType` and `DIDerivedType`, which LLVM leaves out when it is 0.
fn line_unless_zero(line: u32) -> MetadataFormatterFmtNode<'static> {
    match line {
        0 => MetadataFormatterFmtNode::Null,
        line => MetadataFormatterFmtNode::Int(line as u64),
    }
}

impl Builder {
    /// `dump`: prints the module to stderr, ignoring errors. Upstream's `io`
    /// parameter is dropped.
    // zig: Builder.zig:10918 dump
    pub fn dump(&mut self) {
        let mut stderr = std::io::stderr().lock();
        let _ = self.print_to_file(&mut stderr);
    }

    /// `printToFilePath`: prints the module to the file at `path`, creating it.
    /// Upstream's `io`/`dir` parameters become a path relative to the current
    /// directory.
    // zig: Builder.zig:10924 printToFilePath
    pub fn print_to_file_path(&mut self, path: &std::path::Path) -> std::io::Result<()> {
        let mut file = std::fs::File::create(path)?;
        self.print_to_file(&mut file)
    }

    /// `printToFile`: prints the module to `file` through a buffered writer.
    /// The Rust port renders the whole module into memory, then writes it.
    // zig: Builder.zig:10931 printToFile
    pub fn print_to_file(&mut self, file: &mut dyn std::io::Write) -> std::io::Result<()> {
        let mut text = std::string::String::new();
        self.print(&mut text).map_err(std::io::Error::other)?;
        file.write_all(text.as_bytes())?;
        file.flush()
    }

    /// `print`: writes the module as textual LLVM IR.
    // zig: Builder.zig:10937 print
    pub fn print<W: std::fmt::Write + ?Sized>(&mut self, w: &mut W) -> std::fmt::Result {
        // gleamx fix: unnamed globals print with the numbers LLVM gives them.
        // The `defer` that resets `print_global_slots` is the reset after
        // `print_module`, which holds the rest of `print`.
        self.print_global_slots = self.number_unnamed_globals();
        let result = self.print_module(w);
        self.print_global_slots = Vec::new();
        result
    }

    /// The body of `print` after the gleamx fix that numbers unnamed globals.
    fn print_module<W: std::fmt::Write + ?Sized>(&mut self, w: &mut W) -> std::fmt::Result {
        use FunctionInstructionTag as T;

        let mut need_newline = false;
        let metadata_formatter = MetadataFormatter::default();

        let no_flags = FormatFlags::default();
        let percent = FormatFlags {
            percent: true,
            ..FormatFlags::default()
        };

        if self.source_filename != String::NONE
            || self.data_layout.string_repr != String::NONE
            || self.target_triple != String::NONE
        {
            separate_section(&mut need_newline, w)?;
            if self.source_filename != String::NONE {
                put!(
                    w;
                    "; ModuleID = '",
                    lossy(self.source_filename.slice(self).unwrap()),
                    "'\nsource_filename = ",
                    self.source_filename.fmt_q(self),
                    "\n",
                )?;
            }
            if self.data_layout.string_repr != String::NONE {
                put!(w; "target datalayout = ", self.data_layout.string_repr.fmt_q(self), "\n")?;
            }
            if self.target_triple != String::NONE {
                put!(w; "target triple = ", self.target_triple.fmt_q(self), "\n")?;
            }
        }

        if !self.module_asm.is_empty() {
            separate_section(&mut need_newline, w)?;
            // `std.mem.tokenizeScalar(u8, self.module_asm.items, '\n')`
            for line in self
                .module_asm
                .split(|&byte| byte == b'\n')
                .filter(|line| !line.is_empty())
            {
                w.write_str("module asm ")?;
                Builder::print_escaped_string(line, QuoteBehavior::AlwaysQuote, w)?;
                w.write_char('\n')?;
            }
        }

        if !self.types.is_empty() {
            separate_section(&mut need_newline, w)?;
            for (id, ty) in &self.types {
                put!(
                    w;
                    "%",
                    id.fmt(self),
                    " = type ",
                    ty.fmt(self, TypeFormatDataMode::Default),
                    "\n",
                )?;
            }
        }

        // zig: reference/Builder.zig:11632 print (Roc addition)
        if !self.comdats.is_empty() {
            separate_section(&mut need_newline, w)?;
            for comdat in &self.comdats {
                put!(
                    w;
                    "$",
                    comdat
                        .name
                        .fmt(self, Some(QuoteBehavior::QuoteUnlessValidIdentifier)),
                    " = comdat ",
                    comdat.selection_kind.name(),
                    "\n",
                )?;
            }
        }

        if !self.variables.is_empty() {
            separate_section(&mut need_newline, w)?;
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
                let global = *variable.global.ptr_const(self);
                metadata_formatter.need_comma.set(true);
                put!(
                    w;
                    variable.global.fmt(self),
                    " =",
                    Linkage::fmt_optional(
                        if global.linkage == Linkage::External && variable.init != Constant::NO_INIT
                        {
                            None
                        } else {
                            Some(global.linkage)
                        }
                    ),
                    global.preemption,
                    global.visibility,
                    global.dll_storage_class,
                    variable.thread_local.fmt(b" "),
                    global.unnamed_addr,
                    global.addr_space.fmt(b" "),
                    global.externally_initialized,
                    " ",
                    variable.mutability.name(),
                    " ",
                    global.type_.fmt(self, TypeFormatDataMode::Percent),
                )?;
                put!(
                    w;
                    variable.init.fmt(
                        self,
                        FormatFlags {
                            space: true,
                            ..FormatFlags::default()
                        }
                    ),
                )?;
                if variable.section != String::NONE {
                    put!(w; ", section ", variable.section.fmt_q(self))?;
                }
                // gleamx fix: upstream never printed the partition.
                if global.partition != String::NONE {
                    put!(w; ", partition ", global.partition.fmt_q(self))?;
                }
                // zig: reference/Builder.zig:11676 print (Roc addition)
                self.print_comdat(variable.comdat, variable.global, b", ", w)?;
                put!(w; variable.alignment.fmt(b", "))?;
                put!(
                    w;
                    metadata_formatter.fmt(
                        self,
                        b"!dbg ",
                        MetadataFormatterFmtNode::MetadataOptional(global.dbg),
                        None
                    ),
                    "\n",
                )?;
            }
        }

        if !self.aliases.is_empty() {
            separate_section(&mut need_newline, w)?;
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
                let global = *alias.global.ptr_const(self);
                metadata_formatter.need_comma.set(true);
                put!(
                    w;
                    alias.global.fmt(self),
                    " =",
                    global.linkage,
                    global.preemption,
                    global.visibility,
                    global.dll_storage_class,
                    alias.thread_local.fmt(b" "),
                    global.unnamed_addr,
                    " alias ",
                    global.type_.fmt(self, TypeFormatDataMode::Percent),
                    ", ",
                )?;
                put!(w; alias.aliasee.fmt(self, percent))?;
                // gleamx fix: upstream never printed the partition.
                if global.partition != String::NONE {
                    put!(w; ", partition ", global.partition.fmt_q(self))?;
                }
                put!(
                    w;
                    metadata_formatter.fmt(
                        self,
                        b"!dbg ",
                        MetadataFormatterFmtNode::MetadataOptional(global.dbg),
                        None
                    ),
                    "\n",
                )?;
            }
        }

        let mut attribute_groups: IndexMap<Attributes, ()> = IndexMap::default();

        for function_i in 0..self.functions.len() {
            // Skip the function if its global has been repurposed for something else.
            match self.functions[function_i].global.ptr_const(self).kind {
                GlobalKind::Function(f) => {
                    if f.0 as usize != function_i {
                        continue;
                    }
                }
                _ => continue,
            }
            separate_section(&mut need_newline, w)?;
            let function_index = FunctionIndex(u32::try_from(function_i).unwrap());
            // Upstream copies the `Function` struct (its slices still point into
            // the builder); formatting values needs `&mut Builder`, so the
            // function is read through `self.functions[function_i]` each time
            // instead. Printing never changes a self.functions[function_i].
            let global = *self.functions[function_i].global.ptr_const(self);
            let params = global.type_.function_parameters(self);
            let params_len = params.len();
            let function_attributes = self.functions[function_i].attributes.func(self);
            if function_attributes != Attributes::NONE {
                put!(
                    w;
                    "; Function Attrs:",
                    function_attributes.fmt(self, AttributesFormatDataFlags::default()),
                    "\n",
                )?;
            }
            put!(
                w;
                if !self.functions[function_i].instructions.is_empty() {
                    "define"
                } else {
                    "declare"
                },
                global.linkage,
                global.preemption,
                global.visibility,
                global.dll_storage_class,
                self.functions[function_i].call_conv,
                self.functions[function_i]
                    .attributes
                    .ret(self)
                    .fmt(self, AttributesFormatDataFlags::default()),
                " ",
                global
                    .type_
                    .function_return(self)
                    .fmt(self, TypeFormatDataMode::Percent),
                " ",
                self.functions[function_i].global.fmt(self),
                "(",
            )?;
            for (arg, param) in params.iter().enumerate() {
                if arg > 0 {
                    w.write_str(", ")?;
                }
                put!(
                    w;
                    param.fmt(self, TypeFormatDataMode::Percent),
                    self.functions[function_i]
                        .attributes
                        .param(arg, self)
                        .fmt(self, AttributesFormatDataFlags::default()),
                )?;
                if !self.functions[function_i].instructions.is_empty() {
                    put!(
                        w;
                        " ",
                        self.functions[function_i].arg(u32::try_from(arg).unwrap()).fmt(
                            function_index,
                            self,
                            no_flags
                        ),
                    )?;
                } else {
                    put!(w; " %", arg)?;
                }
            }
            match global.type_.function_kind(self) {
                TypeFunctionKind::Normal => {}
                TypeFunctionKind::Vararg => {
                    if params_len > 0 {
                        w.write_str(", ")?;
                    }
                    w.write_str("...")?;
                }
            }
            put!(w; ")", global.unnamed_addr, global.addr_space.fmt(b" "))?;
            if function_attributes != Attributes::NONE {
                put!(w; " #", attribute_groups.insert_full(function_attributes, ()).0)?;
            }
            {
                metadata_formatter.need_comma.set(false);
                if self.functions[function_i].section != String::NONE {
                    put!(w; " section ", self.functions[function_i].section.fmt_q(self))?;
                }
                // gleamx fix: upstream never printed the partition.
                if global.partition != String::NONE {
                    put!(w; " partition ", global.partition.fmt_q(self))?;
                }
                // zig: reference/Builder.zig:11787 print (Roc addition)
                self.print_comdat(
                    self.functions[function_i].comdat,
                    self.functions[function_i].global,
                    b" ",
                    w,
                )?;
                put!(w; self.functions[function_i].alignment.fmt(b" "))?;
                put!(
                    w;
                    metadata_formatter.fmt(
                        self,
                        b" !dbg ",
                        MetadataFormatterFmtNode::MetadataOptional(global.dbg),
                        None
                    ),
                )?;
            }
            if !self.functions[function_i].instructions.is_empty() {
                // Zig: `undefined` until the first block.
                let mut block_incoming_len: u32 = 0;
                w.write_str(" {\n")?;
                let mut maybe_dbg_index: Option<u32> = None;
                for instruction_i in params_len..self.functions[function_i].instructions.len() {
                    let instruction_index =
                        FunctionInstructionIndex(u32::try_from(instruction_i).unwrap());
                    let instruction = self.functions[function_i].instructions[instruction_i];
                    if let Some(debug_location) = self.functions[function_i]
                        .debug_locations
                        .get(&instruction_index)
                        .copied()
                    {
                        match debug_location {
                            DebugLocation::NoLocation => maybe_dbg_index = None,
                            DebugLocation::Location(location) => {
                                let (index, _) = metadata_formatter.map.borrow_mut().insert_full(
                                    MetadataFormatterMapKey::DebugLocation(location),
                                    (),
                                );
                                maybe_dbg_index = Some(u32::try_from(index).unwrap());
                            }
                        }
                    }
                    let name = instruction_index.name(&self.functions[function_i]);
                    let tag = instruction.tag;
                    match tag {
                        T::Add
                        | T::AddNsw
                        | T::AddNuw
                        | T::AddNuwNsw
                        | T::And
                        | T::Ashr
                        | T::AshrExact
                        | T::Fadd
                        | T::FaddFast
                        | T::FcmpFalse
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
                        | T::Fdiv
                        | T::FdivFast
                        | T::Fmul
                        | T::FmulFast
                        | T::Frem
                        | T::FremFast
                        | T::Fsub
                        | T::FsubFast
                        | T::IcmpEq
                        | T::IcmpNe
                        | T::IcmpSge
                        | T::IcmpSgt
                        | T::IcmpSle
                        | T::IcmpSlt
                        | T::IcmpUge
                        | T::IcmpUgt
                        | T::IcmpUle
                        | T::IcmpUlt
                        | T::Lshr
                        | T::LshrExact
                        | T::Mul
                        | T::MulNsw
                        | T::MulNuw
                        | T::MulNuwNsw
                        | T::Or
                        | T::Sdiv
                        | T::SdivExact
                        | T::Srem
                        | T::Shl
                        | T::ShlNsw
                        | T::ShlNuw
                        | T::ShlNuwNsw
                        | T::Sub
                        | T::SubNsw
                        | T::SubNuw
                        | T::SubNuwNsw
                        | T::Udiv
                        | T::UdivExact
                        | T::Urem
                        | T::Xor => {
                            let extra = self.functions[function_i]
                                .extra_data::<FunctionInstructionBinary>(instruction.data);
                            put!(w; "  %", name.fmt(self), " = ", tag.name(), " ")?;
                            put!(w; extra.lhs.fmt(function_index, self, percent), ", ")?;
                            put!(w; extra.rhs.fmt(function_index, self, no_flags))?;
                        }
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
                            let extra = self.functions[function_i]
                                .extra_data::<FunctionInstructionCast>(instruction.data);
                            put!(w; "  %", name.fmt(self), " = ", tag.name(), " ")?;
                            put!(w; extra.val.fmt(function_index, self, percent))?;
                            put!(w; " to ", extra.type_.fmt(self, TypeFormatDataMode::Percent))?;
                        }
                        T::Alloca | T::AllocaInalloca => {
                            let extra = self.functions[function_i]
                                .extra_data::<FunctionInstructionAlloca>(instruction.data);
                            put!(
                                w;
                                "  %",
                                name.fmt(self),
                                " = ",
                                tag.name(),
                                " ",
                                extra.type_.fmt(self, TypeFormatDataMode::Percent),
                            )?;
                            put!(
                                w;
                                match extra.len {
                                    Value::ONE => Value::NONE,
                                    _ => extra.len,
                                }
                                .fmt(
                                    function_index,
                                    self,
                                    FormatFlags {
                                        comma: true,
                                        percent: true,
                                        ..FormatFlags::default()
                                    }
                                ),
                            )?;
                            put!(
                                w;
                                extra.info.alignment.fmt(b", "),
                                extra.info.addr_space.fmt(b", "),
                            )?;
                        }
                        T::Arg => unreachable!(),
                        T::Atomicrmw => {
                            let extra = self.functions[function_i]
                                .extra_data::<FunctionInstructionAtomicRmw>(instruction.data);
                            put!(
                                w;
                                "  %",
                                name.fmt(self),
                                " = ",
                                tag.name(),
                                extra.info.access_kind.fmt(b" "),
                                " ",
                                extra.info.atomic_rmw_operation.name(),
                                " ",
                            )?;
                            put!(w; extra.ptr.fmt(function_index, self, percent), ", ")?;
                            put!(w; extra.val.fmt(function_index, self, percent))?;
                            put!(
                                w;
                                extra.info.sync_scope.fmt(b" "),
                                extra.info.success_ordering.fmt(b" "),
                                extra.info.alignment.fmt(b", "),
                            )?;
                        }
                        T::Block => {
                            block_incoming_len = instruction.data;
                            if instruction_index.0 as usize > params_len {
                                w.write_char('\n')?;
                            }
                            put!(w; name.fmt(self), ":\n")?;
                            continue;
                        }
                        T::Br => {
                            let target = WipFunctionBlockIndex(instruction.data);
                            put!(w; "  ", tag.name(), " ")?;
                            put!(w; target.to_inst(&self.functions[function_i]).fmt(function_index, self, percent))?;
                        }
                        T::BrCond => {
                            let extra = self.functions[function_i]
                                .extra_data::<FunctionInstructionBrCond>(instruction.data);
                            put!(w; "  br ", extra.cond.fmt(function_index, self, percent), ", ")?;
                            put!(
                                w;
                                extra
                                    .then
                                    .to_inst(&self.functions[function_i])
                                    .fmt(function_index, self, percent),
                                ", ",
                            )?;
                            put!(
                                w;
                                extra
                                    .else_
                                    .to_inst(&self.functions[function_i])
                                    .fmt(function_index, self, percent),
                            )?;
                            metadata_formatter.need_comma.set(true);
                            match extra.weights {
                                FunctionInstructionBrCondWeights::NONE => {}
                                FunctionInstructionBrCondWeights::UNPREDICTABLE => {
                                    w.write_str(", !unpredictable !{}")?
                                }
                                // gleamx fix: the formatter writes the ", "
                                // itself (`need_comma`); a ", " in the prefix
                                // doubled it.
                                weights => put!(
                                    w;
                                    metadata_formatter.fmt(
                                        self,
                                        b"!prof ",
                                        MetadataFormatterFmtNode::Metadata(weights.to_metadata()),
                                        None
                                    ),
                                )?,
                            }
                        }
                        T::Call
                        | T::CallFast
                        | T::MusttailCall
                        | T::MusttailCallFast
                        | T::NotailCall
                        | T::NotailCallFast
                        | T::TailCall
                        | T::TailCallFast => {
                            let mut extra = self.functions[function_i]
                                .extra_data_trail::<FunctionInstructionCall>(instruction.data);
                            let args: Vec<Value> = extra
                                .trail
                                .next(extra.data.args_len, &self.functions[function_i]);
                            w.write_str("  ")?;
                            let ret_ty = extra.data.ty.function_return(self);
                            match ret_ty {
                                Type::VOID => {}
                                Type::NONE => unreachable!(),
                                _ => put!(w; "%", name.fmt(self), " = ")?,
                            }
                            let callee_addr_space = extra
                                .data
                                .callee
                                .type_of(function_index, self)
                                .pointer_addr_space(self);
                            put!(
                                w;
                                tag.name(),
                                extra.data.info.call_conv,
                                extra
                                    .data
                                    .attributes
                                    .ret(self)
                                    .fmt(self, AttributesFormatDataFlags::default()),
                                callee_addr_space,
                                " ",
                                match extra.data.ty.function_kind(self) {
                                    TypeFunctionKind::Normal => ret_ty,
                                    TypeFunctionKind::Vararg => extra.data.ty,
                                }
                                .fmt(self, TypeFormatDataMode::Percent),
                                " ",
                            )?;
                            put!(w; extra.data.callee.fmt(function_index, self, no_flags), "(")?;
                            for (arg_index, &arg) in args.iter().enumerate() {
                                if arg_index > 0 {
                                    w.write_str(", ")?;
                                }
                                metadata_formatter.need_comma.set(false);
                                let arg_ty = arg.type_of(function_index, self);
                                put!(
                                    w;
                                    arg_ty.fmt(self, TypeFormatDataMode::Percent),
                                    extra
                                        .data
                                        .attributes
                                        .param(arg_index, self)
                                        .fmt(self, AttributesFormatDataFlags::default()),
                                )?;
                                put!(
                                    w;
                                    metadata_formatter.fmt_local(self, b" ", arg, function_index),
                                )?;
                            }
                            w.write_char(')')?;
                            if extra.data.info.has_op_bundle_cold {
                                w.write_str(" [ \"cold\"() ]")?;
                            }
                            let call_function_attributes = extra.data.attributes.func(self);
                            if call_function_attributes != Attributes::NONE {
                                put!(
                                    w;
                                    " #",
                                    attribute_groups.insert_full(call_function_attributes, ()).0,
                                )?;
                            }
                        }
                        T::Cmpxchg | T::CmpxchgWeak => {
                            let extra = self.functions[function_i]
                                .extra_data::<FunctionInstructionCmpXchg>(instruction.data);
                            put!(
                                w;
                                "  %",
                                name.fmt(self),
                                " = ",
                                tag.name(),
                                extra.info.access_kind.fmt(b" "),
                                " ",
                            )?;
                            put!(w; extra.ptr.fmt(function_index, self, percent), ", ")?;
                            put!(w; extra.cmp.fmt(function_index, self, percent), ", ")?;
                            put!(w; extra.new.fmt(function_index, self, percent))?;
                            put!(
                                w;
                                extra.info.sync_scope.fmt(b" "),
                                extra.info.success_ordering.fmt(b" "),
                                extra.info.failure_ordering.fmt(b" "),
                                extra.info.alignment.fmt(b", "),
                            )?;
                        }
                        T::Extractelement => {
                            let extra = self.functions[function_i]
                                .extra_data::<FunctionInstructionExtractElement>(instruction.data);
                            put!(w; "  %", name.fmt(self), " = ", tag.name(), " ")?;
                            put!(w; extra.val.fmt(function_index, self, percent), ", ")?;
                            put!(w; extra.index.fmt(function_index, self, percent))?;
                        }
                        T::Extractvalue => {
                            let mut extra = self.functions[function_i]
                                .extra_data_trail::<FunctionInstructionExtractValue>(
                                instruction.data,
                            );
                            let indices: Vec<u32> = extra
                                .trail
                                .next(extra.data.indices_len, &self.functions[function_i]);
                            put!(w; "  %", name.fmt(self), " = ", tag.name(), " ")?;
                            put!(w; extra.data.val.fmt(function_index, self, percent))?;
                            for index in indices {
                                put!(w; ", ", index)?;
                            }
                        }
                        T::Fence => {
                            let info = MemoryAccessInfo::from_bits(instruction.data);
                            put!(
                                w;
                                "  ",
                                tag.name(),
                                info.sync_scope.fmt(b" "),
                                info.success_ordering.fmt(b" "),
                            )?;
                        }
                        // gleamx fix: `freeze` prints like `fneg`: `%r = freeze <ty> <val>`.
                        T::Fneg | T::FnegFast | T::Freeze => {
                            let val = Value(instruction.data);
                            put!(w; "  %", name.fmt(self), " = ", tag.name(), " ")?;
                            put!(w; val.fmt(function_index, self, percent))?;
                        }
                        T::Getelementptr | T::GetelementptrInbounds => {
                            let mut extra = self.functions[function_i]
                                .extra_data_trail::<FunctionInstructionGetElementPtr>(
                                instruction.data,
                            );
                            let indices: Vec<Value> = extra
                                .trail
                                .next(extra.data.indices_len, &self.functions[function_i]);
                            put!(
                                w;
                                "  %",
                                name.fmt(self),
                                " = ",
                                tag.name(),
                                " ",
                                extra.data.type_.fmt(self, TypeFormatDataMode::Percent),
                                ", ",
                            )?;
                            put!(w; extra.data.base.fmt(function_index, self, percent))?;
                            for index in indices {
                                put!(w; ", ", index.fmt(function_index, self, percent))?;
                            }
                        }
                        T::Indirectbr => {
                            let mut extra = self.functions[function_i]
                                .extra_data_trail::<FunctionInstructionIndirectBr>(
                                    instruction.data,
                                );
                            let targets: Vec<FunctionBlockIndex> = extra
                                .trail
                                .next(extra.data.targets_len, &self.functions[function_i]);
                            put!(w; "  ", tag.name(), " ")?;
                            put!(w; extra.data.addr.fmt(function_index, self, percent), ", [")?;
                            for (target_index, target) in targets.into_iter().enumerate() {
                                if target_index > 0 {
                                    w.write_str(", ")?;
                                }
                                put!(
                                    w;
                                    target.to_inst(&self.functions[function_i]).fmt(function_index, self, percent),
                                )?;
                            }
                            w.write_char(']')?;
                        }
                        T::Insertelement => {
                            let extra = self.functions[function_i]
                                .extra_data::<FunctionInstructionInsertElement>(instruction.data);
                            put!(w; "  %", name.fmt(self), " = ", tag.name(), " ")?;
                            put!(w; extra.val.fmt(function_index, self, percent), ", ")?;
                            put!(w; extra.elem.fmt(function_index, self, percent), ", ")?;
                            put!(w; extra.index.fmt(function_index, self, percent))?;
                        }
                        T::Insertvalue => {
                            let mut extra = self.functions[function_i]
                                .extra_data_trail::<FunctionInstructionInsertValue>(
                                instruction.data,
                            );
                            let indices: Vec<u32> = extra
                                .trail
                                .next(extra.data.indices_len, &self.functions[function_i]);
                            put!(w; "  %", name.fmt(self), " = ", tag.name(), " ")?;
                            put!(w; extra.data.val.fmt(function_index, self, percent), ", ")?;
                            put!(w; extra.data.elem.fmt(function_index, self, percent))?;
                            for index in indices {
                                put!(w; ", ", index)?;
                            }
                        }
                        T::Load | T::LoadAtomic => {
                            let extra = self.functions[function_i]
                                .extra_data::<FunctionInstructionLoad>(instruction.data);
                            put!(
                                w;
                                "  %",
                                name.fmt(self),
                                " = ",
                                tag.name(),
                                extra.info.access_kind.fmt(b" "),
                                " ",
                                extra.type_.fmt(self, TypeFormatDataMode::Percent),
                                ", ",
                            )?;
                            put!(w; extra.ptr.fmt(function_index, self, percent))?;
                            put!(
                                w;
                                extra.info.sync_scope.fmt(b" "),
                                extra.info.success_ordering.fmt(b" "),
                                extra.info.alignment.fmt(b", "),
                            )?;
                        }
                        T::Phi | T::PhiFast => {
                            let mut extra = self.functions[function_i]
                                .extra_data_trail::<FunctionInstructionPhi>(instruction.data);
                            let vals: Vec<Value> = extra
                                .trail
                                .next(block_incoming_len, &self.functions[function_i]);
                            let blocks: Vec<FunctionBlockIndex> = extra
                                .trail
                                .next(block_incoming_len, &self.functions[function_i]);
                            let ty = vals[0].type_of(function_index, self);
                            put!(
                                w;
                                "  %",
                                name.fmt(self),
                                " = ",
                                tag.name(),
                                " ",
                                ty.fmt(self, TypeFormatDataMode::Percent),
                                " ",
                            )?;
                            for (incoming_index, (incoming_val, incoming_block)) in
                                vals.into_iter().zip(blocks).enumerate()
                            {
                                if incoming_index > 0 {
                                    w.write_str(", ")?;
                                }
                                put!(
                                    w;
                                    "[ ",
                                    incoming_val.fmt(function_index, self, no_flags),
                                    ", ",
                                )?;
                                put!(
                                    w;
                                    incoming_block.to_inst(&self.functions[function_i]).fmt(
                                        function_index,
                                        self,
                                        no_flags
                                    ),
                                    " ]",
                                )?;
                            }
                        }
                        T::Ret => {
                            let val = Value(instruction.data);
                            put!(w; "  ", tag.name(), " ")?;
                            put!(w; val.fmt(function_index, self, percent))?;
                        }
                        T::RetVoid | T::Unreachable => put!(w; "  ", tag.name())?,
                        T::Select | T::SelectFast => {
                            let extra = self.functions[function_i]
                                .extra_data::<FunctionInstructionSelect>(instruction.data);
                            put!(w; "  %", name.fmt(self), " = ", tag.name(), " ")?;
                            put!(w; extra.cond.fmt(function_index, self, percent), ", ")?;
                            put!(w; extra.lhs.fmt(function_index, self, percent), ", ")?;
                            put!(w; extra.rhs.fmt(function_index, self, percent))?;
                        }
                        T::Shufflevector => {
                            let extra = self.functions[function_i]
                                .extra_data::<FunctionInstructionShuffleVector>(instruction.data);
                            put!(w; "  %", name.fmt(self), " = ", tag.name(), " ")?;
                            put!(w; extra.lhs.fmt(function_index, self, percent), ", ")?;
                            put!(w; extra.rhs.fmt(function_index, self, percent), ", ")?;
                            put!(w; extra.mask.fmt(function_index, self, percent))?;
                        }
                        T::Store | T::StoreAtomic => {
                            let extra = self.functions[function_i]
                                .extra_data::<FunctionInstructionStore>(instruction.data);
                            put!(w; "  ", tag.name(), extra.info.access_kind.fmt(b" "), " ")?;
                            put!(w; extra.val.fmt(function_index, self, percent), ", ")?;
                            put!(w; extra.ptr.fmt(function_index, self, percent))?;
                            put!(
                                w;
                                extra.info.sync_scope.fmt(b" "),
                                extra.info.success_ordering.fmt(b" "),
                                extra.info.alignment.fmt(b", "),
                            )?;
                        }
                        T::Switch => {
                            let mut extra = self.functions[function_i]
                                .extra_data_trail::<FunctionInstructionSwitch>(instruction.data);
                            let vals: Vec<Constant> = extra
                                .trail
                                .next(extra.data.cases_len, &self.functions[function_i]);
                            let blocks: Vec<FunctionBlockIndex> = extra
                                .trail
                                .next(extra.data.cases_len, &self.functions[function_i]);
                            put!(w; "  ", tag.name(), " ")?;
                            put!(w; extra.data.val.fmt(function_index, self, percent), ", ")?;
                            put!(
                                w;
                                extra.data.default.to_inst(&self.functions[function_i]).fmt(
                                    function_index,
                                    self,
                                    percent
                                ),
                                " [\n",
                            )?;
                            for (case_val, case_block) in vals.into_iter().zip(blocks) {
                                put!(w; "    ", case_val.fmt(self, percent), ", ")?;
                                put!(
                                    w;
                                    case_block.to_inst(&self.functions[function_i]).fmt(
                                        function_index,
                                        self,
                                        percent
                                    ),
                                    "\n",
                                )?;
                            }
                            w.write_str("  ]")?;
                            metadata_formatter.need_comma.set(true);
                            match extra.data.weights {
                                FunctionInstructionBrCondWeights::NONE => {}
                                // gleamx fix: metadata attachments follow the
                                // instruction after a comma (`], !unpredictable !{}`).
                                FunctionInstructionBrCondWeights::UNPREDICTABLE => {
                                    w.write_str(", !unpredictable !{}")?
                                }
                                weights => put!(
                                    w;
                                    metadata_formatter.fmt(
                                        self,
                                        b"!prof ",
                                        MetadataFormatterFmtNode::Metadata(weights.to_metadata()),
                                        None
                                    ),
                                )?,
                            }
                        }
                        T::VaArg => {
                            let extra = self.functions[function_i]
                                .extra_data::<FunctionInstructionVaArg>(instruction.data);
                            put!(w; "  %", name.fmt(self), " = ", tag.name(), " ")?;
                            put!(w; extra.list.fmt(function_index, self, percent))?;
                            put!(w; ", ", extra.type_.fmt(self, TypeFormatDataMode::Percent))?;
                        }
                    }

                    if let Some(dbg_index) = maybe_dbg_index {
                        w.write_str(", !dbg !")?;
                        write_int(w, dbg_index)?;
                    }
                    w.write_char('\n')?;
                }
                w.write_char('}')?;
            }
            w.write_char('\n')?;
        }

        if !attribute_groups.is_empty() {
            separate_section(&mut need_newline, w)?;
            for (attribute_group_index, attribute_group) in attribute_groups.keys().enumerate() {
                put!(
                    w;
                    "attributes #",
                    attribute_group_index,
                    " = {",
                    attribute_group.fmt(
                        self,
                        AttributesFormatDataFlags {
                            pound: true,
                            quote: true,
                        }
                    ),
                    " }\n",
                )?;
            }
        }

        if !self.metadata_named.is_empty() {
            separate_section(&mut need_newline, w)?;
            for named_i in 0..self.metadata_named.len() {
                let (&name, &data) = self.metadata_named.get_index(named_i).unwrap();
                let elements: Vec<Metadata> = self.metadata_extra[data.index as usize..]
                    [..data.len as usize]
                    .iter()
                    .map(|&word| Metadata::from_bits(word))
                    .collect();
                w.write_char('!')?;
                // gleamx fix: LLVM has no quoted form for named metadata names
                // (`!"name"` is a parse error); it escapes them instead.
                Builder::print_metadata_identifier(name.slice(self).unwrap(), w)?;
                w.write_str(" = !{")?;
                metadata_formatter.need_comma.set(false);
                for element in elements {
                    put!(
                        w;
                        metadata_formatter.fmt(
                            self,
                            b"",
                            MetadataFormatterFmtNode::Metadata(element),
                            None
                        ),
                    )?;
                }
                w.write_str("}\n")?;
            }
        }

        if !metadata_formatter.map.borrow().is_empty() {
            separate_section(&mut need_newline, w)?;
            let mut metadata_index: usize = 0;
            while metadata_index < metadata_formatter.map.borrow().len() {
                w.write_char('!')?;
                write_int(w, metadata_index)?;
                w.write_str(" = ")?;
                metadata_formatter.need_comma.set(false);

                let key = *metadata_formatter
                    .map
                    .borrow()
                    .get_index(metadata_index)
                    .unwrap()
                    .0;
                metadata_index += 1;
                self.print_metadata_map_entry(&metadata_formatter, key, w)?;
            }
        }
        Ok(())
    }

    /// One iteration of the loop over `metadata_formatter.map` at the end of
    /// `print`: the definition of metadata node `key`, after its `!N = `.
    fn print_metadata_map_entry<W: std::fmt::Write + ?Sized>(
        &mut self,
        metadata_formatter: &MetadataFormatter,
        key: MetadataFormatterMapKey,
        w: &mut W,
    ) -> std::fmt::Result {
        use MetadataFormatterFmtNode as N;
        use MetadataFormatterSpecializedDistinct::{Bang, DistinctBang};
        use MetadataFormatterSpecializedNode as S;

        let metadata_item = match key {
            MetadataFormatterMapKey::DebugLocation(location) => {
                return metadata_formatter.specialized(
                    self,
                    Bang,
                    S::DILocation,
                    &[
                        ("line", N::Int(location.line as u64)),
                        ("column", N::Int(location.column as u64)),
                        ("scope", N::MetadataOptional(location.scope)),
                        ("inlinedAt", N::MetadataOptional(location.inlined_at)),
                        ("isImplicitCode", N::Bool(false)),
                    ],
                    w,
                );
            }
            MetadataFormatterMapKey::Metadata(metadata) => metadata.item(self),
        };

        match metadata_item.tag {
            MetadataTag::Expression | MetadataTag::Constant => unreachable!(),
            MetadataTag::File => {
                let extra = self.metadata_extra_data::<MetadataFile>(metadata_item.data);
                metadata_formatter.specialized(
                    self,
                    Bang,
                    S::DIFile,
                    &[
                        ("filename", N::StringOptional(extra.filename)),
                        ("directory", N::StringOptional(extra.directory)),
                        ("checksumkind", N::Null),
                        ("checksum", N::Null),
                        ("source", N::Null),
                    ],
                    w,
                )
            }
            kind @ (MetadataTag::CompileUnit | MetadataTag::CompileUnitOptimized) => {
                let extra = self.metadata_extra_data::<MetadataCompileUnit>(metadata_item.data);
                // zig: reference/Builder.zig:12366 print (Roc addition)
                // Upstream prints `DW_LANG_C99`; any other language code is
                // printed as a decimal integer, which LLVM also accepts.
                let language_buf;
                let language: &[u8] = if self.dwarf_source_language == DW_LANG_C99 {
                    b"DW_LANG_C99"
                } else {
                    language_buf = self.dwarf_source_language.to_string();
                    language_buf.as_bytes()
                };
                metadata_formatter.specialized(
                    self,
                    DistinctBang,
                    S::DICompileUnit,
                    &[
                        ("language", N::Raw(language)),
                        ("file", N::MetadataOptional(extra.file)),
                        ("producer", N::StringOptional(extra.producer)),
                        (
                            "isOptimized",
                            N::Bool(match kind {
                                MetadataTag::CompileUnit => false,
                                MetadataTag::CompileUnitOptimized => true,
                                _ => unreachable!(),
                            }),
                        ),
                        ("flags", N::Null),
                        ("runtimeVersion", N::Int(0)),
                        ("splitDebugFilename", N::Null),
                        ("emissionKind", N::Raw(b"FullDebug")),
                        ("enums", N::MetadataOptional(extra.enums)),
                        ("retainedTypes", N::Null),
                        ("globals", N::MetadataOptional(extra.globals)),
                        ("imports", N::Null),
                        ("macros", N::Null),
                        ("dwoId", N::Null),
                        ("splitDebugInlining", N::Bool(false)),
                        ("debugInfoForProfiling", N::Null),
                        ("nameTableKind", N::Null),
                        ("rangesBaseAddress", N::Null),
                        ("sysroot", N::Null),
                        ("sdk", N::Null),
                    ],
                    w,
                )
            }
            kind @ (MetadataTag::Subprogram
            | MetadataTag::SubprogramLocal
            | MetadataTag::SubprogramDefinition
            | MetadataTag::SubprogramLocalDefinition
            | MetadataTag::SubprogramOptimized
            | MetadataTag::SubprogramOptimizedLocal
            | MetadataTag::SubprogramOptimizedDefinition
            | MetadataTag::SubprogramOptimizedLocalDefinition) => {
                let extra = self.metadata_extra_data::<MetadataSubprogram>(metadata_item.data);
                // `@as(u3, @intCast(kind - .subprogram)) << 2` as `DISPFlags`.
                let sp_flags = MetadataSubprogramDISPFlags::from_bits(
                    ((kind as u32 - MetadataTag::Subprogram as u32) & 0b111) << 2,
                );
                metadata_formatter.specialized(
                    self,
                    DistinctBang,
                    S::DISubprogram,
                    &[
                        ("name", N::StringOptional(extra.name)),
                        ("linkageName", N::StringOptional(extra.linkage_name)),
                        ("scope", N::MetadataOptional(extra.file)),
                        ("file", N::MetadataOptional(extra.file)),
                        ("line", N::Int(extra.line as u64)),
                        ("type", N::MetadataOptional(extra.ty)),
                        ("scopeLine", N::Int(extra.scope_line as u64)),
                        ("containingType", N::Null),
                        ("virtualIndex", N::Null),
                        ("thisAdjustment", N::Null),
                        ("flags", N::DiFlags(extra.di_flags)),
                        ("spFlags", N::SpFlags(sp_flags)),
                        ("unit", N::MetadataOptional(extra.compile_unit)),
                        ("templateParams", N::Null),
                        ("declaration", N::Null),
                        ("retainedNodes", N::Null),
                        ("thrownTypes", N::Null),
                        ("annotations", N::Null),
                        ("targetFuncName", N::Null),
                    ],
                    w,
                )
            }
            MetadataTag::LexicalBlock => {
                let extra = self.metadata_extra_data::<MetadataLexicalBlock>(metadata_item.data);
                // gleamx fix: `debugLexicalBlock` creates distinct nodes, as
                // LLVM's DIBuilder does, and the bitcode records them as
                // distinct.
                metadata_formatter.specialized(
                    self,
                    DistinctBang,
                    S::DILexicalBlock,
                    &[
                        ("scope", N::MetadataOptional(extra.scope)),
                        ("file", N::MetadataOptional(extra.file)),
                        ("line", N::Int(extra.line as u64)),
                        ("column", N::Int(extra.column as u64)),
                    ],
                    w,
                )
            }
            MetadataTag::Location => {
                let extra = self.metadata_extra_data::<MetadataLocation>(metadata_item.data);
                metadata_formatter.specialized(
                    self,
                    Bang,
                    S::DILocation,
                    &[
                        ("line", N::Int(extra.line as u64)),
                        ("column", N::Int(extra.column as u64)),
                        ("scope", N::Metadata(extra.scope)),
                        ("inlinedAt", N::MetadataOptional(extra.inlined_at)),
                        ("isImplicitCode", N::Bool(false)),
                    ],
                    w,
                )
            }
            kind @ (MetadataTag::BasicBoolType
            | MetadataTag::BasicUnsignedType
            | MetadataTag::BasicSignedType
            | MetadataTag::BasicFloatType) => {
                let extra = self.metadata_extra_data::<MetadataBasicType>(metadata_item.data);
                metadata_formatter.specialized(
                    self,
                    Bang,
                    S::DIBasicType,
                    &[
                        ("tag", N::Null),
                        ("name", N::StringOptional(extra.name)),
                        ("size", N::Int(extra.bit_size())),
                        ("align", N::Null),
                        (
                            "encoding",
                            N::Raw(match kind {
                                MetadataTag::BasicBoolType => b"DW_ATE_boolean",
                                MetadataTag::BasicUnsignedType => b"DW_ATE_unsigned",
                                MetadataTag::BasicSignedType => b"DW_ATE_signed",
                                MetadataTag::BasicFloatType => b"DW_ATE_float",
                                _ => unreachable!(),
                            }),
                        ),
                        ("flags", N::Null),
                    ],
                    w,
                )
            }
            kind @ (MetadataTag::CompositeStructType
            | MetadataTag::CompositeUnionType
            | MetadataTag::CompositeEnumerationType
            | MetadataTag::CompositeArrayType
            | MetadataTag::CompositeVectorType) => {
                let extra = self.metadata_extra_data::<MetadataCompositeType>(metadata_item.data);
                metadata_formatter.specialized(
                    self,
                    Bang,
                    S::DICompositeType,
                    &[
                        (
                            "tag",
                            N::Raw(match kind {
                                MetadataTag::CompositeStructType => b"DW_TAG_structure_type",
                                MetadataTag::CompositeUnionType => b"DW_TAG_union_type",
                                MetadataTag::CompositeEnumerationType => b"DW_TAG_enumeration_type",
                                MetadataTag::CompositeArrayType
                                | MetadataTag::CompositeVectorType => b"DW_TAG_array_type",
                                _ => unreachable!(),
                            }),
                        ),
                        ("name", N::StringOptional(extra.name)),
                        ("scope", N::MetadataOptional(extra.scope)),
                        // gleamx fix: print the file, line and vector flag the
                        // node holds and the bitcode records (upstream printed
                        // none of them). Like LLVM, line 0 is left out.
                        ("file", N::MetadataOptional(extra.file)),
                        ("line", line_unless_zero(extra.line)),
                        ("baseType", N::MetadataOptional(extra.underlying_type)),
                        ("size", N::Int(extra.bit_size())),
                        ("align", N::Int(extra.bit_align())),
                        ("offset", N::Null),
                        (
                            "flags",
                            if kind == MetadataTag::CompositeVectorType {
                                N::DiFlags(MetadataDIFlags {
                                    vector: true,
                                    ..MetadataDIFlags::default()
                                })
                            } else {
                                N::Null
                            },
                        ),
                        ("elements", N::MetadataOptional(extra.fields_tuple)),
                        ("runtimeLang", N::Null),
                        ("vtableHolder", N::Null),
                        ("templateParams", N::Null),
                        ("identifier", N::Null),
                        ("discriminator", N::Null),
                        ("dataLocation", N::Null),
                        ("associated", N::Null),
                        ("allocated", N::Null),
                        ("rank", N::Null),
                        ("annotations", N::Null),
                    ],
                    w,
                )
            }
            kind @ (MetadataTag::DerivedPointerType
            | MetadataTag::DerivedMemberType
            | MetadataTag::DerivedTypedefType) => {
                let extra = self.metadata_extra_data::<MetadataDerivedType>(metadata_item.data);
                metadata_formatter.specialized(
                    self,
                    Bang,
                    S::DIDerivedType,
                    &[
                        (
                            "tag",
                            N::Raw(match kind {
                                MetadataTag::DerivedPointerType => b"DW_TAG_pointer_type",
                                MetadataTag::DerivedMemberType => b"DW_TAG_member",
                                MetadataTag::DerivedTypedefType => b"DW_TAG_typedef",
                                _ => unreachable!(),
                            }),
                        ),
                        ("name", N::StringOptional(extra.name)),
                        ("scope", N::MetadataOptional(extra.scope)),
                        // gleamx fix: print the file and line the node holds
                        // and the bitcode records (upstream printed neither).
                        // Like LLVM, line 0 is left out.
                        ("file", N::MetadataOptional(extra.file)),
                        ("line", line_unless_zero(extra.line)),
                        ("baseType", N::MetadataOptional(extra.underlying_type)),
                        ("size", N::Int(extra.bit_size())),
                        ("align", N::Int(extra.bit_align())),
                        (
                            "offset",
                            match extra.bit_offset() {
                                0 => N::Null,
                                bit_offset => N::Int(bit_offset),
                            },
                        ),
                        ("flags", N::Null),
                        ("extraData", N::Null),
                        ("dwarfAddressSpace", N::Null),
                        ("annotations", N::Null),
                    ],
                    w,
                )
            }
            MetadataTag::SubroutineType => {
                let extra = self.metadata_extra_data::<MetadataSubroutineType>(metadata_item.data);
                metadata_formatter.specialized(
                    self,
                    Bang,
                    S::DISubroutineType,
                    &[
                        ("flags", N::Null),
                        ("cc", N::Null),
                        ("types", N::MetadataOptional(extra.types_tuple)),
                    ],
                    w,
                )
            }
            kind @ (MetadataTag::EnumeratorUnsigned
            | MetadataTag::EnumeratorSignedPositive
            | MetadataTag::EnumeratorSignedNegative) => {
                let extra = self.metadata_extra_data::<MetadataEnumerator>(metadata_item.data);
                let limbs =
                    &self.metadata_limbs[extra.limbs_index as usize..][..extra.limbs_len as usize];
                let str = format_big_int_decimal(
                    limbs,
                    match kind {
                        MetadataTag::EnumeratorUnsigned | MetadataTag::EnumeratorSignedPositive => {
                            true
                        }
                        MetadataTag::EnumeratorSignedNegative => false,
                        _ => unreachable!(),
                    },
                );
                metadata_formatter.specialized(
                    self,
                    Bang,
                    S::DIEnumerator,
                    &[
                        ("name", N::StringOptional(extra.name)),
                        ("value", N::Raw(str.as_bytes())),
                        (
                            "isUnsigned",
                            N::Bool(match kind {
                                MetadataTag::EnumeratorUnsigned => true,
                                MetadataTag::EnumeratorSignedPositive
                                | MetadataTag::EnumeratorSignedNegative => false,
                                _ => unreachable!(),
                            }),
                        ),
                    ],
                    w,
                )
            }
            MetadataTag::Subrange => {
                let extra = self.metadata_extra_data::<MetadataSubrange>(metadata_item.data);
                metadata_formatter.specialized(
                    self,
                    Bang,
                    S::DISubrange,
                    &[
                        ("count", N::MetadataOptional(extra.count)),
                        ("lowerBound", N::MetadataOptional(extra.lower_bound)),
                        ("upperBound", N::Null),
                        ("stride", N::Null),
                    ],
                    w,
                )
            }
            MetadataTag::Tuple => {
                let mut extra = self.metadata_extra_data_trail::<MetadataTuple>(metadata_item.data);
                // gleamx fix: elements are `Metadata.Optional` (see
                // `metadataTupleOptionals`); reading them as `Metadata` dropped
                // the `is_none` bit, so a none entry printed as the node its
                // index happened to name. LLVM spells a missing operand `null`.
                let elements: Vec<MetadataOptional> =
                    extra.trail.next(extra.data.elements_len, self);
                w.write_str("!{")?;
                for element in elements {
                    match element.unwrap() {
                        Some(some) => put!(
                            w;
                            metadata_formatter.fmt(
                                self,
                                b"",
                                N::Metadata(some),
                                Some(FormatFlags {
                                    percent: true,
                                    ..FormatFlags::default()
                                })
                            ),
                        )?,
                        None => put!(w; metadata_formatter.fmt(self, b"", N::Raw(b"null"), None))?,
                    }
                }
                w.write_str("}\n")
            }
            MetadataTag::LocalVar => {
                let extra = self.metadata_extra_data::<MetadataLocalVar>(metadata_item.data);
                metadata_formatter.specialized(
                    self,
                    Bang,
                    S::DILocalVariable,
                    &[
                        ("name", N::StringOptional(extra.name)),
                        ("arg", N::Null),
                        ("scope", N::MetadataOptional(extra.scope)),
                        ("file", N::MetadataOptional(extra.file)),
                        ("line", N::Int(extra.line as u64)),
                        ("type", N::MetadataOptional(extra.ty)),
                        ("flags", N::Null),
                        ("align", N::Null),
                        ("annotations", N::Null),
                    ],
                    w,
                )
            }
            MetadataTag::Parameter => {
                let extra = self.metadata_extra_data::<MetadataParameter>(metadata_item.data);
                metadata_formatter.specialized(
                    self,
                    Bang,
                    S::DILocalVariable,
                    &[
                        ("name", N::StringOptional(extra.name)),
                        ("arg", N::Int(extra.arg_no as u64)),
                        ("scope", N::MetadataOptional(extra.scope)),
                        ("file", N::MetadataOptional(extra.file)),
                        ("line", N::Int(extra.line as u64)),
                        ("type", N::MetadataOptional(extra.ty)),
                        ("flags", N::Null),
                        ("align", N::Null),
                        ("annotations", N::Null),
                    ],
                    w,
                )
            }
            kind @ (MetadataTag::GlobalVar | MetadataTag::GlobalVarLocal) => {
                let extra = self.metadata_extra_data::<MetadataGlobalVar>(metadata_item.data);
                metadata_formatter.specialized(
                    self,
                    DistinctBang,
                    S::DIGlobalVariable,
                    &[
                        ("name", N::StringOptional(extra.name)),
                        ("linkageName", N::StringOptional(extra.linkage_name)),
                        ("scope", N::MetadataOptional(extra.scope)),
                        ("file", N::MetadataOptional(extra.file)),
                        ("line", N::Int(extra.line as u64)),
                        ("type", N::MetadataOptional(extra.ty)),
                        (
                            "isLocal",
                            N::Bool(match kind {
                                MetadataTag::GlobalVar => false,
                                MetadataTag::GlobalVarLocal => true,
                                _ => unreachable!(),
                            }),
                        ),
                        ("isDefinition", N::Bool(true)),
                        ("declaration", N::Null),
                        ("templateParams", N::Null),
                        ("align", N::Null),
                        ("annotations", N::Null),
                    ],
                    w,
                )
            }
            MetadataTag::GlobalVarExpression => {
                let extra =
                    self.metadata_extra_data::<MetadataGlobalVarExpression>(metadata_item.data);
                metadata_formatter.specialized(
                    self,
                    Bang,
                    S::DIGlobalVariableExpression,
                    &[
                        ("var", N::MetadataOptional(extra.variable)),
                        ("expr", N::MetadataOptional(extra.expression)),
                    ],
                    w,
                )
            }
        }
    }

    /// `isValidIdentifier`: whether `id` can be printed without quotes.
    // zig: Builder.zig:12001 isValidIdentifier
    pub fn is_valid_identifier(id: &[u8]) -> bool {
        for (index, &byte) in id.iter().enumerate() {
            match byte {
                b'$' | b'-' | b'.' | b'A'..=b'Z' | b'_' | b'a'..=b'z' => {}
                b'0'..=b'9' => {
                    if index == 0 {
                        return false;
                    }
                }
                _ => return false,
            }
        }
        true
    }

    /// gleamx fix: the numbers `print` writes for unnamed globals, indexed by
    /// `GlobalIndex` (`u32::MAX` for the other globals). LLVM's parser requires
    /// numbered globals to appear in increasing order, and LLVM's printer
    /// numbers them in module order (`SlotTracker::processModule`): variables,
    /// then aliases, then functions, the order `print` writes them in. The ids
    /// `addGlobal` assigns follow creation order instead, and `takeName`,
    /// `rename` and `delete` leave them out of print order or with gaps.
    // zig: reference/Builder.zig:12726 numberUnnamedGlobals (gleamx fix)
    fn number_unnamed_globals(&self) -> Vec<u32> {
        let mut slots = vec![u32::MAX; self.globals.len()];
        let mut next_slot: u32 = 0;
        for (variable_i, variable) in self.variables.iter().enumerate() {
            match variable.global.ptr_const(self).kind {
                GlobalKind::Variable(v) if v.0 as usize == variable_i => {}
                _ => continue,
            }
            Self::number_unnamed_global(variable.global, &mut slots, &mut next_slot, self);
        }
        for (alias_i, alias) in self.aliases.iter().enumerate() {
            match alias.global.ptr_const(self).kind {
                GlobalKind::Alias(a) if a.0 as usize == alias_i => {}
                _ => continue,
            }
            Self::number_unnamed_global(alias.global, &mut slots, &mut next_slot, self);
        }
        for (function_i, function) in self.functions.iter().enumerate() {
            match function.global.ptr_const(self).kind {
                GlobalKind::Function(f) if f.0 as usize == function_i => {}
                _ => continue,
            }
            Self::number_unnamed_global(function.global, &mut slots, &mut next_slot, self);
        }
        slots
    }

    /// gleamx fix: gives `global` the next number if it is unnamed (see
    /// `number_unnamed_globals`).
    // zig: reference/Builder.zig:12756 numberUnnamedGlobal (gleamx fix)
    fn number_unnamed_global(
        global: GlobalIndex,
        slots: &mut [u32],
        next_slot: &mut u32,
        builder: &Builder,
    ) {
        let unwrapped = global.unwrap(builder);
        if !unwrapped.name(builder).is_anon() {
            return;
        }
        slots[unwrapped.0 as usize] = *next_slot;
        *next_slot += 1;
    }

    // zig: reference/Builder.zig:12763 printComdat (Roc addition)
    pub(crate) fn print_comdat<W: std::fmt::Write + ?Sized>(
        &self,
        comdat: ComdatIndex,
        global: GlobalIndex,
        prefix: &[u8],
        w: &mut W,
    ) -> std::fmt::Result {
        if comdat == ComdatIndex::NONE {
            return Ok(());
        }
        let comdat_name = comdat.ptr_const(self).name;
        put!(w; lossy(prefix), "comdat")?;
        if comdat_name != global.name(self) {
            put!(
                w;
                "($",
                comdat_name.fmt(self, Some(QuoteBehavior::QuoteUnlessValidIdentifier)),
                ")",
            )?;
        }
        Ok(())
    }

    /// `printEscapedString`: writes `slice` with `\\` doubled and bytes outside
    /// printable ASCII (and `"`) as `\XX`, quoted per `quotes`.
    // zig: Builder.zig:12011 printEscapedString
    pub fn print_escaped_string<W: std::fmt::Write + ?Sized>(
        slice: &[u8],
        quotes: QuoteBehavior,
        w: &mut W,
    ) -> std::fmt::Result {
        let need_quotes = match quotes {
            QuoteBehavior::AlwaysQuote => true,
            QuoteBehavior::QuoteUnlessValidIdentifier => !Builder::is_valid_identifier(slice),
        };
        if need_quotes {
            w.write_char('"')?;
        }
        // Runs of bytes printed as is are written with one `write_str`.
        let mut rest = slice;
        while !rest.is_empty() {
            let run = rest
                .iter()
                .position(|&byte| !matches!(byte, b' '..=b'!' | b'#'..=b'[' | b']'..=b'~'))
                .unwrap_or(rest.len());
            if run > 0 {
                // Printable ASCII.
                w.write_str(std::str::from_utf8(&rest[..run]).unwrap())?;
                rest = &rest[run..];
                continue;
            }
            match rest[0] {
                b'\\' => w.write_str("\\\\")?,
                byte => write!(w, "\\{byte:02X}")?,
            }
            rest = &rest[1..];
        }
        if need_quotes {
            w.write_char('"')?;
        }
        Ok(())
    }

    /// gleamx fix: prints a named metadata name the way LLVM's
    /// `printMetadataIdentifier` does: letters, `-`, `$`, `.` and `_` (and
    /// digits after the first byte) as is, every other byte as `\XX`. The
    /// LLVM lexer unescapes `\XX` in `!name` tokens; a quoted name is not
    /// valid syntax.
    // zig: reference/Builder.zig:12791 printMetadataIdentifier (gleamx fix)
    pub fn print_metadata_identifier<W: std::fmt::Write + ?Sized>(
        slice: &[u8],
        w: &mut W,
    ) -> std::fmt::Result {
        for (index, &byte) in slice.iter().enumerate() {
            match byte {
                b'$' | b'-' | b'.' | b'A'..=b'Z' | b'_' | b'a'..=b'z' => {
                    w.write_char(byte as char)?
                }
                b'0'..=b'9' if index != 0 => w.write_char(byte as char)?,
                _ => write!(w, "\\{byte:02X}")?,
            }
        }
        Ok(())
    }
}

crate::extra_data! {
    /// `NoExtra`: the extra type of items that store no extra data.
    pub(crate) struct NoExtra {}
}

crate::zig_enum! {
    /// `QuoteBehavior`.
    pub enum QuoteBehavior: u8, bits = 1 {
        AlwaysQuote = 0 => "always_quote",
        QuoteUnlessValidIdentifier = 1 => "quote_unless_valid_identifier",
    }
}

/// `FormatFlags`: the `{,}`, `{ }` and `{%}` format specifier options of the
/// IR printer's formatters.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct FormatFlags {
    /// Zig default: `false`.
    pub comma: bool,
    /// Zig default: `false`.
    pub space: bool,
    /// Zig default: `false`.
    pub percent: bool,
}

impl FormatFlags {
    // zig: Builder.zig:16679 onlyPercent
    pub(crate) fn only_percent(self) -> bool {
        !self.comma && !self.space && self.percent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn escaped(slice: &[u8], quotes: QuoteBehavior) -> std::string::String {
        let mut out = std::string::String::new();
        Builder::print_escaped_string(slice, quotes, &mut out).unwrap();
        out
    }

    #[test]
    fn valid_identifiers() {
        assert!(Builder::is_valid_identifier(b"foo.bar$-_9"));
        assert!(Builder::is_valid_identifier(b""));
        assert!(!Builder::is_valid_identifier(b"9foo"));
        assert!(!Builder::is_valid_identifier(b"a b"));
    }

    #[test]
    fn escaping_matches_upstream() {
        assert_eq!(
            escaped(b"abc", QuoteBehavior::QuoteUnlessValidIdentifier),
            "abc"
        );
        assert_eq!(escaped(b"abc", QuoteBehavior::AlwaysQuote), "\"abc\"");
        assert_eq!(
            escaped(
                b"a\"b\\c\n\x7f\xff ~",
                QuoteBehavior::QuoteUnlessValidIdentifier
            ),
            "\"a\\22b\\\\c\\0A\\7F\\FF ~\""
        );
        assert_eq!(
            escaped(b"1", QuoteBehavior::QuoteUnlessValidIdentifier),
            "\"1\""
        );
    }

    #[test]
    fn format_flags_only_percent() {
        assert!(
            FormatFlags {
                percent: true,
                ..Default::default()
            }
            .only_percent()
        );
        assert!(
            !FormatFlags {
                percent: true,
                comma: true,
                ..Default::default()
            }
            .only_percent()
        );
        assert!(!FormatFlags::default().only_percent());
    }

    fn builder() -> Builder {
        let target = Target::x86_64_linux_gnu();
        Builder::init(Options {
            strip: false,
            name: b"",
            ..Options::new(&target)
        })
    }

    fn printed(b: &mut Builder) -> std::string::String {
        let mut out = std::string::String::new();
        b.print(&mut out).unwrap();
        out
    }

    #[test]
    fn print_module_header_and_asm() {
        let target = Target::x86_64_linux_gnu();
        let mut b = Builder::init(Options {
            strip: false,
            name: "a \"b\"\\c\u{e9}.gleam".as_bytes(),
            ..Options::new(&target)
        });
        b.target_triple = b.string(b"x86_64-unknown-linux-gnu");
        let layout = b.string(b"e-m:e-i64:64");
        b.data_layout = DataLayout::parse_string(layout, &mut b);
        b.finish_module_asm(b"one\n\n  \"two\"\n".to_vec());
        assert_eq!(
            printed(&mut b),
            "; ModuleID = 'a \"b\"\\c\u{e9}.gleam'\n\
             source_filename = \"a \\22b\\22\\\\c\\C3\\A9.gleam\"\n\
             target datalayout = \"e-m:e-i64:64\"\n\
             target triple = \"x86_64-unknown-linux-gnu\"\n\
             \n\
             module asm \"one\"\n\
             module asm \"  \\22two\\22\"\n"
        );
    }

    #[test]
    fn print_empty_module() {
        let mut b = builder();
        b.target_triple = String::NONE;
        b.data_layout.string_repr = String::NONE;
        assert_eq!(printed(&mut b), "");
    }

    #[test]
    fn print_debug_metadata_nodes() {
        let mut b = builder();
        b.target_triple = String::NONE;
        b.data_layout.string_repr = String::NONE;
        let a_gleam = b.metadata_string(b"a.gleam");
        let src = b.metadata_string(b"/src");
        let file = b.debug_file(Some(a_gleam), Some(src));
        let b_gleam = b.metadata_string(b"b.gleam");
        let file_no_dir = b.debug_file(Some(b_gleam), None);
        let int_name = b.metadata_string(b"Int");
        let int_ty = b.debug_signed_type(Some(int_name), 64);
        let anon = b.debug_unsigned_type(None, 8);
        let types = b.metadata_tuple(&[int_ty, anon]);
        let sub = b.debug_subroutine_type(Some(types));
        let sub_null = b.debug_subroutine_type(None);
        let block = b.debug_lexical_block(Some(file), Some(file), 2, 3);
        let loc = b.debug_location(4, 5, block, None);
        let range = b.debug_subrange(None, None);
        let fwd = b.debug_forward_reference();
        let resolved = b.metadata_tuple(&[file_no_dir]);
        b.resolve_debug_forward_reference(fwd, resolved);
        let name = b.string(b"things");
        b.add_named_metadata(name, &[sub, sub_null, loc, range, fwd]);
        assert_eq!(
            printed(&mut b),
            "!things = !{!0, !1, !2, !3, !4}\n\
             \n\
             !0 = !DISubroutineType(types: !5)\n\
             !1 = !DISubroutineType(types: null)\n\
             !2 = !DILocation(line: 4, column: 5, scope: !6, isImplicitCode: false)\n\
             !3 = !DISubrange()\n\
             !4 = !{!7}\n\
             !5 = !{!8, !9}\n\
             !6 = distinct !DILexicalBlock(scope: !10, file: !10, line: 2, column: 3)\n\
             !7 = !DIFile(filename: \"b.gleam\", directory: \"\")\n\
             !8 = !DIBasicType(name: \"Int\", size: 64, encoding: DW_ATE_signed)\n\
             !9 = !DIBasicType(size: 8, encoding: DW_ATE_unsigned)\n\
             !10 = !DIFile(filename: \"a.gleam\", directory: \"/src\")\n"
        );
    }

    #[test]
    fn type_format_modes() {
        let mut b = builder();
        let i7 = b.int_type(7);
        let ptr1 = b.ptr_type(AddrSpace(1));
        let v4i32 = b.vector_type(TypeVectorKind::Normal, 4, Type::I32);
        let nxv2f64 = b.vector_type(TypeVectorKind::Scalable, 2, Type::DOUBLE);
        let a3i8 = b.array_type(3, Type::I8);
        let large = b.array_type(1 << 33, Type::I8);
        let st = b.struct_type(TypeStructureKind::Normal, &[Type::I8, Type::I32]);
        let packed = b.struct_type(TypeStructureKind::Packed, &[Type::I8]);
        let empty = b.struct_type(TypeStructureKind::Normal, &[]);
        let vararg = b.fn_type(Type::I32, &[Type::PTR], TypeFunctionKind::Vararg);
        let only_varargs = b.fn_type(Type::VOID, &[], TypeFunctionKind::Vararg);
        let normal = b.fn_type(Type::VOID, &[i7, st], TypeFunctionKind::Normal);
        let fmt = |b: &Builder, ty: Type, mode: TypeFormatDataMode| ty.fmt(b, mode).to_string();
        use TypeFormatDataMode::{Default, Gt, Lt, M, Percent};
        for (ty, expected) in [
            (Type::I32, "i32"),
            (Type::PTR_ADDRSPACE_4, "ptr addrspace(4)"),
            (i7, "i7"),
            (ptr1, "ptr addrspace(1)"),
            (v4i32, "<4 x i32>"),
            (nxv2f64, "<vscale x 2 x double>"),
            (a3i8, "[3 x i8]"),
            (large, "[8589934592 x i8]"),
            (st, "{ i8, i32 }"),
            (packed, "<{ i8 }>"),
            (empty, "{  }"),
            (vararg, "i32 (ptr, ...)"),
            (only_varargs, "void (...)"),
            (normal, "void (i7, { i8, i32 })"),
        ] {
            assert_eq!(fmt(&b, ty, Default), expected);
            assert_eq!(fmt(&b, ty, Percent), expected);
        }
        assert_eq!(fmt(&b, vararg, Lt), "i32 ");
        assert_eq!(fmt(&b, vararg, Gt), "(ptr, ...)");
        for (ty, expected) in [
            (Type::VOID, "isVoid"),
            (Type::HALF, "f16"),
            (Type::BFLOAT, "bf16"),
            (Type::X86_FP80, "f80"),
            (Type::PPC_FP128, "ppcf128"),
            (Type::METADATA, "Metadata"),
            (Type::I32, "i32"),
            (ptr1, "p1"),
            (v4i32, "v4i32"),
            (nxv2f64, "nxv2f64"),
            (a3i8, "a3i8"),
            (large, "a8589934592i8"),
            (st, "sl_i8i32s"),
            (vararg, "f_i32p0varargf"),
            (normal, "f_isVoidi7sl_i8i32sf"),
        ] {
            assert_eq!(fmt(&b, ty, M), expected);
        }
    }

    fn attribute_text(
        b: &mut Builder,
        attribute: Attribute,
        pound: bool,
        quote: bool,
    ) -> std::string::String {
        let index = b.attr(attribute);
        index
            .fmt(b, AttributeIndexFormatDataFlags { pound, quote })
            .to_string()
    }

    #[test]
    fn attribute_format() {
        let mut b = builder();
        let lazy = |bytes| AlignmentLazy::wrap(Alignment::from_byte_units(bytes));
        let memory = |argmem, inaccessiblemem, other| {
            Attribute::Memory(AttributeMemory {
                argmem,
                inaccessiblemem,
                other,
                _padding: 0,
            })
        };
        use AttributeMemoryEffect::{None as NoEffect, Read};
        let key = b.string(b"odd \"key\"");
        let value = b.string(b"v");
        let address = AttributeCapturesComponents {
            address_is_null: true,
            address: true,
            ..AttributeCapturesComponents::NONE
        };
        for (attribute, expected) in [
            (Attribute::Zeroext, " zeroext"),
            (Attribute::Noinline, " noinline"),
            (Attribute::Byval(Type::I32), " byval(i32)"),
            (Attribute::Align(lazy(16)), " align 16"),
            (
                Attribute::DereferenceableOrNull(8),
                " dereferenceable_or_null(8)",
            ),
            (Attribute::Alignstack(lazy(8)), " alignstack(8)"),
            (Attribute::Uwtable(AttributeUwTable::Sync), " uwtable(sync)"),
            (Attribute::Uwtable(AttributeUwTable::Async), " uwtable"),
            (Attribute::Uwtable(AttributeUwTable::None), ""),
            (memory(NoEffect, NoEffect, NoEffect), " memory(none)"),
            (memory(Read, NoEffect, NoEffect), " memory(argmem: read)"),
            (
                memory(Read, NoEffect, Read),
                " memory(read, inaccessiblemem: none)",
            ),
            (
                Attribute::Allocsize(AttributeAllocSize {
                    elem_size: 0,
                    num_elems: AttributeAllocSize::NONE,
                }),
                " allocsize(0)",
            ),
            (
                Attribute::Allocsize(AttributeAllocSize {
                    elem_size: 0,
                    num_elems: 1,
                }),
                " allocsize(0,1)",
            ),
            (
                Attribute::VscaleRange(AttributeVScaleRange {
                    min: Alignment::from_byte_units(1),
                    max: Alignment::DEFAULT,
                    _padding: 0,
                }),
                " vscale_range(1,0)",
            ),
            (
                Attribute::Nofpclass(AttributeFpClass::NAN),
                " nofpclass(nan)",
            ),
            (
                Attribute::Nofpclass(AttributeFpClass {
                    positive_zero: true,
                    negative_zero: true,
                    positive_infinity: true,
                    negative_infinity: true,
                    ..AttributeFpClass::default()
                }),
                " nofpclass(inf zero)",
            ),
            (
                Attribute::Allockind(AttributeAllocKind {
                    alloc: true,
                    realloc: false,
                    free: false,
                    uninitialized: true,
                    zeroed: false,
                    aligned: false,
                    _padding: 0,
                }),
                " allockind(\"alloc,uninitialized\")",
            ),
            (
                Attribute::Captures(AttributeCaptures::NONE),
                " captures(none)",
            ),
            (
                Attribute::Captures(AttributeCaptures {
                    other: AttributeCapturesComponents::NONE,
                    ret: address,
                    _padding: 0,
                }),
                " captures(ret: address)",
            ),
            // gleamx fix: `ret:` is printed only when it differs from the other
            // components, as LLVM does.
            (
                Attribute::Captures(AttributeCaptures {
                    other: AttributeCapturesComponents::ALL,
                    ret: AttributeCapturesComponents::ALL,
                    _padding: 0,
                }),
                " captures(address, provenance)",
            ),
            (
                Attribute::Captures(AttributeCaptures {
                    other: address,
                    ret: AttributeCapturesComponents::NONE,
                    _padding: 0,
                }),
                " captures(address, ret: none)",
            ),
            (Attribute::String(AttributeString { kind: key, value }), ""),
            (Attribute::Nooutline, ""),
        ] {
            assert_eq!(attribute_text(&mut b, attribute, false, false), expected);
        }
        assert_eq!(
            attribute_text(&mut b, Attribute::Alignstack(lazy(8)), true, false),
            " alignstack=8"
        );
        assert_eq!(
            attribute_text(
                &mut b,
                Attribute::String(AttributeString { kind: key, value }),
                false,
                true
            ),
            " \"odd \\22key\\22\"=\"v\""
        );
        assert_eq!(
            attribute_text(
                &mut b,
                Attribute::String(AttributeString {
                    kind: key,
                    value: String::EMPTY
                }),
                false,
                true
            ),
            " \"odd \\22key\\22\""
        );
        assert_eq!(
            attribute_text(&mut b, Attribute::Nooutline, false, true),
            " \"nooutline\""
        );
    }

    #[test]
    #[should_panic(expected = "denormal_fpenv is not an LLVM 22 attribute")]
    fn attr_refuses_denormal_fpenv() {
        builder().attr(Attribute::DenormalFpenv);
    }

    #[test]
    fn metadata_identifiers() {
        let identifier = |slice: &[u8]| {
            let mut out = std::string::String::new();
            Builder::print_metadata_identifier(slice, &mut out).unwrap();
            out
        };
        assert_eq!(identifier(b"llvm.dbg.cu"), "llvm.dbg.cu");
        assert_eq!(identifier(b"a-$_9"), "a-$_9");
        assert_eq!(identifier(b"9a"), "\\39a");
        assert_eq!(identifier(b"needs\\escape"), "needs\\5Cescape");
        assert_eq!(identifier(b"a b\"\xff"), "a\\20b\\22\\FF");
    }

    #[test]
    fn constant_format_without_types() {
        let mut b = builder();
        let none = FormatFlags::default();
        let space = FormatFlags {
            space: true,
            ..FormatFlags::default()
        };
        let comma = FormatFlags {
            comma: true,
            ..FormatFlags::default()
        };
        let text = |b: &mut Builder, c: Constant, flags| c.fmt(b, flags).to_string();
        let big = num_bigint::BigInt::from(1) << 100u32;
        let i128_ty = Type::I128;
        let cases = [
            (Constant::FALSE, "false"),
            (Constant::ZERO, "0"),
            (Constant::NONE, "none"),
            (b.int_const(Type::I32, -5), "-5"),
            (
                b.big_int_const(i128_ty, &big),
                "1267650600228229401496703205376",
            ),
            (
                b.big_int_const(i128_ty, &-big.clone()),
                "-1267650600228229401496703205376",
            ),
            (b.half_const(0x3c00), "0xH3C00"),
            (b.bfloat_const(1.5), "0xR3FC0"),
            (b.float_const(0.1), "0x3FB99999A0000000"),
            (b.float_const(-1234.5), "0xC0934A0000000000"),
            (b.float_const(-0.0), "0x8000000000000000"),
            (b.float_const(f32::INFINITY), "0x7FF0000000000000"),
            (
                b.float_const(f32::from_bits(0x7fc0_1234)),
                "0x7FF8024680000000",
            ),
            (
                b.float_const(f32::from_bits(0x7f80_0001)),
                "0x7FF0000020000000",
            ),
            (b.float_const(f32::from_bits(1)), "0x36A0000000000000"),
            (
                b.float_const(f32::from_bits(0x0040_0000)),
                "0x3800000000000000",
            ),
            (
                b.float_const(f32::from_bits(0x7f7f_ffff)),
                "0x47EFFFFFE0000000",
            ),
            (b.double_const(1.0), "0x3FF0000000000000"),
            (
                b.fp128_const(0x3fff_0000_0000_0000_0000_0000_0000_0000),
                "0xL00000000000000003FFF000000000000",
            ),
            (
                b.x86_fp80_const(0x3fff_8000_0000_0000_0000),
                "0xK3FFF8000000000000000",
            ),
            (b.null_const(Type::PTR), "null"),
            (b.undef_const(Type::I8), "undef"),
            (b.poison_const(Type::I8), "poison"),
        ];
        for (constant, expected) in cases {
            assert_eq!(text(&mut b, constant, none), expected);
        }
        let s = b.string(b"hi\n\"");
        let string = b.string_const(s);
        assert_eq!(text(&mut b, string, none), "c\"hi\\0A\\22\"");
        let five = b.int_const(Type::I32, 5);
        assert_eq!(text(&mut b, five, space), " 5");
        assert_eq!(text(&mut b, five, comma), ",5");
        assert_eq!(text(&mut b, Constant::NO_INIT, space), "");
        assert_eq!(text(&mut b, Constant::NO_INIT, comma), "");
    }
}
