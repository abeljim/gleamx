//! Type descriptors as static data: the C structs `gleam_type_desc`,
//! `gleam_constructor_desc` and `gleam_custom_type_desc` of `gleam_rt.h`.
//! Every field is a pointer or a `uint64_t`, so the layout is the same with
//! any 64-bit data layout.

use gleam_llvm_ir::builder::{
    AddrSpace, Alignment, Builder, Constant, Mutability, Type, TypeStructureKind, VariableIndex,
};

use super::State;
use crate::native::nir::{self, TypeDesc};

/// `GLEAM_TYPE_*`, the `kind` of a `gleam_type_desc`.
const TYPE_UNKNOWN: u64 = 0;
const TYPE_INT: u64 = 1;
const TYPE_FLOAT: u64 = 2;
const TYPE_STRING: u64 = 3;
const TYPE_BIT_ARRAY: u64 = 4;
const TYPE_UTF_CODEPOINT: u64 = 5;
const TYPE_BOOL: u64 = 6;
const TYPE_NIL: u64 = 7;
const TYPE_LIST: u64 = 8;
const TYPE_RESULT: u64 = 9;
const TYPE_TUPLE: u64 = 10;
const TYPE_FN: u64 = 11;
const TYPE_CUSTOM: u64 = 12;
const TYPE_PARAM: u64 = 13;
const TYPE_DICT: u64 = 14;

/// `{ uint64_t kind; uint64_t count; const gleam_custom_type_desc *custom;
/// const gleam_type_desc *const *args; }`
fn type_desc_type(b: &mut Builder) -> Type {
    b.struct_type(
        TypeStructureKind::Normal,
        &[Type::I64, Type::I64, Type::PTR, Type::PTR],
    )
}

/// `{ const char *name; uint64_t field_count;
/// const gleam_type_desc *const *fields; }`
fn constructor_desc_type(b: &mut Builder) -> Type {
    b.struct_type(
        TypeStructureKind::Normal,
        &[Type::PTR, Type::I64, Type::PTR],
    )
}

/// `{ const char *name; uint64_t parameter_count; uint64_t
/// constructor_count; const gleam_constructor_desc *constructors; }`
fn custom_type_desc_type(b: &mut Builder) -> Type {
    b.struct_type(
        TypeStructureKind::Normal,
        &[Type::PTR, Type::I64, Type::I64, Type::PTR],
    )
}

