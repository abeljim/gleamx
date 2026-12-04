//! Bit arrays: `<<..>>` expressions and constants, and the tests and reads of
//! bit array patterns (`RuntimeCheck::BitArray` and
//! `BoundValue::BitArraySlice` in the decision trees).
//!
//! Segments whose value and size are literals are encoded at compile time
//! (`native::bits`) into [`Segment::Literal`]s; a bit array made of literals
//! only is static data. Segments that can be invalid at runtime are checked
//! before building, panicking like the Erlang target's `badarg`.

use super::builder::{Frame, hole};
use super::case::Paths;
use super::{Error, Lowerer, Result, int_value, string_literal};
use crate::ast::{
    self, BitArraySegment, Constant, IntOperator, SrcSpan, TypedConstant, TypedExpr,
    TypedExprBitArraySegment,
};
use crate::exhaustiveness::{
    BitArrayMatchedValue, BitArrayTest, IntToBitsError, MatchTest, Offset, ReadAction, ReadSize,
    ReadType, SizeOperator, SizeTest, StringEncoding, VariableUsage,
};
use crate::native::bits::Bits;
use crate::native::nir::{
    BitArrayOp, Encoding, Endianness, Expr, PanicKind, PrimOp, Repr, Segment, Stmt, Var,
};
use crate::type_::{Type, ValueConstructorVariant};
use ecow::EcoString;
use num_bigint::BigInt;
use num_traits::ToPrimitive;
use std::sync::Arc;

/// The value of a segment known at compile time.
enum Literal {
    Int(BigInt),
    Float(f64),
    String(EcoString),
    Bits(Bits),
}

/// What a segment holds, from its type and options.
#[derive(Clone, Copy, Debug)]
enum Kind {
    Int,
    Float,
    /// `bits`. (`bytes` is only allowed in patterns.)
    Bits,
    String(Encoding),
    Codepoint(Encoding),
}

fn kind<Value>(segment: &BitArraySegment<Value, Arc<Type>>) -> Kind {
    let type_ = &segment.type_;
    let encoding = |utf16: bool, utf32: bool| {
        if utf16 {
            Encoding::Utf16
        } else if utf32 {
            Encoding::Utf32
        } else {
            Encoding::Utf8
        }
    };
    if type_.is_int() {
        Kind::Int
    } else if type_.is_float() {
        Kind::Float
    } else if type_.is_string() {
        Kind::String(encoding(
            segment.has_utf16_option(),
            segment.has_utf32_option(),
        ))
    } else if type_.is_utf_codepoint() {
        Kind::Codepoint(encoding(
            segment.has_utf16_codepoint_option(),
            segment.has_utf32_codepoint_option(),
        ))
    } else {
        Kind::Bits
    }
}

/// The endianness of a segment: `native` is little endian on the supported
/// targets.
fn endianness<Value>(segment: &BitArraySegment<Value, Arc<Type>>) -> Endianness {
    if segment.has_native_option() {
        Endianness::Little
    } else {
        from_ast_endianness(segment.endianness())
    }
}

pub(super) fn from_ast_endianness(endianness: ast::Endianness) -> Endianness {
    match endianness {
        ast::Endianness::Big => Endianness::Big,
        ast::Endianness::Little => Endianness::Little,
    }
}

fn from_string_encoding(encoding: StringEncoding) -> Encoding {
    match encoding {
        StringEncoding::Utf8 => Encoding::Utf8,
        StringEncoding::Utf16 => Encoding::Utf16,
        StringEncoding::Utf32 => Encoding::Utf32,
    }
}

/// A segment's bits, if its value and size are known: `None` when they are
/// not, or when the segment is invalid (it then panics at runtime).
fn literal_segment<Value>(
    segment: &BitArraySegment<Value, Arc<Type>>,
    literal: &mut impl FnMut(&Value) -> Option<Literal>,
) -> Option<Bits> {
    let size = match segment.size() {
        Some(size) => match literal(size)? {
            Literal::Int(size) => Some((size * segment.unit()).max(BigInt::ZERO).to_u64()?),
            _ => return None,
        },
        None => None,
    };
    let endianness = endianness(segment);
    let mut bits = Bits::new();
    match (kind(segment), literal(&segment.value)?) {
        (Kind::Int, Literal::Int(value)) => {
            bits.push_int(&value, size.unwrap_or(8), endianness);
        }
        (Kind::Float, Literal::Float(value)) => {
            if !bits.push_float(value, size.unwrap_or(64), endianness) {
                return None;
            }
        }
        (Kind::Bits, Literal::Bits(value)) => match size {
            Some(size) if size <= value.len() => bits = value.slice(0, size),
            Some(_) => return None,
            None => bits = value,
        },
        (Kind::String(encoding), Literal::String(value)) => {
            bits.push_string(&value, encoding, endianness);
        }
        _ => return None,
    }
    Some(bits)
}

