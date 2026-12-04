//! Bit arrays: [`BitArrayOp`]s and static `BITS` objects (see "Bit arrays" in
//! `docs/native-backend.md`).
//!
//! Most operations call the runtime (`runtime/gleam_rt_bits.c`), whose
//! functions all take and return 64-bit integers, so they are declared like C
//! externals. Inline: a bit array's length, reading 8, 16 and 32 bit integers
//! at a byte aligned position, and writing 8 bit integers at a position known
//! at compile time to be byte aligned.

use std::collections::HashMap;

use gleam_llvm_ir::builder::{
    AddrSpace, Alignment, Builder, CallConv, Constant, ConstantGetElementPtrKind, FastMathKind,
    FunctionAttributes, FunctionInstructionCallKind, FunctionInstructionGetElementPtrKind,
    FunctionInstructionTag as T, IntegerCondition, Intrinsic, Linkage, Mutability, Type,
    TypeStructureKind, UnnamedAddr, Value, WipFunctionBrCondWeights,
};

use super::super::{KIND_BITS, RuntimeFunction, State, header_word};
use super::Body;
use crate::native::nir::{self, BitArrayOp, Encoding, Endianness, Expr, Segment, Stmt, Var};

/// Flags of the runtime's put and read functions.
const LITTLE: u64 = 1;
const SIGNED: u64 = 8;

fn flags(endianness: Endianness, encoding: Encoding, signed: bool) -> u64 {
    let little = match endianness {
        Endianness::Big => 0,
        Endianness::Little => LITTLE,
    };
    let encoding = match encoding {
        Encoding::Utf8 => 0,
        Encoding::Utf16 => 1,
        Encoding::Utf32 => 2,
    };
    little | (encoding << 1) | if signed { SIGNED } else { 0 }
}

/// The variables of `function` bound to an `Int` literal, with its value.
pub(super) fn known_ints(function: &nir::Function) -> HashMap<Var, i64> {
    fn walk(stmt: &Stmt, ints: &mut HashMap<Var, i64>) {
        let mut stmt = stmt;
        loop {
            match stmt {
                Stmt::Let { var, expr, body } => {
                    if let Expr::Int(n) = expr {
                        let _ = ints.insert(*var, *n);
                    }
                    stmt = body;
                }
                Stmt::Dup { body, .. } | Stmt::Drop { body, .. } => stmt = body,
                Stmt::Switch { cases, default, .. } => {
                    for (_, case) in cases {
                        walk(case, ints);
                    }
                    stmt = default;
                }
                Stmt::If {
                    then, otherwise, ..
                } => {
                    walk(then, ints);
                    stmt = otherwise;
                }
                Stmt::Join { body, rest, .. } => {
                    walk(body, ints);
                    stmt = rest;
                }
                Stmt::Return(_) | Stmt::Jump { .. } | Stmt::Panic { .. } => return,
            }
        }
    }
    let mut ints = HashMap::new();
    walk(&function.body, &mut ints);
    ints
}

/// The size of a segment being built: known, or computed.
#[derive(Clone, Copy)]
enum Size {
    Known(u64),
    Value(Value),
}

