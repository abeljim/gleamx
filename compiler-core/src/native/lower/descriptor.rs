//! Type descriptors: how `Inspect` prints a value of a static type (see
//! "Type descriptors" in the design document).
//!
//! At an `echo` or `string.inspect` site the value's type is known up to
//! type variables: it becomes a [`TypeDesc`] tree. Custom types are not
//! expanded there: a [`TypeDesc::Custom`] names the [`CustomTypeDesc`] the
//! module defining the type emits (it lists the constructors, whose fields
//! refer to the type's parameters with [`TypeDesc::Param`]), so recursive
//! types need no cycles in the tree.

use super::Lowerer;
use crate::native::custom_type_symbol;
use crate::native::nir::{ConstructorDesc, CustomTypeDesc, TypeDesc};
use crate::type_::{Type, TypeVar, collapse_links, prelude::PRELUDE_MODULE_NAME};
use std::sync::Arc;

impl Lowerer<'_> {
    /// The descriptor of a value of type `type_` at an inspection site:
    /// type variables are [`TypeDesc::Unknown`].
    pub(super) fn type_desc(&self, type_: &Arc<Type>) -> TypeDesc {
        type_desc(type_, &[])
    }

    /// The descriptors of the custom types this module defines, in
    /// definition order.
    pub(super) fn custom_type_descs(&self) -> Vec<CustomTypeDesc> {
        let type_info = &self.config.module.type_info;
        self.config
            .module
            .definitions
            .custom_types
            .iter()
            .map(|custom_type| {
                let symbol = custom_type_symbol(&self.name, &custom_type.name);
                let Some(constructors) = type_info.types_value_constructors.get(&custom_type.name)
                else {
                    return CustomTypeDesc {
                        symbol,
                        parameters: custom_type.parameters.len() as u32,
                        constructors: vec![],
                    };
                };
                let parameters = &constructors.type_parameters_ids;
                CustomTypeDesc {
                    symbol,
                    parameters: parameters.len() as u32,
                    constructors: constructors
                        .variants
                        .iter()
                        .map(|variant| ConstructorDesc {
                            name: variant.name.clone(),
                            fields: variant
                                .parameters
                                .iter()
                                .map(|field| type_desc(&field.type_, parameters))
                                .collect(),
                        })
                        .collect(),
                }
            })
            .collect()
    }
}

/// The descriptor of `type_`, where the generic type variable with id
/// `parameters[n]` is [`TypeDesc::Param`] `n`, and other type variables are
/// unknown.
fn type_desc(type_: &Arc<Type>, parameters: &[u64]) -> TypeDesc {
    let descs = |types: &[Arc<Type>]| -> Vec<TypeDesc> {
        types
            .iter()
            .map(|type_| type_desc(type_, parameters))
            .collect()
    };
    match collapse_links(type_.clone()).as_ref() {
        Type::Named {
            module,
            name,
            arguments: args,
            ..
        } if module == PRELUDE_MODULE_NAME => match (name.as_str(), args.as_slice()) {
            ("Int", []) => TypeDesc::Int,
            ("Float", []) => TypeDesc::Float,
            ("String", []) => TypeDesc::String,
            ("BitArray", []) => TypeDesc::BitArray,
            ("UtfCodepoint", []) => TypeDesc::UtfCodepoint,
            ("Bool", []) => TypeDesc::Bool,
            ("Nil", []) => TypeDesc::Nil,
            ("List", [element]) => TypeDesc::List(Box::new(type_desc(element, parameters))),
            ("Result", [ok, error]) => TypeDesc::Result(
                Box::new(type_desc(ok, parameters)),
                Box::new(type_desc(error, parameters)),
            ),
            _ => TypeDesc::Unknown,
        },
        Type::Named {
            module,
            name,
            arguments: args,
            ..
        } => match args.as_slice() {
            // The runtime's dicts (see "Dicts" in the design document).
            [key, value] if module == "gleam/dict" && name == "Dict" => TypeDesc::Dict(
                Box::new(type_desc(key, parameters)),
                Box::new(type_desc(value, parameters)),
            ),
            _ => TypeDesc::Custom {
                symbol: custom_type_symbol(module, name),
                args: descs(args),
            },
        },
        Type::Tuple { elements } => TypeDesc::Tuple(descs(elements)),
        Type::Fn { arguments, .. } => TypeDesc::Fn {
            arity: arguments.len() as u32,
        },
        Type::Var { type_ } => match &*type_.borrow() {
            TypeVar::Generic { id } => parameters
                .iter()
                .position(|parameter| parameter == id)
                .map_or(TypeDesc::Unknown, |n| TypeDesc::Param(n as u32)),
            TypeVar::Unbound { .. } | TypeVar::Link { .. } => TypeDesc::Unknown,
        },
    }
}
