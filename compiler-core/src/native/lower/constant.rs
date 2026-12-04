//! Module constants, and constant expressions inside functions (guards,
//! references to constants).
//!
//! A module constant is static data. A constant referring to another constant,
//! of this module or of another one, gets a copy of its value: a constant's
//! initializer must be a link-time constant, and the word stored in another
//! module's constant global is not one. The value of another module's
//! constant comes from its module interface, which can refer to that
//! module's private functions, so functions referenced by constants are not
//! private (see [`super::module`]).
//!
//! Functions read another module's constant from its global, unless it is a
//! scalar (`Int`, `Float`, `String`, `BitArray`, constructor without
//! fields), which is inlined.

use super::{
    Error, Lowerer, Result, bit_array, check_field_count, constructor_tag, int_value, linkage,
    string_literal,
};
use crate::ast::{Constant, SrcSpan, TypedConstant, TypedModuleConstant};
use crate::native::nir::{self, ConstantValue, Expr, Repr, Var};
use crate::type_::{Type, ValueConstructor, ValueConstructorVariant, collapse_links};
use ecow::EcoString;

/// A record constructor referenced in a constant.
struct ConstantConstructor {
    module: EcoString,
    name: EcoString,
    arity: usize,
    variant_index: u16,
}

fn record_constructor(constructor: &ValueConstructor) -> Option<ConstantConstructor> {
    match &constructor.variant {
        ValueConstructorVariant::Record {
            module,
            name,
            arity,
            variant_index,
            ..
        } => Some(ConstantConstructor {
            module: module.clone(),
            name: name.clone(),
            arity: *arity as usize,
            variant_index: *variant_index,
        }),
        _ => None,
    }
}