impl Body<'_, '_, '_> {
    /// Calls the runtime function `name`, which takes and returns `i64`s.
    fn runtime_call(&mut self, name: &str, args: &[Value]) -> Value {
        let callee = self
            .state
            .external(self.wip.builder, &name.into(), args.len());
        self.call(
            callee,
            CallConv::CCC,
            FunctionInstructionCallKind::Normal,
            args,
        )
    }

    /// The integer of a fixnum.
    fn untag(&mut self, word: Value) -> Value {
        let one = self.int(1);
        self.bin(T::Ashr, word, one)
    }

    /// The fixnum of an integer.
    fn tag(&mut self, n: Value) -> Value {
        let one = self.int(1);
        let shifted = self.bin(T::Shl, n, one);
        self.bin(T::Or, shifted, one)
    }

    /// The integer of an `Int` variable holding a fixnum: an offset or a size
    /// of a read, which the pattern's size tests have checked.
    fn raw(&mut self, var: Var) -> Value {
        match self.ints.get(&var) {
            Some(n) => self.int(*n),
            None => {
                let word = self.var(var);
                self.untag(word)
            }
        }
    }

    /// The integer of an `Int` variable, or for a `BIGINT` what the runtime
    /// function `slow` (taking the word) returns.
    fn raw_or(&mut self, var: Var, slow: RuntimeFunction) -> Value {
        if self.is_fixnum(var) {
            return self.raw(var);
        }
        let word = self.var(var);
        let is_fixnum = self.is_immediate(word);
        let fast = self.block();
        let slow_block = self.block();
        let done = self.block();
        let _ = self.wip.br_cond(
            is_fixnum,
            fast,
            slow_block,
            WipFunctionBrCondWeights::ThenLikely,
        );
        self.switch_to(fast);
        let fast_result = self.untag(word);
        let _ = self.wip.br(done);
        self.switch_to(slow_block);
        let slow_result = self.call_runtime(slow, &[word]);
        let _ = self.wip.br(done);
        self.switch_to(done);
        let phi = self.wip.open_phi(Type::I64, b"");
        phi.finish_open(
            &[fast_result, slow_result],
            &[fast, slow_block],
            &mut self.wip,
        );
        phi.to_value()
    }

    /// `max(n, 0)`
    fn clamp(&mut self, n: Value) -> Value {
        let zero = self.int(0);
        let negative = self.icmp(IntegerCondition::Slt, n, zero);
        self.select(negative, zero, n)
    }

    fn bits_length(&mut self, bits: Value) -> Value {
        let pointer = self.at(bits, 8);
        self.load(Type::I64, pointer, 8)
    }

    /// A pointer to the bit array's data.
    fn bits_data(&mut self, bits: Value) -> Value {
        let pointer = self.at(bits, 16);
        self.load(Type::PTR, pointer, 8)
    }

    fn byte_pointer(&mut self, data: Value, index: Value) -> Value {
        self.wip.gep(
            FunctionInstructionGetElementPtrKind::Inbounds,
            Type::I8,
            data,
            &[index],
            b"",
        )
    }

    pub(super) fn bit_array(&mut self, op: &BitArrayOp) -> Value {
        match op {
            BitArrayOp::Build(segments) => self.build(op, segments),
            BitArrayOp::Length { bits } => {
                let bits = self.var(*bits);
                let length = self.bits_length(bits);
                self.tag(length)
            }
            BitArrayOp::ReadInt {
                bits,
                offset,
                size,
                endianness,
                signed,
            } => self.read_int(*bits, *offset, *size, *endianness, *signed),
            BitArrayOp::ReadFloat {
                bits,
                offset,
                size,
                endianness,
            } => {
                let args = self.read_args(*bits, *offset, *size, *endianness, false);
                self.runtime_call("gleam_rt_bits_read_float", &args)
            }
            BitArrayOp::IsFiniteFloat {
                bits,
                offset,
                size,
                endianness,
            } => {
                let args = self.read_args(*bits, *offset, *size, *endianness, false);
                self.runtime_call("gleam_rt_bits_is_finite_float", &args)
            }
            BitArrayOp::Slice { bits, offset, size } => {
                let bits_value = self.var(*bits);
                let offset = self.raw(*offset);
                let size = match size {
                    Some(size) => self.raw(*size),
                    None => {
                        let length = self.bits_length(bits_value);
                        self.bin(T::Sub, length, offset)
                    }
                };
                self.runtime_call("gleam_rt_bits_slice", &[bits_value, offset, size])
            }
            BitArrayOp::Matches {
                bits,
                offset,
                expected,
                size,
            } => {
                let bits = self.var(*bits);
                let offset = self.raw(*offset);
                let expected = self.state.bytes(self.wip.builder, expected).to_value();
                let expected = self.word_of(expected);
                let size = self.int(*size);
                self.runtime_call("gleam_rt_bits_matches", &[bits, offset, expected, size])
            }
            BitArrayOp::CodepointLength {
                bits,
                offset,
                encoding,
                endianness,
            } => {
                let args = self.codepoint_args(*bits, *offset, *encoding, *endianness);
                self.runtime_call("gleam_rt_bits_codepoint_length", &args)
            }
            BitArrayOp::ReadCodepoint {
                bits,
                offset,
                encoding,
                endianness,
            } => {
                let args = self.codepoint_args(*bits, *offset, *encoding, *endianness);
                self.runtime_call("gleam_rt_bits_read_codepoint", &args)
            }
        }
    }

    /// The arguments of a runtime codepoint read: the bit array, offset,
    /// flags.
    fn codepoint_args(
        &mut self,
        bits: Var,
        offset: Var,
        encoding: Encoding,
        endianness: Endianness,
    ) -> [Value; 3] {
        let bits = self.var(bits);
        let offset = self.raw(offset);
        let flags = self.int(flags(endianness, encoding, false));
        [bits, offset, flags]
    }

    /// The arguments of a runtime read: the bit array, offset, size, flags.
    fn read_args(
        &mut self,
        bits: Var,
        offset: Var,
        size: Var,
        endianness: Endianness,
        signed: bool,
    ) -> [Value; 4] {
        let bits = self.var(bits);
        let offset = self.raw(offset);
        let size = self.raw(size);
        let flags = self.int(flags(endianness, Encoding::Utf8, signed));
        [bits, offset, size, flags]
    }

    /// Reads an `Int`. A known size of 8, 16 or 32 bits is loaded directly
    /// when the position is byte aligned.
    fn read_int(
        &mut self,
        bits: Var,
        offset: Var,
        size: Var,
        endianness: Endianness,
        signed: bool,
    ) -> Value {
        let known_size = self.ints.get(&size).copied();
        let args = self.read_args(bits, offset, size, endianness, signed);
        // The runtime returns a `BIGINT` for values outside the fixnum range.
        let Some(load_type) = (match known_size {
            Some(8) => Some(Type::I8),
            Some(16) => Some(Type::I16),
            Some(32) => Some(Type::I32),
            _ => None,
        }) else {
            return self.runtime_call("gleam_rt_bits_read_int", &args);
        };

        let [bits_value, offset_value, ..] = args;
        let start = self.header_tag(bits_value);
        let position = self.bin(T::Add, start, offset_value);
        let seven = self.int(7);
        let misalignment = self.bin(T::And, position, seven);
        let zero = self.int(0);
        let aligned = self.icmp(IntegerCondition::Eq, misalignment, zero);
        let fast = self.block();
        let slow = self.block();
        let done = self.block();
        let _ = self
            .wip
            .br_cond(aligned, fast, slow, WipFunctionBrCondWeights::None);

        self.switch_to(fast);
        let data = self.bits_data(bits_value);
        let three = self.int(3);
        let index = self.bin(T::Lshr, position, three);
        let pointer = self.byte_pointer(data, index);
        let mut loaded = self.load(load_type, pointer, 1);
        if load_type != Type::I8 && endianness == Endianness::Big {
            // The supported targets are little endian.
            loaded = self.wip.call_intrinsic(
                FastMathKind::Normal,
                FunctionAttributes::NONE,
                Intrinsic::Bswap,
                &[load_type],
                &[loaded],
                b"",
            );
        }
        let extend = if signed { T::Sext } else { T::Zext };
        let extended = self.wip.cast(extend, loaded, Type::I64, b"");
        let fast_result = self.tag(extended);
        let fast_end = self.wip.cursor.block;
        let _ = self.wip.br(done);

        self.switch_to(slow);
        let slow_result = self.runtime_call("gleam_rt_bits_read_int", &args);
        let slow_end = self.wip.cursor.block;
        let _ = self.wip.br(done);

        self.switch_to(done);
        let phi = self.wip.open_phi(Type::I64, b"");
        phi.finish_open(
            &[fast_result, slow_result],
            &[fast_end, slow_end],
            &mut self.wip,
        );
        phi.to_value()
    }

    /// Builds a bit array: computes the size of each segment, allocates the
    /// object (zeroed), then writes each segment after the previous one.
    fn build(&mut self, op: &BitArrayOp, segments: &[Segment]) -> Value {
        if op.is_static() {
            let mut bits = crate::native::bits::Bits::new();
            for segment in segments {
                if let Segment::Literal { bytes, size } = segment {
                    bits.push_slice(bytes, 0, *size);
                }
            }
            let size = bits.len();
            return self
                .state
                .bits_constant(self.wip.builder, bits.bytes(), size)
                .to_value();
        }

        let sizes: Vec<Size> = segments
            .iter()
            .map(|segment| self.segment_size(segment))
            .collect();
        let mut total = Size::Known(0);
        for size in &sizes {
            total = self.add_size(total, *size);
        }
        let total = self.size_value(total);
        let bits = self.runtime_call("gleam_rt_bits_alloc", &[total]);

        let mut cursor = Size::Known(0);
        for (segment, size) in segments.iter().zip(sizes) {
            self.put_segment(bits, cursor, segment, size);
            cursor = self.add_size(cursor, size);
        }
        bits
    }

    fn size_value(&mut self, size: Size) -> Value {
        match size {
            Size::Known(n) => self.int(n),
            Size::Value(value) => value,
        }
    }

    fn add_size(&mut self, a: Size, b: Size) -> Size {
        match (a, b) {
            (Size::Known(a), Size::Known(b)) => Size::Known(a + b),
            (a, b) => {
                let a = self.size_value(a);
                let b = self.size_value(b);
                Size::Value(self.bin(T::Add, a, b))
            }
        }
    }

    /// A size operand: known when it is an `Int` literal. A `BIGINT` size is
    /// 0 when negative, else a panic (`gleam_rt_int_size`).
    fn segment_size_of(&mut self, size: Var) -> Size {
        match self.ints.get(&size) {
            Some(n) => Size::Known((*n).max(0) as u64),
            None => {
                let size = self.raw_or(size, RuntimeFunction::IntSize);
                Size::Value(self.clamp(size))
            }
        }
    }

    fn segment_size(&mut self, segment: &Segment) -> Size {
        match segment {
            Segment::Literal { size, .. } => Size::Known(*size),
            Segment::Int { size, .. } | Segment::Float { size, .. } => self.segment_size_of(*size),
            Segment::Bits {
                size: Some(size), ..
            } => self.segment_size_of(*size),
            Segment::Bits { value, size: None } => {
                let value = self.var(*value);
                Size::Value(self.bits_length(value))
            }
            Segment::String {
                value,
                encoding: Encoding::Utf8,
                ..
            } => {
                let value = self.var(*value);
                let pointer = self.at(value, 8);
                let length = self.load(Type::I64, pointer, 8);
                let three = self.int(3);
                Size::Value(self.bin(T::Shl, length, three))
            }
            Segment::String {
                value,
                encoding,
                endianness,
            } => {
                let value = self.var(*value);
                let flags = self.int(flags(*endianness, *encoding, false));
                Size::Value(self.runtime_call("gleam_rt_bits_string_size", &[value, flags]))
            }
            Segment::Codepoint {
                encoding: Encoding::Utf32,
                ..
            } => Size::Known(32),
            Segment::Codepoint {
                value,
                encoding,
                endianness,
            } => {
                let value = self.var(*value);
                let flags = self.int(flags(*endianness, *encoding, false));
                Size::Value(self.runtime_call("gleam_rt_bits_codepoint_size", &[value, flags]))
            }
        }
    }

    fn put_segment(&mut self, bits: Value, cursor: Size, segment: &Segment, size: Size) {
        let cursor_value = self.size_value(cursor);
        match segment {
            Segment::Literal { bytes, size } => {
                let bytes = self.state.bytes(self.wip.builder, bytes).to_value();
                let bytes = self.word_of(bytes);
                let size = self.int(*size);
                let _ = self.runtime_call(
                    "gleam_rt_bits_put_bytes",
                    &[bits, cursor_value, bytes, size],
                );
            }
            Segment::Int {
                value, endianness, ..
            } => {
                if let (Size::Known(cursor), Size::Known(8)) = (cursor, size)
                    && cursor % 8 == 0
                {
                    // A byte at a known byte: store it.
                    let raw = self.raw_or(*value, RuntimeFunction::IntLow64);
                    let byte = self.wip.cast(T::Trunc, raw, Type::I8, b"");
                    let data = self.at(bits, 24);
                    let index = self.int(cursor / 8);
                    let pointer = self.byte_pointer(data, index);
                    self.store(byte, pointer, 1);
                    return;
                }
                let value = self.var(*value);
                let size = self.size_value(size);
                let flags = self.int(flags(*endianness, Encoding::Utf8, false));
                let _ = self.runtime_call(
                    "gleam_rt_bits_put_int",
                    &[bits, cursor_value, value, size, flags],
                );
            }
            Segment::Float {
                value, endianness, ..
            } => {
                let value = self.var(*value);
                let size = self.size_value(size);
                let flags = self.int(flags(*endianness, Encoding::Utf8, false));
                let _ = self.runtime_call(
                    "gleam_rt_bits_put_float",
                    &[bits, cursor_value, value, size, flags],
                );
            }
            Segment::Bits { value, .. } => {
                let value = self.var(*value);
                let size = self.size_value(size);
                let _ =
                    self.runtime_call("gleam_rt_bits_put_bits", &[bits, cursor_value, value, size]);
            }
            Segment::String {
                value,
                encoding,
                endianness,
            } => {
                let value = self.var(*value);
                let flags = self.int(flags(*endianness, *encoding, false));
                let _ = self.runtime_call(
                    "gleam_rt_bits_put_string",
                    &[bits, cursor_value, value, flags],
                );
            }
            Segment::Codepoint {
                value,
                encoding,
                endianness,
            } => {
                let value = self.var(*value);
                let flags = self.int(flags(*endianness, *encoding, false));
                let _ = self.runtime_call(
                    "gleam_rt_bits_put_codepoint",
                    &[bits, cursor_value, value, flags],
                );
            }
        }
    }
}

