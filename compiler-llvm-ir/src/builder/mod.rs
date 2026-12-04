//! The LLVM IR builder: module state, interning tables, and their lifecycle.
//!
//! Ported from the Zig compiler's `lib/std/zig/llvm/Builder.zig` (Zig 0.17.1),
//! https://codeberg.org/ziglang/zig, MIT licensed. See `UPSTREAM.md`.
//!
//! `Builder.zig` is one file; the port splits it into one submodule per region
//! (see `PORTING.md`). Every public item of every submodule is re-exported
//! here, mirroring Zig's `Builder.Name` namespace.

use crate::intern::{HashMap, IndexMap, InternMap};

pub mod attribute;
pub mod bitcode;
pub mod comptime_float;
pub mod constant;
pub mod data_layout;
pub mod function;
pub mod global;
pub mod intrinsic;
pub mod metadata;
pub mod opcodes;
pub mod print;
pub mod string;
pub mod target;
pub mod types;
pub mod wip;

pub use self::attribute::*;
pub use self::bitcode::*;
pub use self::comptime_float::*;
pub use self::constant::*;
pub use self::data_layout::*;
pub use self::function::*;
pub use self::global::*;
pub use self::intrinsic::*;
pub use self::metadata::*;
pub use self::opcodes::*;
pub use self::print::*;
pub use self::string::*;
pub use self::target::*;
pub use self::types::*;
pub use self::wip::*;

/// The anonymous value type of `Builder.metadata_named`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct MetadataNamedValue {
    pub len: u32,
    pub index: MetadataItemExtraIndex,
}

/// An LLVM module under construction. Upstream's `gpa: Allocator` field is
/// omitted: the port allocates with the global allocator.
#[derive(Debug)]
pub struct Builder {
    pub strip: bool,
    /// DWARF source language code written into compile units (`Options.dwarf_source_language`).
    // zig: reference/Builder.zig:43 dwarf_source_language (Roc addition)
    pub dwarf_source_language: u16,

    pub source_filename: String,
    pub data_layout: DataLayout,
    pub target_triple: String,
    pub module_asm: Vec<u8>,

    pub string_map: InternMap,
    pub string_indices: Vec<u32>,
    pub string_bytes: Vec<u8>,

    pub types: IndexMap<String, Type>,
    pub next_unnamed_type: String,
    pub next_unique_type_id: HashMap<String, u32>,
    pub type_map: InternMap,
    pub type_items: Vec<TypeItem>,
    pub type_extra: Vec<u32>,

    pub attributes: IndexMap<AttributeStorage, ()>,
    pub attributes_map: InternMap,
    pub attributes_indices: Vec<u32>,
    pub attributes_extra: Vec<u32>,

    pub function_attributes_set: IndexMap<FunctionAttributes, ()>,

    pub globals: IndexMap<StrtabString, Global>,
    pub next_unnamed_global: StrtabString,
    pub next_replaced_global: StrtabString,
    pub next_unique_global_id: HashMap<StrtabString, u32>,
    /// gleamx fix: while `print` runs, the number it writes for each unnamed
    /// global, indexed by `GlobalIndex` (`u32::MAX` for a named global or one
    /// `print` skips); empty otherwise. See `number_unnamed_globals`.
    // zig: reference/Builder.zig:75 print_global_slots (gleamx fix)
    pub print_global_slots: Vec<u32>,
    pub aliases: Vec<Alias>,
    pub variables: Vec<Variable>,
    pub functions: Vec<Function>,
    // zig: reference/Builder.zig:79 comdats (Roc addition)
    pub comdats: Vec<Comdat>,

    pub strtab_string_map: InternMap,
    pub strtab_string_indices: Vec<u32>,
    pub strtab_string_bytes: Vec<u8>,

    pub constant_map: InternMap,
    pub constant_items: Vec<ConstantItem>,
    pub constant_extra: Vec<u32>,
    pub constant_limbs: Vec<u64>,