/// The bits of a bit array expression made of literals only.
fn literal_bit_array(segments: &[TypedExprBitArraySegment]) -> Option<Bits> {
    let mut bits = Bits::new();
    for segment in segments {
        bits.push_bits(&literal_segment(segment, &mut literal_expr)?);
    }
    Some(bits)
}

fn literal_expr(expr: &TypedExpr) -> Option<Literal> {
    match expr {
        TypedExpr::Int { int_value, .. } => Some(Literal::Int(int_value.clone())),
        TypedExpr::NegateInt { value, .. } => match literal_expr(value)? {
            Literal::Int(value) => Some(Literal::Int(-value)),
            _ => None,
        },
        TypedExpr::Float { float_value, .. } => Some(Literal::Float(float_value.value())),
        TypedExpr::String { value, .. } => Some(Literal::String(string_literal(value))),
        TypedExpr::BitArray { segments, .. } => literal_bit_array(segments).map(Literal::Bits),
        _ => None,
    }
}

/// The value of a constant expression, following references to constants.
fn literal_constant(constant: &TypedConstant) -> Option<Literal> {
    match constant {
        Constant::Int { int_value, .. } => Some(Literal::Int(int_value.clone())),
        Constant::Float { float_value, .. } => Some(Literal::Float(float_value.value())),
        Constant::String { value, .. } => Some(Literal::String(string_literal(value))),
        Constant::StringConcatenation { left, right, .. } => {
            match (literal_constant(left)?, literal_constant(right)?) {
                (Literal::String(left), Literal::String(right)) => {
                    let mut string = left;
                    string.push_str(&right);
                    Some(Literal::String(string))
                }
                _ => None,
            }
        }
        Constant::BitArray { segments, .. } => constant_bits(segments).map(Literal::Bits),
        Constant::Var {
            constructor: Some(constructor),
            ..
        } => match &constructor.variant {
            ValueConstructorVariant::ModuleConstant { literal, .. }
            | ValueConstructorVariant::LocalConstant { literal } => literal_constant(literal),
            _ => None,
        },
        _ => None,
    }
}

/// The bits of a constant bit array, `None` if a segment is invalid.
pub(super) fn constant_bits(
    segments: &[BitArraySegment<TypedConstant, Arc<Type>>],
) -> Option<Bits> {
    let mut bits = Bits::new();
    for segment in segments {
        bits.push_bits(&literal_segment(segment, &mut literal_constant)?);
    }
    Some(bits)
}

pub(super) fn invalid_constant(location: SrcSpan) -> Error {
    Error::Unsupported {
        feature: "constant bit arrays with invalid segments".into(),
        location,
    }
}

/// Appends a segment, merging adjacent literals.
fn push_segment(segments: &mut Vec<Segment>, segment: Segment) {
    if let Segment::Literal { bytes, size } = &segment {
        if *size == 0 {
            return;
        }
        if let Some(Segment::Literal {
            bytes: last_bytes,
            size: last_size,
        }) = segments.last_mut()
        {
            let mut bits = Bits::from_bytes(last_bytes, *last_size);
            bits.push_slice(bytes, 0, *size);
            *last_size = bits.len();
            *last_bytes = bits.into_bytes();
            return;
        }
    }
    segments.push(segment);
}

fn literal(bits: Bits) -> Segment {
    let size = bits.len();
    Segment::Literal {
        bytes: bits.into_bytes(),
        size,
    }
}

fn int_operator(operator: IntOperator) -> PrimOp {
    match operator {
        IntOperator::Add => PrimOp::IntAdd,
        IntOperator::Subtract => PrimOp::IntSub,
        IntOperator::Multiply => PrimOp::IntMul,
        IntOperator::Divide => PrimOp::IntDiv,
        IntOperator::Remainder => PrimOp::IntRem,
    }
}