impl State<'_> {
    /// A pointer to the `gleam_type_desc` of `desc`.
    pub fn type_desc(&mut self, b: &mut Builder, desc: &TypeDesc) -> Constant {
        if let Some(pointer) = self.type_descs.get(desc) {
            return *pointer;
        }
        let (kind, count, custom, args): (u64, u64, _, Vec<&TypeDesc>) = match desc {
            TypeDesc::Unknown => (TYPE_UNKNOWN, 0, None, vec![]),
            TypeDesc::Int => (TYPE_INT, 0, None, vec![]),
            TypeDesc::Float => (TYPE_FLOAT, 0, None, vec![]),
            TypeDesc::String => (TYPE_STRING, 0, None, vec![]),
            TypeDesc::BitArray => (TYPE_BIT_ARRAY, 0, None, vec![]),
            TypeDesc::UtfCodepoint => (TYPE_UTF_CODEPOINT, 0, None, vec![]),
            TypeDesc::Bool => (TYPE_BOOL, 0, None, vec![]),
            TypeDesc::Nil => (TYPE_NIL, 0, None, vec![]),
            TypeDesc::List(element) => (TYPE_LIST, 1, None, vec![&**element]),
            TypeDesc::Result(ok, error) => (TYPE_RESULT, 2, None, vec![&**ok, &**error]),
            TypeDesc::Dict(key, value) => (TYPE_DICT, 2, None, vec![&**key, &**value]),
            TypeDesc::Tuple(elements) => (
                TYPE_TUPLE,
                elements.len() as u64,
                None,
                elements.iter().collect(),
            ),
            TypeDesc::Fn { arity } => (TYPE_FN, u64::from(*arity), None, vec![]),
            TypeDesc::Custom { symbol, args } => (
                TYPE_CUSTOM,
                args.len() as u64,
                Some(symbol),
                args.iter().collect(),
            ),
            TypeDesc::Param(n) => (TYPE_PARAM, u64::from(*n), None, vec![]),
        };
        let pointer = self.type_desc_node(b, kind, count, custom, &args);
        let _ = self.type_descs.insert(desc.clone(), pointer);
        pointer
    }

    fn type_desc_node(
        &mut self,
        b: &mut Builder,
        kind: u64,
        count: u64,
        custom: Option<&nir::Symbol>,
        args: &[&TypeDesc],
    ) -> Constant {
        let args = self.type_desc_array(b, args);
        let custom = match custom {
            Some(symbol) => self.custom_type_desc(b, symbol).to_const(b),
            None => b.null_const(Type::PTR),
        };
        let ty = type_desc_type(b);
        let kind = b.int_const(Type::I64, kind);
        let count = b.int_const(Type::I64, count);
        let init = b.struct_const(ty, &[kind, count, custom, args]);
        self.private_global(b, "type", ty, init)
    }

    /// A pointer to an array of pointers to the descriptors, or null when
    /// there are none.
    fn type_desc_array(&mut self, b: &mut Builder, descs: &[&TypeDesc]) -> Constant {
        if descs.is_empty() {
            return b.null_const(Type::PTR);
        }
        let pointers: Vec<Constant> = descs.iter().map(|desc| self.type_desc(b, desc)).collect();
        let ty = b.array_type(pointers.len() as u64, Type::PTR);
        let init = b.array_const(ty, &pointers);
        self.private_global(b, "types", ty, init)
    }

    /// The global of the custom type descriptor `symbol`, declared if this
    /// module has not declared or defined it yet.
    fn custom_type_desc(&mut self, b: &mut Builder, symbol: &nir::Symbol) -> VariableIndex {
        if let Some(variable) = self.custom_type_descs.get(symbol) {
            return *variable;
        }
        let ty = custom_type_desc_type(b);
        let name = b.strtab_string(symbol.as_bytes());
        let variable = b.add_variable(name, ty, AddrSpace::DEFAULT);
        variable.set_mutability(Mutability::Constant, b);
        variable.set_alignment(Alignment::from_byte_units(8), b);
        let _ = self.custom_type_descs.insert(symbol.clone(), variable);
        variable
    }

    /// Defines the descriptors of the custom types of the module: public
    /// constants, so any module can refer to them.
    pub(super) fn define_custom_types(&mut self, b: &mut Builder) {
        let module = self.module;
        for custom_type in &module.custom_types {
            let variable = self.custom_type_desc(b, &custom_type.symbol);
            let constructor_type = constructor_desc_type(b);
            let mut constructors = Vec::with_capacity(custom_type.constructors.len());
            for constructor in &custom_type.constructors {
                let name = self.bytes(b, constructor.name.as_bytes());
                let field_count = b.int_const(Type::I64, constructor.fields.len() as u64);
                let fields: Vec<&TypeDesc> = constructor.fields.iter().collect();
                let fields = self.type_desc_array(b, &fields);
                constructors.push(b.struct_const(constructor_type, &[name, field_count, fields]));
            }
            let constructors_pointer = if constructors.is_empty() {
                b.null_const(Type::PTR)
            } else {
                let ty = b.array_type(constructors.len() as u64, constructor_type);
                let init = b.array_const(ty, &constructors);
                self.private_global(b, "constructors", ty, init)
            };
            let type_name = custom_type
                .symbol
                .strip_suffix("$type")
                .unwrap_or(&custom_type.symbol);
            let name = self.bytes(b, type_name.as_bytes());
            let parameters = b.int_const(Type::I64, u64::from(custom_type.parameters));
            let count = b.int_const(Type::I64, custom_type.constructors.len() as u64);
            let ty = custom_type_desc_type(b);
            let init = b.struct_const(ty, &[name, parameters, count, constructors_pointer]);
            variable.set_initializer(init, b);
        }
    }
}