    pub alignment_forward_references: Vec<Alignment>,

    pub metadata_map: InternMap,
    pub metadata_items: Vec<MetadataItem>,
    pub metadata_extra: Vec<u32>,
    pub metadata_limbs: Vec<u64>,
    pub metadata_forward_references: Vec<MetadataOptional>,
    pub metadata_named: IndexMap<String, MetadataNamedValue>,

    pub metadata_string_map: InternMap,
    pub metadata_string_indices: Vec<u32>,
    pub metadata_string_bytes: Vec<u8>,
}

pub const EXPECTED_ARGS_LEN: usize = 16;
pub const EXPECTED_ATTRS_LEN: usize = 16;
pub const EXPECTED_FIELDS_LEN: usize = 32;
pub const EXPECTED_GEP_INDICES_LEN: usize = 8;
pub const EXPECTED_CASES_LEN: usize = 8;
pub const EXPECTED_INCOMING_LEN: usize = 8;

impl Builder {
    /// `init`: creates an empty module for `options.target` and pre-interns the
    /// named types, attributes, constants and metadata, so that their indices
    /// match the named constants (`Type::VOID` ... `Type::PTR_ADDRSPACE_4`,
    /// `Constant::FALSE` ... `Constant::NONE`, `Metadata::EMPTY_TUPLE`).
    // zig: Builder.zig:9949 init
    pub fn init(options: Options<'_>) -> Builder {
        let mut self_ = Builder {
            strip: options.strip,
            // zig: reference/Builder.zig:10525 init (Roc addition)
            dwarf_source_language: options.dwarf_source_language,

            source_filename: String::NONE,
            data_layout: DataLayout {
                endian: None,
                int_specs: Default::default(),
                float_specs: Default::default(),
                vector_specs: Default::default(),
                pointer_specs: Default::default(),
                struct_abi_align: Alignment::from_byte_units(1),
                struct_pref_align: Alignment::from_byte_units(8),
                string_repr: String::NONE,
            },
            target_triple: String::NONE,
            module_asm: Vec::new(),

            string_map: InternMap::new(),
            string_indices: Vec::new(),
            string_bytes: Vec::new(),

            types: IndexMap::default(),
            next_unnamed_type: String(0),
            next_unique_type_id: HashMap::default(),
            type_map: InternMap::new(),
            type_items: Vec::new(),
            type_extra: Vec::new(),

            attributes: IndexMap::default(),
            attributes_map: InternMap::new(),
            attributes_indices: Vec::new(),
            attributes_extra: Vec::new(),

            function_attributes_set: IndexMap::default(),

            globals: IndexMap::default(),
            next_unnamed_global: StrtabString(0),
            next_replaced_global: StrtabString::NONE,
            next_unique_global_id: HashMap::default(),
            // gleamx fix: Zig default `&.{}`.
            print_global_slots: Vec::new(),
            aliases: Vec::new(),
            variables: Vec::new(),
            functions: Vec::new(),
            // zig: reference/Builder.zig:10566 init (Roc addition)
            comdats: Vec::new(),

            strtab_string_map: InternMap::new(),
            strtab_string_indices: Vec::new(),
            strtab_string_bytes: Vec::new(),

            constant_map: InternMap::new(),
            constant_items: Vec::new(),
            constant_extra: Vec::new(),
            constant_limbs: Vec::new(),

            alignment_forward_references: Vec::new(),

            metadata_map: InternMap::new(),
            metadata_items: Vec::new(),
            metadata_extra: Vec::new(),
            metadata_limbs: Vec::new(),
            metadata_forward_references: Vec::new(),
            metadata_named: IndexMap::default(),
            metadata_string_map: InternMap::new(),
            metadata_string_indices: Vec::new(),
            metadata_string_bytes: Vec::new(),
        };

        self_.string_indices.push(0);
        assert!(self_.string(b"") == String::EMPTY);

        let llvm_triple = Builder::triple_for_target(options.target);
        self_.target_triple = self_.string(&llvm_triple);
        // zig: reference/Builder.zig:10597 init (Roc addition)
        let data_layout = if !options.data_layout.is_empty() {
            options.data_layout
        } else {
            DataLayout::string_for_target(options.target)
        };
        let data_layout_string = self_.string(data_layout);
        self_.data_layout = DataLayout::parse_string(data_layout_string, &mut self_);

        self_.strtab_string_indices.push(0);
        assert!(self_.strtab_string(b"") == StrtabString::EMPTY);

        if !options.name.is_empty() {
            self_.source_filename = self_.string(options.name);
        }

        // zig: reference/Builder.zig:10608 init (Roc addition)
        if !options.triple.is_empty() {
            self_.target_triple = self_.string(options.triple);
        }

        {
            let static_len = Type::NAMED.len();
            self_.type_map.ensure_total_capacity(static_len);
            self_
                .type_items
                .reserve(static_len.saturating_sub(self_.type_items.len()));
            for (simple_index, &simple) in TypeSimple::ALL.iter().enumerate() {
                let result = self_.get_or_put_type_no_extra_assume_capacity(TypeItem {
                    tag: TypeTag::Simple,
                    data: simple as u32,
                });
                assert!(result.new && result.type_ == Type::NAMED[simple_index].0);
                assert!(simple.name() == Type::NAMED[simple_index].1);
            }
            for (bits, ty) in [
                (1, Type::I1),
                (8, Type::I8),
                (16, Type::I16),
                (29, Type::I29),
                (32, Type::I32),
                (64, Type::I64),
                (80, Type::I80),
                (128, Type::I128),
            ] {
                assert!(self_.int_type_assume_capacity(bits) == ty);
            }
            for (addr_space_index, ty) in [(0, Type::PTR), (4, Type::PTR_ADDRSPACE_4)] {
                let addr_space = AddrSpace(addr_space_index);
                assert!(self_.ptr_type_assume_capacity(addr_space) == ty);
            }
        }

        {
            self_.attributes_indices.push(0);
            assert!(self_.attrs(&mut []) == Attributes::NONE);
            assert!(self_.fn_attrs(&[]) == FunctionAttributes::NONE);
        }

        assert!(self_.int_const(Type::I1, 0) == Constant::FALSE);
        assert!(self_.int_const(Type::I1, 1) == Constant::TRUE);
        assert!(self_.int_const(Type::I32, 0) == Constant::ZERO);
        assert!(self_.int_const(Type::I32, 1) == Constant::ONE);
        assert!(self_.none_const(Type::TOKEN) == Constant::NONE);

        assert!(self_.metadata_tuple(&[]) == Metadata::EMPTY_TUPLE);

        self_.metadata_string_indices.push(0);

        self_
    }