impl Lowerer<'_> {
    fn int(&mut self, value: i64) -> Var {
        self.let_(Expr::Int(value), Repr::Immediate)
    }

    fn bits_op(&mut self, op: BitArrayOp) -> Var {
        let repr = op.result_repr();
        self.let_(Expr::BitArray(op), repr)
    }

    /// Continues only if `condition` holds, else panics with `message`.
    fn check_segment(&mut self, condition: Var, message: &str, location: SrcSpan) -> Result<()> {
        let failure = self.branch(|this| {
            let message = this.let_(Expr::String(message.into()), Repr::Boxed);
            let panic = this.panic_stmt(PanicKind::Panic, Some(message), location);
            Ok(this.finish(panic))
        })?;
        self.ctx().frames.push(Frame::Splice(Stmt::If {
            condition,
            then: Box::new(hole()),
            otherwise: Box::new(failure),
        }));
        Ok(())
    }

    // --- Expressions -----------------------------------------------------

    /// `<<segment, ..>>`
    pub(super) fn bit_array(&mut self, segments: &[TypedExprBitArraySegment]) -> Result<Var> {
        let mut built = vec![];
        for segment in segments {
            let segment = self.segment(segment)?;
            push_segment(&mut built, segment);
        }
        Ok(self.bits_op(BitArrayOp::Build(built)))
    }

    fn segment(&mut self, segment: &TypedExprBitArraySegment) -> Result<Segment> {
        if let Some(bits) = literal_segment(segment, &mut literal_expr) {
            return Ok(literal(bits));
        }
        let location = segment.location;
        let endianness = endianness(segment);
        let value = self.expr(&segment.value)?;
        let size = segment
            .size()
            .map(|size| self.segment_size(size, segment.unit()))
            .transpose()?;
        Ok(match kind(segment) {
            Kind::Int => Segment::Int {
                value,
                size: size.unwrap_or_else(|| self.int(8)),
                endianness,
            },
            Kind::Float => {
                let literal_size = match segment.size().and_then(literal_expr) {
                    Some(Literal::Int(size)) => (size * segment.unit()).to_i64(),
                    _ => None,
                };
                let size = match size {
                    Some(size) if literal_size.is_some_and(|n| [16, 32, 64].contains(&n)) => size,
                    Some(size) => {
                        self.check_float_size(size, location)?;
                        size
                    }
                    None => self.int(64),
                };
                Segment::Float {
                    value,
                    size,
                    endianness,
                }
            }
            Kind::Bits => {
                if let Some(size) = size {
                    let length = self.bits_op(BitArrayOp::Length { bits: value });
                    let fits = self.prim(PrimOp::IntLtEq, vec![size, length]);
                    self.check_segment(
                        fits,
                        "Bit array segment is shorter than its size",
                        location,
                    )?;
                }
                Segment::Bits { value, size }
            }
            Kind::String(encoding) => Segment::String {
                value,
                encoding,
                endianness,
            },
            Kind::Codepoint(encoding) => Segment::Codepoint {
                value,
                encoding,
                endianness,
            },
        })
    }

    /// The size of a segment in bits.
    fn segment_size(&mut self, size: &TypedExpr, unit: u8) -> Result<Var> {
        if let Some(Literal::Int(value)) = literal_expr(size) {
            let bits = int_value(&(value * unit), size.location())?;
            return Ok(self.int(bits));
        }
        let size = self.expr(size)?;
        if unit == 1 {
            return Ok(size);
        }
        let unit = self.int(i64::from(unit));
        Ok(self.prim(PrimOp::IntMul, vec![size, unit]))
    }

    /// Panics unless `size` is 16, 32 or 64.
    fn check_float_size(&mut self, size: Var, location: SrcSpan) -> Result<()> {
        let valid = self.join_value(Repr::Immediate, |this, cont| {
            let mut sizes = [16, 32, 64].into_iter();
            let first = sizes.next().expect("a size");
            let key = this.int(first);
            let is_first = this.prim(PrimOp::EqImmediate, vec![size, key]);
            let statement = this.float_size_or(is_first, sizes, size, cont)?;
            Ok(this.finish(statement))
        })?;
        self.check_segment(valid, "Float segments must be 16, 32 or 64 bits", location)?;
        Ok(())
    }

    /// `condition || size == next || ..` passed to `cont`.
    fn float_size_or(
        &mut self,
        condition: Var,
        mut rest: impl Iterator<Item = i64> + Clone,
        size: Var,
        cont: super::expr::Cont,
    ) -> Result<Stmt> {
        let Some(next) = rest.next() else {
            return Ok(self.ret(condition, cont));
        };
        self.bool_branch(
            condition,
            false,
            |this, cont| {
                let key = this.int(next);
                let is_next = this.prim(PrimOp::EqImmediate, vec![size, key]);
                let statement = this.float_size_or(is_next, rest, size, cont)?;
                Ok(this.finish(statement))
            },
            cont,
        )
    }

    // --- Constants -------------------------------------------------------

    /// A constant bit array in a function: static data.
    pub(super) fn constant_bit_array(
        &mut self,
        segments: &[BitArraySegment<TypedConstant, Arc<Type>>],
        location: SrcSpan,
    ) -> Result<Var> {
        let bits = constant_bits(segments).ok_or_else(|| invalid_constant(location))?;
        Ok(self.bits_op(BitArrayOp::Build(vec![literal(bits)])))
    }

    // --- Patterns --------------------------------------------------------

    /// The condition (a `Bool`) of a bit array test on `bits`, the value of
    /// decision variable `id`.
    pub(super) fn bit_array_test(
        &mut self,
        paths: &mut Paths,
        bits: Var,
        id: usize,
        test: &BitArrayTest,
        location: SrcSpan,
    ) -> Result<Var> {
        match test {
            BitArrayTest::Size(SizeTest { operator, size }) => {
                let length = self.bits_op(BitArrayOp::Length { bits });
                let size = self.offset(paths, bits, id, size, location)?;
                let op = match operator {
                    SizeOperator::GreaterEqual => PrimOp::IntGtEq,
                    SizeOperator::Equal => PrimOp::EqImmediate,
                };
                Ok(self.prim(op, vec![length, size]))
            }
            BitArrayTest::CatchAllIsBytes { size_so_far } => {
                let length = self.bits_op(BitArrayOp::Length { bits });
                let size_so_far = self.offset(paths, bits, id, size_so_far, location)?;
                let rest = self.prim(PrimOp::IntSub, vec![length, size_so_far]);
                let eight = self.int(8);
                let rest = self.prim(PrimOp::IntRem, vec![rest, eight]);
                let zero = self.int(0);
                Ok(self.prim(PrimOp::EqImmediate, vec![rest, zero]))
            }
            BitArrayTest::ReadSizeIsNotNegative { size } => {
                let size = self
                    .read_size(paths, bits, id, size, location)?
                    .expect("a read size that can be negative");
                let zero = self.int(0);
                Ok(self.prim(PrimOp::IntGtEq, vec![size, zero]))
            }
            BitArrayTest::SegmentIsFiniteFloat { read_action } => {
                let (offset, size) = self.read_position(paths, bits, id, read_action, location)?;
                let size = size.expect("a float segment has a size");
                Ok(self.bits_op(BitArrayOp::IsFiniteFloat {
                    bits,
                    offset,
                    size,
                    endianness: from_ast_endianness(read_action.endianness),
                }))
            }
            BitArrayTest::SegmentIsUtfCodepoint { read_action } => {
                let ReadType::UtfCodepoint(encoding) = read_action.type_ else {
                    unreachable!("a codepoint test of a {:?} segment", read_action.type_)
                };
                let length = VariableUsage::CodepointLength {
                    from: read_action.from.clone(),
                    encoding,
                    endianness: read_action.endianness,
                };
                let length = self.codepoint_length(paths, bits, id, &length, location)?;
                let zero = self.int(0);
                Ok(self.prim(PrimOp::IntGt, vec![length, zero]))
            }
            BitArrayTest::Match(MatchTest { value, read_action }) => {
                self.segment_matches(paths, bits, id, value, read_action, location)
            }
        }
    }

    /// The number of bits of the codepoint `length` (a
    /// `VariableUsage::CodepointLength`) of `bits`, 0 if it is invalid,
    /// decoded once per path.
    fn codepoint_length(
        &mut self,
        paths: &mut Paths,
        bits: Var,
        id: usize,
        length: &VariableUsage,
        location: SrcSpan,
    ) -> Result<Var> {
        if let Some(var) = paths.codepoint_length(id, length) {
            return Ok(var);
        }
        let VariableUsage::CodepointLength {
            from,
            encoding,
            endianness,
        } = length
        else {
            unreachable!("not a codepoint length: {length:?}")
        };
        let offset = self.offset(paths, bits, id, from, location)?;
        let var = self.bits_op(BitArrayOp::CodepointLength {
            bits,
            offset,
            encoding: from_string_encoding(*encoding),
            endianness: from_ast_endianness(*endianness),
        });
        paths.insert_codepoint_length(id, length.clone(), var);
        Ok(var)
    }

    /// Whether the segment read by `read_action` is the literal `value`.
    fn segment_matches(
        &mut self,
        paths: &mut Paths,
        bits: Var,
        id: usize,
        value: &BitArrayMatchedValue,
        read_action: &ReadAction,
        location: SrcSpan,
    ) -> Result<Var> {
        let endianness = from_ast_endianness(read_action.endianness);
        match value {
            BitArrayMatchedValue::LiteralString { bytes, .. } => {
                let offset = self.offset(paths, bits, id, &read_action.from, location)?;
                Ok(self.bits_op(BitArrayOp::Matches {
                    bits,
                    offset,
                    expected: bytes.clone(),
                    size: bytes.len() as u64 * 8,
                }))
            }
            BitArrayMatchedValue::LiteralInt {
                bits: Ok(expected), ..
            } => {
                let offset = self.offset(paths, bits, id, &read_action.from, location)?;
                let mut literal_bits = Bits::new();
                for bit in expected.iter() {
                    literal_bits.push_bit(*bit);
                }
                let size = literal_bits.len();
                Ok(self.bits_op(BitArrayOp::Matches {
                    bits,
                    offset,
                    expected: literal_bits.into_bytes(),
                    size,
                }))
            }
            // The segment can never hold this value.
            BitArrayMatchedValue::LiteralInt {
                bits: Err(IntToBitsError::Unrepresentable { .. }),
                ..
            } => Ok(self.let_(Expr::Nullary { tag: 0 }, Repr::Immediate)),
            BitArrayMatchedValue::LiteralInt { value, .. } => {
                let expected = int_value(value, location)?;
                let read = self.read_segment(paths, bits, id, read_action, location)?;
                let expected = self.int(expected);
                Ok(self.prim(PrimOp::EqImmediate, vec![read, expected]))
            }
            BitArrayMatchedValue::LiteralFloat(value) => {
                let expected: f64 = value.replace("_", "").parse().expect("float literal");
                let (offset, size) = self.read_position(paths, bits, id, read_action, location)?;
                let size = size.expect("a float segment has a size");
                let finite = self.bits_op(BitArrayOp::IsFiniteFloat {
                    bits,
                    offset,
                    size,
                    endianness,
                });
                self.join_value(Repr::Immediate, |this, cont| {
                    let statement = this.bool_branch(
                        finite,
                        true,
                        |this, cont| {
                            let read = this.bits_op(BitArrayOp::ReadFloat {
                                bits,
                                offset,
                                size,
                                endianness,
                            });
                            let expected = this.let_(Expr::Float(expected), Repr::Boxed);
                            let equal = this.prim(PrimOp::EqFloat, vec![read, expected]);
                            Ok(this.ret(equal, cont))
                        },
                        cont,
                    )?;
                    Ok(this.finish(statement))
                })
            }
            BitArrayMatchedValue::Assign { value, .. } => {
                self.segment_matches(paths, bits, id, value, read_action, location)
            }
            BitArrayMatchedValue::Variable(_) | BitArrayMatchedValue::Discard(_) => {
                unreachable!("bit array segment variables are bound, not tested")
            }
        }
    }

    /// The value of a segment of the bit array `bits` (decision variable
    /// `id`), read once per path.
    pub(super) fn read_segment(
        &mut self,
        paths: &mut Paths,
        bits: Var,
        id: usize,
        read_action: &ReadAction,
        location: SrcSpan,
    ) -> Result<Var> {
        if let Some(var) = paths.segment(id, read_action) {
            return Ok(var);
        }
        let endianness = from_ast_endianness(read_action.endianness);
        if let ReadType::UtfCodepoint(encoding) = read_action.type_ {
            // The size of a codepoint is only known once decoded.
            let offset = self.offset(paths, bits, id, &read_action.from, location)?;
            let var = self.bits_op(BitArrayOp::ReadCodepoint {
                bits,
                offset,
                encoding: from_string_encoding(encoding),
                endianness,
            });
            paths.insert_segment(id, read_action.clone(), var);
            return Ok(var);
        }
        let (offset, size) = self.read_position(paths, bits, id, read_action, location)?;
        let op = match read_action.type_ {
            ReadType::Int => BitArrayOp::ReadInt {
                bits,
                offset,
                size: size.expect("an int segment has a size"),
                endianness,
                signed: read_action.signed,
            },
            ReadType::Float => BitArrayOp::ReadFloat {
                bits,
                offset,
                size: size.expect("a float segment has a size"),
                endianness,
            },
            ReadType::BitArray => BitArrayOp::Slice { bits, offset, size },
            ReadType::String => {
                return Err(Error::Unsupported {
                    feature: "string variables in bit array patterns".into(),
                    location,
                });
            }
            ReadType::UtfCodepoint(_) => unreachable!("codepoints are read above"),
        };
        let var = self.bits_op(op);
        paths.insert_segment(id, read_action.clone(), var);
        Ok(var)
    }

    /// The offset and size (`None` for the rest of the bit array) of a read.
    fn read_position(
        &mut self,
        paths: &mut Paths,
        bits: Var,
        id: usize,
        read_action: &ReadAction,
        location: SrcSpan,
    ) -> Result<(Var, Option<Var>)> {
        let offset = self.offset(paths, bits, id, &read_action.from, location)?;
        let size = self.read_size(paths, bits, id, &read_action.size, location)?;
        Ok((offset, size))
    }

    /// An offset in bits: its constant part, plus its variables times their
    /// units, plus its calculations.
    fn offset(
        &mut self,
        paths: &mut Paths,
        bits: Var,
        id: usize,
        offset: &Offset,
        location: SrcSpan,
    ) -> Result<Var> {
        let mut pieces = vec![];
        if offset.constant != BigInt::ZERO || offset.is_zero() {
            let constant = int_value(&offset.constant, location)?;
            pieces.push(self.int(constant));
        }
        // Sorted so the output does not depend on the hash map's order:
        // codepoint lengths in pattern order (a later codepoint starts after
        // an earlier one's length, so its offset has more variables), then
        // named variables by name.
        let mut variables: Vec<_> = offset.variables.iter().collect();
        variables.sort_by_key(|(variable, _)| match variable {
            VariableUsage::CodepointLength { from, .. } => (None, from.variables.len()),
            VariableUsage::PatternSegment(name, _) | VariableUsage::OutsideVariable(name) => {
                (Some(name), 0)
            }
        });
        for (variable, times) in variables {
            let value = self.variable_usage(paths, bits, id, variable, location)?;
            let value = if *times == 1 {
                value
            } else {
                let times = self.int(*times as i64);
                self.prim(PrimOp::IntMul, vec![value, times])
            };
            pieces.push(value);
        }
        for calculation in &offset.calculations {
            let left = self.offset(paths, bits, id, &calculation.left, location)?;
            let right = self.offset(paths, bits, id, &calculation.right, location)?;
            pieces.push(self.prim(int_operator(calculation.operator), vec![left, right]));
        }
        let mut pieces = pieces.into_iter();
        let first = pieces.next().expect("an offset piece");
        Ok(pieces.fold(first, |sum, piece| {
            self.prim(PrimOp::IntAdd, vec![sum, piece])
        }))
    }

    /// The number of bits a read takes, `None` for the rest of the bit array.
    fn read_size(
        &mut self,
        paths: &mut Paths,
        bits: Var,
        id: usize,
        size: &ReadSize,
        location: SrcSpan,
    ) -> Result<Option<Var>> {
        Ok(Some(match size {
            ReadSize::ConstantBits(value) => {
                let value = int_value(value, location)?;
                self.int(value)
            }
            ReadSize::VariableBits { variable, unit } => {
                let value = self.variable_usage(paths, bits, id, variable, location)?;
                if *unit == 1 {
                    value
                } else {
                    let unit = self.int(i64::from(*unit));
                    self.prim(PrimOp::IntMul, vec![value, unit])
                }
            }
            ReadSize::BinaryOperator {
                left,
                right,
                operator,
            } => {
                let left = self
                    .read_size(paths, bits, id, left, location)?
                    .expect("a sized operand");
                let right = self
                    .read_size(paths, bits, id, right, location)?
                    .expect("a sized operand");
                self.prim(int_operator(*operator), vec![left, right])
            }
            ReadSize::RemainingBits | ReadSize::RemainingBytes => return Ok(None),
        }))
    }

    /// A variable used in a size: an earlier segment of the same pattern, or
    /// a variable in scope.
    fn variable_usage(
        &mut self,
        paths: &mut Paths,
        bits: Var,
        id: usize,
        variable: &VariableUsage,
        location: SrcSpan,
    ) -> Result<Var> {
        match variable {
            VariableUsage::PatternSegment(_, read_action) => {
                self.read_segment(paths, bits, id, read_action, location)
            }
            VariableUsage::OutsideVariable(name) => Ok(self.lookup(name)),
            VariableUsage::CodepointLength { .. } => {
                self.codepoint_length(paths, bits, id, variable, location)
            }
        }
    }
}