impl State<'_> {
    /// The word of a new static `BITS` object holding `size` bits of `bytes`:
    /// header (rc 0), length, a pointer to its own bytes, the bytes.
    pub(in crate::native::llvm) fn bits_constant(
        &mut self,
        b: &mut Builder,
        bytes: &[u8],
        size: u64,
    ) -> Constant {
        let mut data = bytes
            .get(..size.div_ceil(8) as usize)
            .unwrap_or(bytes)
            .to_vec();
        // At least one byte, so the array type is not empty.
        data.push(0);
        let data_string = b.string(&data);
        let data = b.string_const(data_string);
        let data_type = data.type_of(b);
        let ty = b.struct_type(
            TypeStructureKind::Normal,
            &[Type::I64, Type::I64, Type::PTR, data_type],
        );
        let name = self.private_name("bits");
        let name = b.strtab_string(name.as_bytes());
        let variable = b.add_variable(name, ty, AddrSpace::DEFAULT);
        let pointer = variable.to_const(b);
        let offset = b.int_const(Type::I64, 24u64);
        let data_pointer = b.gep_const(
            ConstantGetElementPtrKind::Inbounds,
            Type::I8,
            pointer,
            None,
            &[offset],
        );
        let header = b.int_const(Type::I64, header_word(0, 0, KIND_BITS, 0));
        let length = b.int_const(Type::I64, size);
        let init = b.struct_const(ty, &[header, length, data_pointer, data]);
        variable.set_initializer(init, b);
        variable.set_mutability(Mutability::Constant, b);
        variable.set_alignment(Alignment::from_byte_units(8), b);
        let global = variable.ptr_const(b).global;
        global.set_linkage(Linkage::Private, b);
        global.set_unnamed_addr(UnnamedAddr::UnnamedAddr, b);
        Self::word_of(b, pointer)
    }
}