    /// `clearAndFree`.
    // zig: Builder.zig:10070 clearAndFree
    pub fn clear_and_free(&mut self) {
        clear_and_free_vec(&mut self.module_asm);

        self.string_map.clear_and_free();
        clear_and_free_vec(&mut self.string_indices);
        clear_and_free_vec(&mut self.string_bytes);

        self.types = IndexMap::default();
        self.next_unique_type_id = HashMap::default();
        self.type_map.clear_and_free();
        clear_and_free_vec(&mut self.type_items);
        clear_and_free_vec(&mut self.type_extra);

        self.attributes = IndexMap::default();
        self.attributes_map.clear_and_free();
        clear_and_free_vec(&mut self.attributes_indices);
        clear_and_free_vec(&mut self.attributes_extra);

        self.function_attributes_set = IndexMap::default();

        self.globals = IndexMap::default();
        self.next_unique_global_id = HashMap::default();
        clear_and_free_vec(&mut self.aliases);
        clear_and_free_vec(&mut self.variables);
        for function in &mut self.functions {
            function.deinit();
        }
        clear_and_free_vec(&mut self.functions);
        // zig: reference/Builder.zig:10678 clearAndFree (Roc addition)
        clear_and_free_vec(&mut self.comdats);

        self.strtab_string_map.clear_and_free();
        clear_and_free_vec(&mut self.strtab_string_indices);
        clear_and_free_vec(&mut self.strtab_string_bytes);

        self.constant_map.clear_and_free();
        clear_and_free_vec(&mut self.constant_items);
        clear_and_free_vec(&mut self.constant_extra);
        clear_and_free_vec(&mut self.constant_limbs);

        self.metadata_map.clear_and_free();
        clear_and_free_vec(&mut self.metadata_items);
        clear_and_free_vec(&mut self.metadata_extra);
        clear_and_free_vec(&mut self.metadata_limbs);
        clear_and_free_vec(&mut self.metadata_forward_references);
        self.metadata_named = IndexMap::default();

        self.metadata_string_map.clear_and_free();
        clear_and_free_vec(&mut self.metadata_string_indices);
        clear_and_free_vec(&mut self.metadata_string_bytes);
    }