impl Lowerer<'_> {
    /// Whether a constant is a scalar that is cheaper to inline than to
    /// reference.
    fn is_scalar(&self, constant: &TypedConstant) -> bool {
        match constant {
            Constant::Int { .. }
            | Constant::Float { .. }
            | Constant::String { .. }
            | Constant::StringConcatenation { .. }
            // Static data without references: inlining it is as cheap.
            | Constant::BitArray { .. } => true,
            Constant::Record { arguments, .. } => {
                arguments.is_empty()
                    && self
                        .constant_record_constructor(constant)
                        .is_some_and(|c| c.arity == 0)
            }
            Constant::Var {
                constructor: Some(constructor),
                ..
            } => match &constructor.variant {
                ValueConstructorVariant::ModuleConstant { literal, .. } => self.is_scalar(literal),
                ValueConstructorVariant::Record { arity, .. } => *arity == 0,
                _ => false,
            },
            _ => false,
        }
    }

    /// The constructor of a `Constant::Record`. A constant read from the
    /// build cache only names its constructor (`tag`): it is looked up in the
    /// interface of its type's module.
    fn constant_record_constructor(&self, constant: &TypedConstant) -> Option<ConstantConstructor> {
        let Constant::Record {
            record_constructor: constructor,
            tag,
            type_,
            ..
        } = constant
        else {
            return None;
        };
        if let Some(constructor) = constructor {
            return record_constructor(constructor);
        }
        // A constructor with fields used as a function has a function type.
        let type_ = match collapse_links(type_.clone()).as_ref() {
            Type::Fn { return_, .. } => collapse_links(return_.clone()),
            _ => collapse_links(type_.clone()),
        };
        let Type::Named { module, name, .. } = type_.as_ref() else {
            return None;
        };
        let (module, name) = (module.clone(), name.clone());
        let variants = if module == self.name {
            self.local_constructors(&name)?
        } else {
            self.config
                .modules
                .get(&module)?
                .types_value_constructors
                .get(&name)?
                .variants
                .as_slice()
        };
        let (index, variant) = variants
            .iter()
            .enumerate()
            .find(|(_, variant)| variant.name == *tag)?;
        Some(ConstantConstructor {
            module,
            name: tag.clone(),
            arity: variant.parameters.len(),
            variant_index: index as u16,
        })
    }

    pub(super) fn module_constant(&mut self, constant: &TypedModuleConstant) -> Result<()> {
        let value = self.constant_value(&constant.value)?;
        self.constants.push(nir::Constant {
            symbol: self.symbol(&self.name, &constant.name),
            linkage: linkage(constant.publicity),
            value,
        });
        Ok(())
    }

    /// The compile-time value of a constant.
    fn constant_value(&mut self, constant: &TypedConstant) -> Result<ConstantValue> {
        match constant {
            Constant::Int {
                int_value: value,
                location,
                ..
            } => Ok(ConstantValue::Int(int_value(value, *location)?)),
            Constant::Float { float_value, .. } => Ok(ConstantValue::Float(float_value.value())),
            Constant::String { .. } | Constant::StringConcatenation { .. } => {
                Ok(ConstantValue::String(self.constant_string(constant)?))
            }
            Constant::Tuple {
                elements, location, ..
            } => {
                let fields = elements
                    .iter()
                    .map(|element| self.constant_value(element))
                    .collect::<Result<Vec<_>>>()?;
                constant_object(0, fields, *location)
            }
            Constant::List { elements, .. } => {
                let mut list = ConstantValue::Nullary { tag: 0 };
                for element in elements.iter().rev() {
                    list = ConstantValue::Object {
                        tag: 1,
                        fields: vec![self.constant_value(element)?, list],
                    };
                }
                Ok(list)
            }
            Constant::Record {
                arguments,
                location,
                ..
            } => {
                let constructor = self
                    .constant_record_constructor(constant)
                    .expect("constant record has a constructor");
                if arguments.is_empty() {
                    return self.constant_constructor(&constructor, *location);
                }
                let fields = arguments
                    .iter()
                    .map(|argument| self.constant_value(&argument.value))
                    .collect::<Result<Vec<_>>>()?;
                let tag = constructor_tag(
                    &constructor.module,
                    &constructor.name,
                    constructor.variant_index,
                );
                constant_object(tag, fields, *location)
            }
            Constant::Var {
                constructor,
                location,
                ..
            } => {
                let constructor = constructor.as_deref().expect("constant variable resolved");
                match &constructor.variant {
                    // A copy, also of another module's constant (see the
                    // module documentation).
                    ValueConstructorVariant::ModuleConstant { literal, .. }
                    | ValueConstructorVariant::LocalConstant { literal } => {
                        self.constant_value(literal)
                    }
                    ValueConstructorVariant::ModuleFn {
                        name,
                        module,
                        arity,
                        ..
                    } => Ok(ConstantValue::FunctionRef {
                        symbol: self.symbol(module, name),
                        arity: *arity as u32,
                    }),
                    ValueConstructorVariant::Record { .. } => {
                        let constructor =
                            record_constructor(constructor).expect("record constructor");
                        self.constant_constructor(&constructor, *location)
                    }
                    ValueConstructorVariant::LocalVariable { .. } => {
                        unreachable!("local variable in a module constant")
                    }
                }
            }
            Constant::BitArray { segments, location } => {
                let bits = bit_array::constant_bits(segments)
                    .ok_or_else(|| bit_array::invalid_constant(*location))?;
                let size = bits.len();
                Ok(ConstantValue::BitArray {
                    bytes: bits.into_bytes(),
                    size,
                })
            }
            Constant::Invalid { location, .. } => Err(Error::Unsupported {
                feature: "invalid constants".into(),
                location: *location,
            }),
        }
    }

    /// A record constructor referenced without arguments in a constant.
    fn constant_constructor(
        &mut self,
        constructor: &ConstantConstructor,
        location: SrcSpan,
    ) -> Result<ConstantValue> {
        let tag = constructor_tag(
            &constructor.module,
            &constructor.name,
            constructor.variant_index,
        );
        if constructor.arity == 0 {
            return Ok(ConstantValue::Nullary { tag });
        }
        let symbol = self.constructor_wrapper(
            &constructor.module,
            &constructor.name,
            constructor.arity,
            tag,
            location,
        )?;
        Ok(ConstantValue::FunctionRef {
            symbol,
            arity: constructor.arity as u32,
        })
    }

    /// The value of a `String` constant, concatenations folded.
    fn constant_string(&mut self, constant: &TypedConstant) -> Result<EcoString> {
        match constant {
            Constant::String { value, .. } => Ok(string_literal(value)),
            Constant::StringConcatenation { left, right, .. } => {
                let mut string = self.constant_string(left)?;
                string.push_str(&self.constant_string(right)?);
                Ok(string)
            }
            Constant::Var {
                constructor: Some(constructor),
                ..
            } => match &constructor.variant {
                ValueConstructorVariant::ModuleConstant { literal, .. }
                | ValueConstructorVariant::LocalConstant { literal } => {
                    self.constant_string(literal)
                }
                _ => unreachable!("string constant is not a constant"),
            },
            _ => unreachable!("string constant is not a string"),
        }
    }

    /// A reference to the module constant `module.name` from a function.
    pub(super) fn module_constant_ref(
        &mut self,
        module: &EcoString,
        name: &EcoString,
        literal: &TypedConstant,
    ) -> Result<Var> {
        if self.is_scalar(literal) {
            return self.constant_expr(literal);
        }
        let repr = self.repr(&literal.type_());
        let symbol = self.symbol(module, name);
        Ok(self.let_(Expr::Constant(symbol), repr))
    }

    /// A constant expression in a function (a guard, a local constant),
    /// built at runtime.
    pub(super) fn constant_expr(&mut self, constant: &TypedConstant) -> Result<Var> {
        match constant {
            Constant::Int {
                int_value: value,
                location,
                ..
            } => {
                let value = int_value(value, *location)?;
                Ok(self.let_(Expr::Int(value), Repr::Immediate))
            }
            Constant::Float { float_value, .. } => {
                Ok(self.let_(Expr::Float(float_value.value()), Repr::Boxed))
            }
            Constant::String { .. } | Constant::StringConcatenation { .. } => {
                let value = self.constant_string(constant)?;
                Ok(self.let_(Expr::String(value), Repr::Boxed))
            }
            Constant::Tuple {
                elements, location, ..
            } => {
                let fields = elements
                    .iter()
                    .map(|element| self.constant_expr(element))
                    .collect::<Result<Vec<_>>>()?;
                self.construct(0, fields, *location)
            }
            Constant::List { elements, .. } => {
                let elements = elements
                    .iter()
                    .map(|element| self.constant_expr(element))
                    .collect::<Result<Vec<_>>>()?;
                let mut list = self.let_(Expr::Nullary { tag: 0 }, Repr::Immediate);
                for element in elements.into_iter().rev() {
                    list = self.let_(
                        Expr::Construct {
                            tag: 1,
                            fields: vec![element, list],
                        },
                        Repr::Boxed,
                    );
                }
                Ok(list)
            }
            Constant::Record {
                arguments,
                location,
                ..
            } => {
                let constructor = self
                    .constant_record_constructor(constant)
                    .expect("constant record has a constructor");
                if arguments.is_empty() {
                    return self.constructor_value(
                        &constructor.module,
                        &constructor.name,
                        constructor.arity,
                        constructor.variant_index,
                        *location,
                    );
                }
                let fields = arguments
                    .iter()
                    .map(|argument| self.constant_expr(&argument.value))
                    .collect::<Result<Vec<_>>>()?;
                let tag = constructor_tag(
                    &constructor.module,
                    &constructor.name,
                    constructor.variant_index,
                );
                self.construct(tag, fields, *location)
            }
            Constant::Var {
                constructor,
                location,
                name,
                ..
            } => {
                let constructor = constructor.as_deref().expect("constant variable resolved");
                match &constructor.variant {
                    ValueConstructorVariant::LocalVariable { .. } => Ok(self.lookup(name)),
                    ValueConstructorVariant::ModuleConstant {
                        module,
                        name,
                        literal,
                        ..
                    } => self.module_constant_ref(module, name, literal),
                    ValueConstructorVariant::LocalConstant { literal } => {
                        self.constant_expr(literal)
                    }
                    ValueConstructorVariant::ModuleFn {
                        name,
                        module,
                        arity,
                        ..
                    } => {
                        let symbol = self.symbol(module, name);
                        let arity = *arity as u32;
                        Ok(self.let_(Expr::FunctionRef { symbol, arity }, Repr::Boxed))
                    }
                    ValueConstructorVariant::Record { .. } => {
                        let c = record_constructor(constructor).expect("record constructor");
                        self.constructor_value(
                            &c.module,
                            &c.name,
                            c.arity,
                            c.variant_index,
                            *location,
                        )
                    }
                }
            }
            Constant::BitArray { segments, location } => {
                self.constant_bit_array(segments, *location)
            }
            Constant::Invalid { location, .. } => Err(Error::Unsupported {
                feature: "invalid constants".into(),
                location: *location,
            }),
        }
    }
}

fn constant_object(
    tag: u32,
    fields: Vec<ConstantValue>,
    location: SrcSpan,
) -> Result<ConstantValue> {
    if fields.is_empty() {
        return Ok(ConstantValue::Nullary { tag });
    }
    check_field_count(fields.len(), "a record or tuple", location)?;
    Ok(ConstantValue::Object { tag, fields })
}
