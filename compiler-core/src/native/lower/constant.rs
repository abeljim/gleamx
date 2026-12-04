//! Module constants, and constant expressions inside functions (guards,
//! references to constants).
//!
//! A module constant is static data. References to a constant of this module
//! are inlined when evaluating another constant; constants of other modules
//! are referenced by symbol unless they are a scalar (`Int`, `Float`,
//! `String`, `BitArray`, constructor without fields), which is inlined.

use super::{
    Error, Lowerer, Result, bit_array, check_field_count, constructor_tag, int_value, linkage,
    string_literal,
};
use crate::ast::{Constant, SrcSpan, TypedConstant, TypedModuleConstant};
use crate::native::nir::{self, ConstantValue, Expr, Repr, Var};
use crate::type_::{ValueConstructor, ValueConstructorVariant};
use ecow::EcoString;

/// A record constructor referenced in a constant.
struct ConstantConstructor<'c> {
    module: &'c EcoString,
    name: &'c EcoString,
    arity: usize,
    variant_index: u16,
}

fn record_constructor(constructor: &ValueConstructor) -> Option<ConstantConstructor<'_>> {
    match &constructor.variant {
        ValueConstructorVariant::Record {
            module,
            name,
            arity,
            variant_index,
            ..
        } => Some(ConstantConstructor {
            module,
            name,
            arity: *arity as usize,
            variant_index: *variant_index,
        }),
        _ => None,
    }
}

/// Whether a constant is a scalar that is cheaper to inline than to
/// reference.
fn is_scalar(constant: &TypedConstant) -> bool {
    match constant {
        Constant::Int { .. }
        | Constant::Float { .. }
        | Constant::String { .. }
        | Constant::StringConcatenation { .. }
        // Static data without references: inlining it is as cheap.
        | Constant::BitArray { .. } => true,
        Constant::Record {
            arguments,
            record_constructor: Some(constructor),
            ..
        } => arguments.is_empty() && record_constructor(constructor).is_some_and(|c| c.arity == 0),
        Constant::Var {
            constructor: Some(constructor),
            ..
        } => match &constructor.variant {
            ValueConstructorVariant::ModuleConstant { literal, .. } => is_scalar(literal),
            ValueConstructorVariant::Record { arity, .. } => *arity == 0,
            _ => false,
        },
        _ => false,
    }
}

impl Lowerer<'_> {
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
                record_constructor: constructor,
                location,
                ..
            } => {
                let constructor = constructor
                    .as_deref()
                    .and_then(record_constructor)
                    .expect("constant record has a constructor");
                if arguments.is_empty() {
                    return self.constant_constructor(&constructor, *location);
                }
                let fields = arguments
                    .iter()
                    .map(|argument| self.constant_value(&argument.value))
                    .collect::<Result<Vec<_>>>()?;
                let tag = constructor_tag(
                    constructor.module,
                    constructor.name,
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
                    ValueConstructorVariant::ModuleConstant {
                        module,
                        name,
                        literal,
                        ..
                    } => {
                        if *module == self.name || is_scalar(literal) {
                            self.constant_value(literal)
                        } else {
                            Ok(ConstantValue::ConstantRef(self.symbol(module, name)))
                        }
                    }
                    ValueConstructorVariant::LocalConstant { literal } => {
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
        constructor: &ConstantConstructor<'_>,
        location: SrcSpan,
    ) -> Result<ConstantValue> {
        let tag = constructor_tag(
            constructor.module,
            constructor.name,
            constructor.variant_index,
        );
        if constructor.arity == 0 {
            return Ok(ConstantValue::Nullary { tag });
        }
        let symbol = self.constructor_wrapper(
            constructor.module,
            constructor.name,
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
        if is_scalar(literal) {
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
                record_constructor: constructor,
                location,
                ..
            } => {
                let constructor = constructor
                    .as_deref()
                    .and_then(record_constructor)
                    .expect("constant record has a constructor");
                if arguments.is_empty() {
                    return self.constructor_value(
                        constructor.module,
                        constructor.name,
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
                    constructor.module,
                    constructor.name,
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
                            c.module,
                            c.name,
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