    /// `deinit`. Memory is released when the builder is dropped; this consumes
    /// the builder after running the per-function `deinit`s, mirroring upstream.
    // zig: Builder.zig:10118 deinit
    pub fn deinit(mut self) {
        self.data_layout.deinit();
        for function in &mut self.functions {
            function.deinit();
        }
    }

    /// Adds module-level inline assembly, ensuring the accumulated text ends with a newline.
    ///
    /// `aw` is the bytes written to an allocating writer. Successive calls
    /// accumulate, separated by a newline (Roc addition; upstream replaces the
    /// module assembly).
    // zig: Builder.zig:10174 finishModuleAsm
    pub fn finish_module_asm(&mut self, aw: Vec<u8>) {
        // zig: reference/Builder.zig:10759 finishModuleAsm (Roc addition)
        if self.module_asm.is_empty() {
            self.module_asm = aw;
        } else {
            if let Some(&last) = self.module_asm.last()
                && last != b'\n'
            {
                self.module_asm.push(b'\n');
            }

            self.module_asm.extend_from_slice(&aw);
        }

        if let Some(&last) = self.module_asm.last()
            && last != b'\n'
        {
            self.module_asm.push(b'\n');
        }
    }
}

/// `ArrayList.clearAndFree`.
fn clear_and_free_vec<T>(vec: &mut Vec<T>) {
    *vec = Vec::new();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn x86_64_linux() -> Target {
        Target::x86_64_linux_gnu()
    }

    fn builder() -> Builder {
        let target = x86_64_linux();
        Builder::init(Options {
            strip: true,
            name: b"",
            ..Options::new(&target)
        })
    }

    #[test]
    fn init_interns_named_types_at_their_indices() {
        let b = builder();
        assert_eq!(Type::NAMED.len(), 23);
        assert_eq!(b.type_items.len(), Type::NAMED.len());
        for (index, &(ty, _)) in Type::NAMED.iter().enumerate() {
            assert_eq!(ty, Type(index as u32));
        }
        assert_eq!(Type::VOID, Type(0));
        assert_eq!(Type::METADATA, Type(12));
        assert_eq!(Type::I1, Type(13));
        assert_eq!(Type::I128, Type(20));
        assert_eq!(Type::PTR, Type(21));
        assert_eq!(Type::PTR_ADDRSPACE_4, Type(22));
        assert_eq!(Type::NONE, Type(u32::MAX));
        for (index, &simple) in TypeSimple::ALL.iter().enumerate() {
            assert_eq!(b.type_items[index].tag, TypeTag::Simple);
            assert_eq!(b.type_items[index].data, simple as u32);
        }
        for (ty, bits) in [
            (Type::I1, 1),
            (Type::I8, 8),
            (Type::I16, 16),
            (Type::I29, 29),
            (Type::I32, 32),
            (Type::I64, 64),
            (Type::I80, 80),
            (Type::I128, 128),
        ] {
            let item = b.type_items[ty.0 as usize];
            assert_eq!((item.tag, item.data), (TypeTag::Integer, bits));
        }
        for (ty, addr_space) in [(Type::PTR, 0), (Type::PTR_ADDRSPACE_4, 4)] {
            let item = b.type_items[ty.0 as usize];
            assert_eq!((item.tag, item.data), (TypeTag::Pointer, addr_space));
        }
    }

    #[test]
    fn init_interns_named_constants_and_metadata() {
        let mut b = builder();
        assert_eq!(String::NONE, String(0x7fff_ffff));
        assert_eq!(String::EMPTY, String(0x8000_0000));
        assert_eq!(StrtabString::EMPTY, StrtabString(0x8000_0000));
        assert_eq!(Attributes::NONE, Attributes(0));
        assert_eq!(FunctionAttributes::NONE, FunctionAttributes(0));
        assert_eq!(Constant::FALSE, Constant(0));
        assert_eq!(Constant::TRUE, Constant(1));
        assert_eq!(Constant::ZERO, Constant(2));
        assert_eq!(Constant::ONE, Constant(3));
        assert_eq!(Constant::NONE, Constant(4));
        assert_eq!(Constant::NO_INIT, Constant((1 << 30) - 1));
        assert_eq!(b.constant_items.len(), 5);
        assert_eq!(b.constant_items[4].tag, ConstantTag::None);
        assert_eq!(Value::FALSE, Value((1 << 30) + Constant::FALSE.0));
        assert_eq!(Value::ONE, Value((1 << 30) + Constant::ONE.0));
        assert_eq!(
            Metadata::EMPTY_TUPLE,
            Metadata {
                index: 0,
                kind: MetadataKind::Node
            }
        );
        assert_eq!(b.metadata_items.len(), 1);
        assert_eq!(b.metadata_string_indices, [0]);
        assert_eq!(b.string(b""), String::EMPTY);
    }

    #[test]
    fn clear_and_free_empties_tables() {
        let mut b = builder();
        b.clear_and_free();
        assert!(b.type_items.is_empty());
        assert_eq!(b.constant_map.count(), 0);
        assert!(b.string_bytes.is_empty());
        b.deinit();
    }

    #[test]
    fn finish_module_asm_appends_newline() {
        let mut b = builder();
        b.finish_module_asm(Vec::new());
        assert!(b.module_asm.is_empty());
        b.finish_module_asm(b"nop".to_vec());
        assert_eq!(b.module_asm, b"nop\n");
    }

    #[test]
    fn finish_module_asm_accumulates() {
        let mut b = builder();
        b.finish_module_asm(b"a".to_vec());
        b.finish_module_asm(b"b\n".to_vec());
        assert_eq!(b.module_asm, b"a\nb\n");
        b.finish_module_asm(b"c".to_vec());
        assert_eq!(b.module_asm, b"a\nb\nc\n");
        b.finish_module_asm(Vec::new());
        assert_eq!(b.module_asm, b"a\nb\nc\n");
    }

    #[test]
    fn init_applies_triple_data_layout_and_language_overrides() {
        let target = x86_64_linux();
        let b = Builder::init(Options {
            triple: b"custom-triple",
            data_layout: b"e-p:32:32",
            dwarf_source_language: 0x49,
            ..Options::new(&target)
        });
        assert_eq!(b.target_triple.slice(&b), Some(&b"custom-triple"[..]));
        assert_eq!(b.data_layout.string_repr.slice(&b), Some(&b"e-p:32:32"[..]));
        assert_eq!(b.dwarf_source_language, 0x49);
        let defaults = builder();
        assert_eq!(defaults.dwarf_source_language, DW_LANG_C99);
    }

    #[test]
    fn clear_and_free_empties_comdats() {
        let mut b = builder();
        let name = b.strtab_string(b"c");
        b.add_comdat(name, ComdatSelectionKind::Any);
        b.clear_and_free();
        assert!(b.comdats.is_empty());
    }
}
