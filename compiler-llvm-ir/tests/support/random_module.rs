//! Random, valid-by-construction `Builder` call sequences, decoded from a
//! byte tape. Shared by `tests/proptest_builder.rs` (proptest supplies the
//! bytes) and `fuzz/fuzz_targets/builder.rs` (libFuzzer supplies them).
//!
//! Every choice reads the tape; an exhausted tape reads zeros, and choice 0 is
//! always the simplest option, so any byte string decodes to a module and
//! shrinking the bytes shrinks the module. Types are tracked alongside values,
//! so every instruction type-checks, and values are only used where they
//! dominate (the entry block's values everywhere, a block's own values in
//! that block, and a predecessor's values in a phi) or in unreachable blocks,
//! which may use any value, including one defined in a block laid out after
//! them (a forward reference).
//!
//! [`Mode::LlvmValid`] restricts generation to modules LLVM 22 accepts and
//! for which the text and the bitcode agree. Every reference bug UPSTREAM.md
//! lists under "gleamx fixes" is fixed, so this mode covers those APIs too:
//! named structs whose field types are interned after them, unnamed
//! identified structs, phis of a struct type that contains a struct type
//! twice, `phi fast`, scalable vectors and `x86_mmx` in signatures, `bfloat`
//! constants, `getelementptr` constants with `inrange`, `freeze`, `nuw nsw`,
//! `fcmp false`/`true`, branch weights, `unpredictable` switches, forward
//! references, unnamed globals and blocks, `takeName`, `Global.delete`,
//! partitions, calling conventions LLVM 22 has no keyword for, the
//! `captures`, `memory`, `nofpclass`, `allockind`, `initializes`,
//! `dead_on_return`, `range` and `nooutline` attributes, named metadata names
//! that are not identifiers, `none` tuple entries, `DIFile`s without a
//! directory or a filename, `DISubroutineType`s without types, debug types
//! with a file and a line, vector and `void *` debug types, `DILexicalBlock`s,
//! and bare metadata strings as call operands. It leaves out only:
//!
//! - what is invalid by construction (`oracle/known_failures.txt`): `x86_amx`
//!   outside AMX intrinsics and token-typed globals;
//! - `phi fast` with a debug location: LLVM 22's parser drops the fast-math
//!   flags of a phi with a metadata attachment, so the text would lose them
//!   (an LLVM bug; the builder's text and bitcode are right);
//! - calling conventions the verifier restricts (see [`CALL_CONVS`]).
//!
//! Neither mode uses `denormal_fpenv`, which the builder refuses (see
//! UPSTREAM.md). [`Mode::Any`] adds the first two groups, which only matter
//! for "never panics" and interning checks.

#![allow(dead_code)]

use gleam_llvm_ir::builder::{String as IrString, *};
use num_bigint::BigInt;

/// What the generated module must satisfy.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// Anything the builder accepts without panicking.
    Any,
    /// Only modules LLVM 22 verifies and whose text and bitcode agree.
    LlvmValid,
}

/// The decision tape.
pub struct Tape<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Tape<'a> {
    pub fn new(bytes: &'a [u8]) -> Tape<'a> {
        Tape { bytes, pos: 0 }
    }

    fn byte(&mut self) -> u8 {
        let byte = self.bytes.get(self.pos).copied().unwrap_or(0);
        self.pos += 1;
        byte
    }

    fn u64(&mut self) -> u64 {
        (0..8).fold(0, |acc, _| acc << 8 | u64::from(self.byte()))
    }

    /// A number in `0..n` (0 when `n` is 0 or 1).
    fn below(&mut self, n: usize) -> usize {
        match n {
            0 | 1 => 0,
            2..=256 => usize::from(self.byte()) % n,
            _ => (self.u64() % n as u64) as usize,
        }
    }

    /// True with probability `1 / n`, and false on an exhausted tape.
    fn chance(&mut self, n: usize) -> bool {
        self.below(n) == n - 1
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }
}

/// One interning call, replayed by [`Generated::check_interning`].
type Replay = Box<dyn Fn(&mut Builder) -> Result<(), std::string::String>>;

/// A generated module, plus the interning calls that built it.
pub struct Generated {
    pub builder: Builder,
    replays: Vec<(&'static str, Replay)>,
}

/// The sizes of the builder's intern tables.
#[derive(PartialEq, Eq, Debug)]
struct TableSizes {
    strings: usize,
    strtab_strings: usize,
    types: usize,
    type_extra: usize,
    attributes: usize,
    function_attributes: usize,
    constants: usize,
    constant_extra: usize,
    constant_limbs: usize,
    metadata: usize,
    metadata_extra: usize,
    metadata_strings: usize,
}

impl TableSizes {
    fn of(b: &Builder) -> TableSizes {
        TableSizes {
            strings: b.string_indices.len(),
            strtab_strings: b.strtab_string_indices.len(),
            types: b.type_items.len(),
            type_extra: b.type_extra.len(),
            attributes: b.attributes.len(),
            function_attributes: b.function_attributes_set.len(),
            constants: b.constant_items.len(),
            constant_extra: b.constant_extra.len(),
            constant_limbs: b.constant_limbs.len(),
            metadata: b.metadata_items.len(),
            metadata_extra: b.metadata_extra.len(),
            metadata_strings: b.metadata_string_indices.len(),
        }
    }
}

impl Generated {
    /// Replays every interning call made while generating: each must return
    /// what it returned the first time, and no intern table may grow.
    pub fn check_interning(&mut self) -> Result<(), std::string::String> {
        let before = TableSizes::of(&self.builder);
        for (what, replay) in &self.replays {
            replay(&mut self.builder).map_err(|error| format!("{what}: {error}"))?;
        }
        let after = TableSizes::of(&self.builder);
        if before != after {
            return Err(format!(
                "replaying {} interning calls grew the tables: {before:?} -> {after:?}",
                self.replays.len()
            ));
        }
        Ok(())
    }

    pub fn replay_count(&self) -> usize {
        self.replays.len()
    }
}

/// Decodes `bytes` into a module.
pub fn generate(bytes: &[u8], mode: Mode) -> Generated {
    let mut tape = Tape::new(bytes);
    let strip = tape.chance(4);
    let target = Target::x86_64_linux_gnu();
    let builder = Builder::init(Options {
        name: b"random_module",
        strip,
        ..Options::new(&target)
    });
    let mut g = Gen {
        t: tape,
        mode,
        strip,
        replays: Vec::new(),
        ints: Vec::new(),
        floats: Vec::new(),
        vectors: Vec::new(),
        int_vectors: Vec::new(),
        float_vectors: Vec::new(),
        aggregates: Vec::new(),
        variables: Vec::new(),
        functions: Vec::new(),
        debug: None,
        name_counter: 0,
    };
    let mut b = builder;
    g.module(&mut b);
    Generated {
        builder: b,
        replays: g.replays,
    }
}

/// Module-wide debug info, when the module has any.
#[derive(Clone, Copy)]
struct Debug {
    file: Metadata,
    cu: Metadata,
    int_ty: Metadata,
    float_ty: Metadata,
    pair_ty: Metadata,
    vector_ty: Metadata,
    void_ptr_ty: Metadata,
}

struct Gen<'t> {
    t: Tape<'t>,
    mode: Mode,
    strip: bool,
    replays: Vec<(&'static str, Replay)>,
    /// Integer types (always includes the builder's pre-interned ones).
    ints: Vec<Type>,
    /// Floating-point types.
    floats: Vec<Type>,
    /// Fixed vectors of integers, floats or pointers.
    vectors: Vec<Type>,
    int_vectors: Vec<Type>,
    float_vectors: Vec<Type>,
    /// Arrays and structs (named or literal) with sized, non-empty bodies.
    aggregates: Vec<Type>,
    variables: Vec<VariableIndex>,
    functions: Vec<FunctionIndex>,
    debug: Option<Debug>,
    name_counter: u32,
}

/// Integer `bin` tags.
const INT_BIN: &[FunctionInstructionTag] = {
    use FunctionInstructionTag as T;
    &[
        T::Add,
        T::AddNsw,
        T::AddNuw,
        T::AddNuwNsw,
        T::Sub,
        T::SubNsw,
        T::SubNuw,
        T::SubNuwNsw,
        T::Mul,
        T::MulNsw,
        T::MulNuw,
        T::MulNuwNsw,
        T::And,
        T::Or,
        T::Xor,
        T::Shl,
        T::ShlNsw,
        T::ShlNuw,
        T::ShlNuwNsw,
        T::Lshr,
        T::LshrExact,
        T::Ashr,
        T::AshrExact,
        T::Udiv,
        T::UdivExact,
        T::Sdiv,
        T::SdivExact,
        T::Urem,
        T::Srem,
    ]
};

const FLOAT_BIN: &[FunctionInstructionTag] = {
    use FunctionInstructionTag as T;
    &[
        T::Fadd,
        T::FaddFast,
        T::Fsub,
        T::FsubFast,
        T::Fmul,
        T::FmulFast,
        T::Fdiv,
        T::FdivFast,
        T::Frem,
        T::FremFast,
    ]
};

const INT_CONDS: &[IntegerCondition] = {
    use IntegerCondition as C;
    &[
        C::Eq,
        C::Ne,
        C::Ugt,
        C::Uge,
        C::Ult,
        C::Ule,
        C::Sgt,
        C::Sge,
        C::Slt,
        C::Sle,
    ]
};

const FLOAT_CONDS: &[FloatCondition] = {
    use FloatCondition as C;
    &[
        C::False,
        C::Oeq,
        C::Ogt,
        C::Oge,
        C::Olt,
        C::Ole,
        C::One,
        C::Ord,
        C::Uno,
        C::Ueq,
        C::Ugt,
        C::Uge,
        C::Ult,
        C::Ule,
        C::Une,
        C::True,
    ]
};

const SYNC_SCOPES: &[SyncScope] = &[SyncScope::System, SyncScope::Singlethread];

/// Calling conventions for the module's functions, including the ones LLVM 22
/// has no keyword for (printed as `cc<N>`). Left out are the ones LLVM 22's
/// verifier restricts: kernels (`amdgpu_kernel`, `spir_kernel`,
/// `ptx_kernel`) and AMDGPU shaders cannot be called, kernels must return
/// `void`, and `x86_intrcc` needs a `byval` first parameter.
const CALL_CONVS: &[CallConv] = &[
    CallConv::CCC,
    CallConv::FASTCC,
    CallConv::COLDCC,
    CallConv::GHCCC,
    CallConv::WEBKIT_JSCC,
    CallConv::ANYREGCC,
    CallConv::PRESERVE_MOSTCC,
    CallConv::PRESERVE_ALLCC,
    CallConv::SWIFTCC,
    CallConv::CXX_FAST_TLSCC,
    CallConv::TAILCC,
    CallConv::CFGUARD_CHECKCC,
    CallConv::SWIFTTAILCC,
    CallConv::PRESERVE_NONECC,
    CallConv::X86_STDCALLCC,
    CallConv::X86_FASTCALLCC,
    CallConv::ARM_APCSCC,
    CallConv::ARM_AAPCSCC,
    CallConv::ARM_AAPCS_VFPCC,
    CallConv::MSP430_INTRCC,
    CallConv::X86_THISCALLCC,
    CallConv::PTX_DEVICE,
    CallConv::SPIR_FUNC,
    CallConv::INTEL_OCL_BICC,
    CallConv::X86_64_SYSVCC,
    CallConv::WIN64CC,
    CallConv::X86_VECTORCALLCC,
    CallConv::HHVMCC,
    CallConv::HHVM_CCC,
    CallConv::AVR_INTRCC,
    CallConv::AVR_SIGNALCC,
    CallConv::AVR_BUILTINCC,
    CallConv::X86_REGCALLCC,
    CallConv::MSP430_BUILTINCC,
    CallConv::AARCH64_VECTOR_PCS,
    CallConv::AARCH64_SVE_VECTOR_PCS,
    CallConv::M68K_INTRCC,
    CallConv::AARCH64_SME_PRESERVEMOST_FROM_X0,
    CallConv::AARCH64_SME_PRESERVEMOST_FROM_X2,
    CallConv::M68K_RTDCC,
    CallConv::RISCV_VECTORCALLCC,
];

/// The calling conventions LLVM 22's verifier forbids on a vararg function
/// ("Calling convention does not support varargs or perfect forwarding!").
const NO_VARARG_CALL_CONVS: &[CallConv] = &[
    CallConv::FASTCC,
    CallConv::COLDCC,
    CallConv::INTEL_OCL_BICC,
    CallConv::PTX_DEVICE,
];

/// Types `load atomic`/`store atomic`/`atomicrmw xchg` accept, with their
/// size in bytes (the alignment the generator gives them).
const ATOMIC_TYPES: &[(Type, u64)] = &[
    (Type::I8, 1),
    (Type::I16, 2),
    (Type::I32, 4),
    (Type::I64, 8),
    (Type::PTR, 8),
    (Type::FLOAT, 4),
    (Type::DOUBLE, 8),
];

/// Names, including ones that need quoting and duplicates (the builder makes
/// them unique).
const NAMES: &[&str] = &["v", "x", "x", "a.b", "with space", "0digit", "_", "q\"uote"];

impl Gen<'_> {
    /// Records an interning call: runs it now and replays it later.
    fn intern<T: PartialEq + std::fmt::Debug + 'static>(
        &mut self,
        b: &mut Builder,
        what: &'static str,
        f: impl Fn(&mut Builder) -> T + 'static,
    ) -> T {
        let first = f(b);
        let expected = format!("{first:?}");
        let check = move |b: &mut Builder| {
            let again = f(b);
            let again = format!("{again:?}");
            if again == expected {
                Ok(())
            } else {
                Err(format!("returned {again}, first {expected}"))
            }
        };
        self.replays.push((what, Box::new(check)));
        first
    }

    fn valid(&self) -> bool {
        self.mode == Mode::LlvmValid
    }

    fn name(&mut self) -> &'static [u8] {
        if self.t.chance(3) {
            b""
        } else {
            self.t.pick(NAMES).as_bytes()
        }
    }

    /// A unique non-empty name, for symbols that must not be anonymous.
    fn symbol(&mut self, b: &mut Builder, prefix: &str) -> StrtabString {
        self.name_counter += 1;
        let base = self.t.pick(NAMES);
        let name = format!("{prefix}{}.{base}", self.name_counter);
        self.intern(b, "strtab_string", move |b| {
            b.strtab_string(name.as_bytes())
        })
    }

    fn string(&mut self, b: &mut Builder, text: &str) -> IrString {
        let text = text.to_owned();
        self.intern(b, "string", move |b| b.string(text.as_bytes()))
    }

    fn metadata_string(&mut self, b: &mut Builder, text: &str) -> MetadataString {
        let text = text.to_owned();
        self.intern(b, "metadata_string", move |b| {
            b.metadata_string(text.as_bytes())
        })
    }

    // Types

    fn types(&mut self, b: &mut Builder) {
        self.ints = vec![
            Type::I1,
            Type::I8,
            Type::I16,
            Type::I32,
            Type::I64,
            Type::I128,
        ];
        for _ in 0..self.t.below(3) {
            let bits = 1 + self.t.below(200) as u32;
            let ty = self.intern(b, "int_type", move |b| b.int_type(bits));
            self.ints.push(ty);
        }
        self.floats = vec![Type::FLOAT, Type::DOUBLE, Type::HALF];
        if self.t.chance(2) {
            self.floats
                .extend([Type::FP128, Type::X86_FP80, Type::PPC_FP128]);
        }
        if self.t.chance(3) {
            self.floats.push(Type::BFLOAT);
        }
        for _ in 0..self.t.below(4) {
            let len = 1 + self.t.below(8) as u32;
            let class = self.t.below(3);
            let child = match class {
                0 => self.t.pick(&[Type::I32, Type::I8, Type::I64, Type::I1]),
                1 => self.t.pick(&[Type::FLOAT, Type::DOUBLE]),
                _ => Type::PTR,
            };
            let ty = self.intern(b, "vector_type", move |b| {
                b.vector_type(TypeVectorKind::Normal, len, child)
            });
            self.vectors.push(ty);
            match class {
                0 => self.int_vectors.push(ty),
                1 => self.float_vectors.push(ty),
                _ => {}
            }
        }
        for _ in 0..self.t.below(4) {
            let ty = self.aggregate_type(b, 0);
            self.aggregates.push(ty);
        }
    }

    /// A first-class scalar or vector type.
    fn scalar_type(&mut self) -> Type {
        match self.t.below(8) {
            0..=2 => self.t.pick(&self.ints.clone()),
            3 | 4 => self.t.pick(&self.floats.clone()),
            5 => Type::PTR,
            6 if !self.vectors.is_empty() => self.t.pick(&self.vectors.clone()),
            _ => Type::I32,
        }
    }

    /// A first-class type, sometimes an aggregate.
    fn value_type(&mut self) -> Type {
        if !self.aggregates.is_empty() && self.t.chance(5) {
            self.t.pick(&self.aggregates.clone())
        } else {
            self.scalar_type()
        }
    }

    fn aggregate_type(&mut self, b: &mut Builder, depth: u32) -> Type {
        let field = |g: &mut Self, b: &mut Builder| {
            if depth < 2 && g.t.chance(4) {
                g.aggregate_type(b, depth + 1)
            } else {
                g.scalar_type()
            }
        };
        match self.t.below(4) {
            0 => {
                let len = 1 + self.t.below(4) as u64;
                let child = field(self, b);
                self.intern(b, "array_type", move |b| b.array_type(len, child))
            }
            1 | 2 => {
                let kind = if self.t.chance(3) {
                    TypeStructureKind::Packed
                } else {
                    TypeStructureKind::Normal
                };
                let fields: Vec<Type> = (0..1 + self.t.below(4)).map(|_| field(self, b)).collect();
                self.intern(b, "struct_type", move |b| b.struct_type(kind, &fields))
            }
            _ => {
                // An identified struct, sometimes unnamed (`%0`).
                let name = if self.t.chance(4) {
                    IrString::EMPTY
                } else {
                    self.name_counter += 1;
                    let name = format!("T{}.{}", self.name_counter, self.t.pick(NAMES));
                    self.string(b, &name)
                };
                // The field types are interned before or after the struct
                // (the usual order for a recursive type, which the TYPE block
                // has to reorder).
                let fields_first = self.t.chance(2);
                let early_fields: Vec<Type> = if fields_first {
                    (0..1 + self.t.below(3)).map(|_| field(self, b)).collect()
                } else {
                    Vec::new()
                };
                let named = b.opaque_type(name);
                let fields: Vec<Type> = if fields_first {
                    early_fields
                } else {
                    (0..1 + self.t.below(3)).map(|_| field(self, b)).collect()
                };
                let body = self.intern(b, "struct_type", move |b| {
                    b.struct_type(TypeStructureKind::Normal, &fields)
                });
                b.named_type_set_body(named, body);
                named
            }
        }
    }

    // Constants

    fn int_const(&mut self, b: &mut Builder, ty: Type) -> Constant {
        let bits = ty.scalar_bits(b);
        let mut value: BigInt = match self.t.below(4) {
            0 => BigInt::from(self.t.below(4)),
            1 => -BigInt::from(self.t.below(3)),
            _ => {
                let mut value = BigInt::from(0);
                for _ in 0..bits.div_ceil(64) {
                    value = (value << 64) + BigInt::from(self.t.u64());
                }
                value
            }
        };
        // Into 0..2^bits, then sometimes as a negative number (the builder
        // accepts both the signed and the unsigned range).
        let modulus = BigInt::from(1) << bits;
        value = ((value % &modulus) + &modulus) % &modulus;
        if self.t.chance(2) && value >= (BigInt::from(1) << (bits - 1)) {
            value -= modulus;
        }
        self.intern(b, "big_int_const", move |b| b.big_int_const(ty, &value))
    }

    fn float_const(&mut self, b: &mut Builder, ty: Type) -> Constant {
        let value = match self.t.below(6) {
            0 => 0.0,
            1 => -0.0,
            2 => 1.5,
            3 => f64::INFINITY,
            4 => f64::from_bits(self.t.u64()),
            _ => self.t.u64() as f64 / 1024.0,
        };
        let value = if ty == Type::BFLOAT {
            // `bfloatConst` asserts that the value is exactly a bfloat (an
            // `f32` whose low 16 bits are zero).
            let bits = (self.t.u64() as u32) & 0xffff_0000;
            let value = f32::from_bits(bits);
            if value.is_nan() {
                0.0
            } else {
                f64::from(value)
            }
        } else {
            value
        };
        self.intern(b, "fp_const", move |b| b.fp_const(ty, value))
    }

    /// A pointer constant: null, or a global's address.
    fn ptr_const(&mut self, b: &mut Builder, ty: Type) -> Constant {
        if ty != Type::PTR || self.t.chance(3) {
            return self.intern(b, "null_const", move |b| b.null_const(ty));
        }
        let global = if !self.functions.is_empty() && self.t.chance(2) {
            let f = self.t.pick(&self.functions.clone());
            f.to_const(b)
        } else if !self.variables.is_empty() {
            let v = self.t.pick(&self.variables.clone());
            v.to_const(b)
        } else {
            return self.intern(b, "null_const", move |b| b.null_const(ty));
        };
        if self.t.chance(3) {
            let index = self.int_const(b, Type::I64);
            let kind = self.t.pick(&[
                ConstantGetElementPtrKind::Normal,
                ConstantGetElementPtrKind::Inbounds,
            ]);
            let inrange = if self.t.chance(3) {
                let start = self.t.below(64) as i64 - 32;
                let end = start + 1 + self.t.below(64) as i64;
                Some(ConstantGetElementPtrInRange { start, end })
            } else {
                None
            };
            self.intern(b, "gep_const", move |b| {
                b.gep_const(kind, Type::I8, global, inrange, &[index])
            })
        } else {
            global
        }
    }

    /// A constant of `ty`.
    fn constant(&mut self, b: &mut Builder, ty: Type, depth: u32) -> Constant {
        match self.t.below(12) {
            0 => return self.intern(b, "undef_const", move |b| b.undef_const(ty)),
            1 => return self.intern(b, "poison_const", move |b| b.poison_const(ty)),
            2 => {
                return self.intern(b, "zero_init_const", move |b| b.zero_init_const(ty));
            }
            _ => {}
        }
        if ty.is_integer(b) {
            if depth < 2 && self.t.chance(6) {
                return self.int_const_expr(b, ty, depth);
            }
            self.int_const(b, ty)
        } else if ty.is_floating_point() {
            self.float_const(b, ty)
        } else if ty.is_pointer(b) {
            self.ptr_const(b, ty)
        } else if ty.is_vector(b) {
            let child = ty.child_type(b);
            if self.t.chance(3) {
                let elem = self.constant(b, child, depth + 1);
                self.intern(b, "splat_const", move |b| b.splat_const(ty, elem))
            } else {
                let elems: Vec<Constant> = (0..ty.vector_len(b))
                    .map(|_| self.constant(b, child, depth + 1))
                    .collect();
                self.intern(b, "vector_const", move |b| b.vector_const(ty, &elems))
            }
        } else if ty.is_struct(b) {
            let fields = ty.struct_fields(b);
            let elems: Vec<Constant> = fields
                .iter()
                .map(|&field| self.constant(b, field, depth + 1))
                .collect();
            self.intern(b, "struct_const", move |b| b.struct_const(ty, &elems))
        } else {
            // An array.
            let child = ty.child_type(b);
            let elems: Vec<Constant> = (0..ty.aggregate_len(b))
                .map(|_| self.constant(b, child, depth + 1))
                .collect();
            self.intern(b, "array_const", move |b| b.array_const(ty, &elems))
        }
    }

    /// An integer constant expression: `add`/`sub`/`xor`, a `trunc` or a
    /// `ptrtoint`.
    fn int_const_expr(&mut self, b: &mut Builder, ty: Type, depth: u32) -> Constant {
        match self.t.below(3) {
            0 => {
                let tags = [
                    ConstantTag::Add,
                    ConstantTag::Sub,
                    ConstantTag::Xor,
                    ConstantTag::AddNsw,
                    ConstantTag::SubNuw,
                ];
                let tag = self.t.pick(&tags);
                let lhs = self.constant(b, ty, depth + 1);
                let rhs = self.constant(b, ty, depth + 1);
                self.intern(b, "bin_const", move |b| b.bin_const(tag, lhs, rhs))
            }
            1 if ty.scalar_bits(b) < 128 => {
                let wide = self.constant(b, Type::I128, depth + 1);
                self.intern(b, "cast_const", move |b| {
                    b.cast_const(ConstantTag::Trunc, wide, ty)
                })
            }
            _ => {
                let ptr = self.ptr_const(b, Type::PTR);
                self.intern(b, "cast_const", move |b| {
                    b.cast_const(ConstantTag::Ptrtoint, ptr, ty)
                })
            }
        }
    }

    // Module

    fn module(&mut self, b: &mut Builder) {
        self.types(b);
        if !self.strip && self.t.chance(2) {
            self.debug_info(b);
        }
        if self.t.chance(3) {
            // Scalable vectors and `x86_mmx` (printed as `<1 x i64>`), only
            // in declarations' signatures.
            let scalable = self.intern(b, "vector_type", |b| {
                b.vector_type(TypeVectorKind::Scalable, 4, Type::I32)
            });
            self.declaration(b, "scalable", &[scalable, Type::X86_MMX]);
        }
        if !self.valid() && self.t.chance(3) {
            // Invalid by construction: `x86_amx` outside AMX intrinsics and a
            // token-typed global.
            self.declaration(b, "amx", &[Type::X86_AMX]);
            let name = self.symbol(b, "token");
            let v = b.add_variable(name, Type::TOKEN, AddrSpace::DEFAULT);
            let none = self.intern(b, "none_const", |b| b.none_const(Type::TOKEN));
            v.set_initializer(none, b);
        }
        for _ in 0..self.t.below(6) {
            self.variable(b);
        }
        let mut defined = Vec::new();
        for _ in 0..1 + self.t.below(5) {
            if let Some(f) = self.function(b) {
                defined.push(f);
            }
        }
        // Initializers may refer to every global, so set them afterwards.
        for v in self.variables.clone() {
            self.initializer(b, v);
        }
        for _ in 0..self.t.below(3) {
            self.alias(b);
        }
        self.rename_and_delete(b);
        for (f, subprogram) in defined {
            self.body(b, f, subprogram);
        }
        if self.t.chance(4) {
            b.finish_module_asm(b"# random module asm".to_vec());
        }
        for _ in 0..self.t.below(3) {
            self.named_metadata(b);
        }
    }

    /// Declares `void @<prefix>N(params...)`, outside `self.functions` (so
    /// nothing calls it).
    fn declaration(&mut self, b: &mut Builder, prefix: &str, params: &[Type]) {
        let params = params.to_vec();
        let ty = self.intern(b, "fn_type", move |b| {
            b.fn_type(Type::VOID, &params, TypeFunctionKind::Normal)
        });
        let name = self.symbol(b, prefix);
        b.add_function(ty, name, AddrSpace::DEFAULT);
    }

    /// `takeName` between two of the globals, and `delete` on a global
    /// nothing refers to.
    fn rename_and_delete(&mut self, b: &mut Builder) {
        let mut globals: Vec<GlobalIndex> = self
            .variables
            .iter()
            .map(|v| v.ptr_const(b).global)
            .chain(self.functions.iter().map(|f| f.ptr_const(b).global))
            .collect();
        if globals.len() >= 2 && self.t.chance(3) {
            let receiver = self.t.pick(&globals);
            globals.retain(|&global| global != receiver);
            let donor = self.t.pick(&globals);
            receiver.take_name(donor, b);
        }
        if self.t.chance(3) {
            // A variable, a declaration, a definition or an alias, deleted
            // right away.
            let global = match self.t.below(4) {
                0 => {
                    let name = self.symbol(b, "dead");
                    b.add_variable(name, Type::I32, AddrSpace::DEFAULT)
                        .ptr_const(b)
                        .global
                }
                1 | 2 => {
                    let ty = self.intern(b, "fn_type", |b| {
                        b.fn_type(Type::VOID, &[], TypeFunctionKind::Normal)
                    });
                    let name = self.symbol(b, "dead");
                    let f = b.add_function(ty, name, AddrSpace::DEFAULT);
                    if self.t.chance(2) {
                        let mut wip = WipFunction::init(
                            b,
                            WipFunctionInitOptions {
                                function: f,
                                strip: self.strip,
                            },
                        );
                        wip.cursor = WipFunctionCursor {
                            block: wip.block(0, b"entry"),
                            instruction: 0,
                        };
                        wip.ret_void();
                        wip.finish();
                        wip.deinit();
                    }
                    f.ptr_const(b).global
                }
                _ => {
                    let name = self.symbol(b, "dead");
                    let aliasee = self.intern(b, "null_const", |b| b.null_const(Type::PTR));
                    b.add_alias(name, Type::PTR, AddrSpace::DEFAULT, aliasee)
                        .ptr_const(b)
                        .global
                }
            };
            global.delete(b);
        }
    }

    fn debug_info(&mut self, b: &mut Builder) {
        let filename = if self.t.chance(6) {
            None
        } else {
            Some(self.metadata_string(b, "random.gleam"))
        };
        let directory = if self.t.chance(2) {
            Some(self.metadata_string(b, "/src"))
        } else {
            None
        };
        let file = self.intern(b, "debug_file", move |b| b.debug_file(filename, directory));
        let producer = self.metadata_string(b, "gleam-llvm-ir proptest");
        let optimized = self.t.chance(2);
        let cu = b.debug_compile_unit(
            Some(file),
            Some(producer),
            None,
            None,
            MetadataCompileUnitOptions { optimized },
        );
        let name = self.string(b, "llvm.dbg.cu");
        b.add_named_metadata(name, &[cu]);
        let mut flags = Vec::new();
        for (behavior, key, value) in [(2, "Debug Info Version", 3), (7, "Dwarf Version", 4)] {
            let behavior = self.intern(b, "int_const", move |b| b.int_const(Type::I32, behavior));
            let behavior = self.intern(b, "metadata_constant", move |b| {
                b.metadata_constant(behavior)
            });
            let key = self.metadata_string(b, key).to_metadata();
            let value = self.intern(b, "int_const", move |b| b.int_const(Type::I32, value));
            let value = self.intern(b, "metadata_constant", move |b| b.metadata_constant(value));
            let flag = self.intern(b, "metadata_tuple", move |b| {
                b.metadata_tuple(&[behavior, key, value])
            });
            flags.push(flag);
        }
        let name = self.string(b, "llvm.module.flags");
        b.add_named_metadata(name, &flags);

        let int_name = self.metadata_string(b, "Int");
        let int_ty = self.intern(b, "debug_signed_type", move |b| {
            b.debug_signed_type(Some(int_name), 64)
        });
        let float_name = self.metadata_string(b, "Float");
        let float_ty = self.intern(b, "debug_float_type", move |b| {
            b.debug_float_type(Some(float_name), 64)
        });
        // Composite and derived types, sometimes with a file and a line.
        let (type_file, line) = if self.t.chance(2) {
            (Some(file), self.t.below(100) as u32)
        } else {
            (None, 0)
        };
        let pair_name = self.metadata_string(b, "Pair");
        let a = self.metadata_string(b, "a");
        let member_a = self.intern(b, "debug_member_type", move |b| {
            b.debug_member_type(Some(a), type_file, None, line, Some(int_ty), 64, 64, 0)
        });
        let second = self.metadata_string(b, "b");
        let member_b = self.intern(b, "debug_member_type", move |b| {
            b.debug_member_type(
                Some(second),
                type_file,
                None,
                line,
                Some(float_ty),
                64,
                64,
                64,
            )
        });
        let fields = self.intern(b, "metadata_tuple", move |b| {
            b.metadata_tuple(&[member_a, member_b])
        });
        let pair_ty = self.intern(b, "debug_struct_type", move |b| {
            b.debug_struct_type(
                Some(pair_name),
                type_file,
                Some(cu),
                line,
                None,
                128,
                64,
                Some(fields),
            )
        });
        // `<4 x i64>`: a vector type with a subrange.
        let zero = self.intern(b, "int_const", |b| b.int_const(Type::I64, 0));
        let zero = self.intern(b, "metadata_constant", move |b| b.metadata_constant(zero));
        let four = self.intern(b, "int_const", |b| b.int_const(Type::I64, 4));
        let four = self.intern(b, "metadata_constant", move |b| b.metadata_constant(four));
        let subrange = self.intern(b, "debug_subrange", move |b| {
            b.debug_subrange(Some(zero), Some(four))
        });
        let subranges = self.intern(b, "metadata_tuple", move |b| b.metadata_tuple(&[subrange]));
        let vector_ty = self.intern(b, "debug_vector_type", move |b| {
            b.debug_vector_type(
                None,
                type_file,
                None,
                line,
                Some(int_ty),
                256,
                256,
                Some(subranges),
            )
        });
        // `void *`: a pointer type without a base type.
        let void_ptr_ty = self.intern(b, "debug_pointer_type", move |b| {
            b.debug_pointer_type(None, type_file, None, line, None, 64, 64, 0)
        });
        self.debug = Some(Debug {
            file,
            cu,
            int_ty,
            float_ty,
            pair_ty,
            vector_ty,
            void_ptr_ty,
        });
    }

    /// A linkage for a definition (`defined`) or a declaration.
    fn linkage(&mut self, defined: bool) -> Linkage {
        if defined {
            self.t.pick(&[
                Linkage::External,
                Linkage::Internal,
                Linkage::Private,
                Linkage::Weak,
                Linkage::WeakOdr,
                Linkage::Linkonce,
                Linkage::LinkonceOdr,
                Linkage::AvailableExternally,
            ])
        } else {
            self.t.pick(&[Linkage::External, Linkage::ExternWeak])
        }
    }

    fn is_local(linkage: Linkage) -> bool {
        matches!(linkage, Linkage::Internal | Linkage::Private)
    }

    /// Visibility, unnamed_addr and (for definitions) a comdat.
    fn global_properties(&mut self, b: &mut Builder, global: GlobalIndex, linkage: Linkage) {
        global.set_linkage(linkage, b);
        if self.t.chance(6) {
            let partition = self.t.pick(&["part", "part \"two\""]);
            let partition = self.string(b, partition);
            global.ptr(b).partition = partition;
        }
        if !Self::is_local(linkage) && self.t.chance(3) {
            let visibility = self.t.pick(&[Visibility::Hidden, Visibility::Protected]);
            global.set_visibility(visibility, b);
        }
        let unnamed_addr = self.t.pick(&[
            UnnamedAddr::Default,
            UnnamedAddr::UnnamedAddr,
            UnnamedAddr::LocalUnnamedAddr,
        ]);
        global.set_unnamed_addr(unnamed_addr, b);
    }

    fn comdat(&mut self, b: &mut Builder) -> ComdatIndex {
        let name = self.symbol(b, "comdat");
        let kind = self.t.pick(&[
            ComdatSelectionKind::Any,
            ComdatSelectionKind::Exactmatch,
            ComdatSelectionKind::Largest,
            ComdatSelectionKind::Nodeduplicate,
            ComdatSelectionKind::Samesize,
        ]);
        b.add_comdat(name, kind)
    }

    fn variable(&mut self, b: &mut Builder) {
        let ty = self.value_type();
        let name = self.symbol(b, "g");
        let v = b.add_variable(name, ty, AddrSpace::DEFAULT);
        self.variables.push(v);
    }

    /// Linkage, initializer and properties of `v`, once every global exists.
    fn initializer(&mut self, b: &mut Builder, v: VariableIndex) {
        let defined = !self.t.chance(4);
        let mut linkage = self.linkage(defined);
        let ty = v.ptr_const(b).global.ptr_const(b).type_;
        if defined {
            let zero = self.t.chance(4);
            let init = if zero {
                self.intern(b, "zero_init_const", move |b| b.zero_init_const(ty))
            } else {
                self.constant(b, ty, 0)
            };
            v.set_initializer(init, b);
            if zero && self.t.chance(3) {
                linkage = Linkage::Common;
            }
        }
        let global = v.ptr_const(b).global;
        self.global_properties(b, global, linkage);
        if linkage != Linkage::Common && self.t.chance(3) {
            v.set_mutability(Mutability::Constant, b);
        }
        if self.t.chance(3) {
            let mode = self.t.pick(&[
                ThreadLocal::Generaldynamic,
                ThreadLocal::Localdynamic,
                ThreadLocal::Initialexec,
                ThreadLocal::Localexec,
            ]);
            v.set_thread_local(mode, b);
        }
        if self.t.chance(3) {
            let alignment = Alignment::from_byte_units(1 << self.t.below(7));
            v.set_alignment(alignment, b);
        }
        let comdat_ok =
            defined && !matches!(linkage, Linkage::AvailableExternally | Linkage::Common);
        if comdat_ok && self.t.chance(4) {
            let comdat = self.comdat(b);
            v.set_comdat(comdat, b);
        }
        if defined && linkage != Linkage::Common && self.t.chance(4) {
            let section = self.string(b, ".data.random");
            v.set_section(section, b);
        }
    }

    /// An alias of a defined variable.
    fn alias(&mut self, b: &mut Builder) {
        let candidates: Vec<VariableIndex> = self
            .variables
            .iter()
            .copied()
            .filter(|v| {
                let global = v.ptr_const(b).global.ptr_const(b);
                v.ptr_const(b).init != Constant::NO_INIT
                    && global.linkage != Linkage::AvailableExternally
            })
            .collect();
        if candidates.is_empty() {
            return;
        }
        let v = self.t.pick(&candidates);
        let ty = v.ptr_const(b).global.ptr_const(b).type_;
        let aliasee = v.to_const(b);
        let name = self.symbol(b, "alias");
        let alias = b.add_alias(name, ty, AddrSpace::DEFAULT, aliasee);
        let linkage = self.t.pick(&[
            Linkage::External,
            Linkage::Internal,
            Linkage::Private,
            Linkage::Weak,
            Linkage::LinkonceOdr,
        ]);
        let global = alias.ptr_const(b).global;
        self.global_properties(b, global, linkage);
    }

    /// Declares a function; returns it with its subprogram when it gets a
    /// body.
    fn function(&mut self, b: &mut Builder) -> Option<(FunctionIndex, Option<Metadata>)> {
        let ret = if self.t.chance(3) {
            Type::VOID
        } else {
            self.value_type()
        };
        let params: Vec<Type> = (0..self.t.below(5)).map(|_| self.value_type()).collect();
        let defined = !self.t.chance(3);
        let kind = if !defined && self.t.chance(4) {
            TypeFunctionKind::Vararg
        } else {
            TypeFunctionKind::Normal
        };
        let ty = self.intern(b, "fn_type", move |b| b.fn_type(ret, &params, kind));
        let name = self.symbol(b, "f");
        let f = b.add_function(ty, name, AddrSpace::DEFAULT);
        self.functions.push(f);
        let linkage = self.linkage(defined);
        let global = f.ptr_const(b).global;
        self.global_properties(b, global, linkage);
        if self.t.chance(3) {
            let call_conv = self.t.pick(CALL_CONVS);
            if kind == TypeFunctionKind::Normal || !NO_VARARG_CALL_CONVS.contains(&call_conv) {
                f.set_call_conv(call_conv, b);
            }
        }
        self.function_attributes(b, f, ret, &f.type_of(b).function_parameters(b));
        if !defined {
            return None;
        }
        if linkage != Linkage::AvailableExternally && self.t.chance(5) {
            let comdat = self.comdat(b);
            f.set_comdat(comdat, b);
        }
        let subprogram = match self.debug {
            Some(debug) if self.t.chance(2) => {
                let int_ty = debug.int_ty;
                let types = if self.t.chance(4) {
                    None
                } else {
                    Some(self.intern(b, "metadata_tuple", move |b| {
                        b.metadata_tuple(&[int_ty, int_ty])
                    }))
                };
                let sp_ty = self.intern(b, "debug_subroutine_type", move |b| {
                    b.debug_subroutine_type(types)
                });
                let sp_name = self.metadata_string(b, "random_function");
                let line = self.t.below(100) as u32;
                let sp = b.debug_subprogram(
                    Some(debug.file),
                    Some(sp_name),
                    None,
                    line,
                    line,
                    Some(sp_ty),
                    MetadataSubprogramOptions {
                        di_flags: MetadataDIFlags {
                            prototyped: true,
                            ..MetadataDIFlags::default()
                        },
                        sp_flags: MetadataSubprogramDISPFlags {
                            definition: true,
                            local_to_unit: Self::is_local(linkage),
                            ..MetadataSubprogramDISPFlags::default()
                        },
                    },
                    Some(debug.cu),
                );
                f.set_subprogram(sp, b);
                Some(sp)
            }
            _ => None,
        };
        Some((f, subprogram))
    }

    fn function_attributes(
        &mut self,
        b: &mut Builder,
        f: FunctionIndex,
        ret: Type,
        params: &[Type],
    ) {
        if !self.t.chance(2) {
            return;
        }
        let mut attributes = Vec::new();
        let function = match self.t.below(11) {
            0 => {
                let effect = |g: &mut Self| {
                    g.t.pick(&[
                        AttributeMemoryEffect::None,
                        AttributeMemoryEffect::Read,
                        AttributeMemoryEffect::Write,
                        AttributeMemoryEffect::Readwrite,
                    ])
                };
                Attribute::Memory(AttributeMemory {
                    argmem: effect(self),
                    inaccessiblemem: effect(self),
                    other: effect(self),
                    _padding: 0,
                })
            }
            1 => {
                let free = self.t.chance(2);
                Attribute::Allockind(AttributeAllocKind {
                    alloc: !free,
                    realloc: false,
                    free,
                    uninitialized: !free && self.t.chance(2),
                    zeroed: false,
                    aligned: !free && self.t.chance(2),
                    _padding: 0,
                })
            }
            _ => self.t.pick(&[
                Attribute::Nounwind,
                Attribute::Noinline,
                Attribute::Cold,
                Attribute::Willreturn,
                Attribute::Nosync,
                Attribute::Nofree,
                Attribute::Mustprogress,
                Attribute::Optsize,
                Attribute::Nooutline,
            ]),
        };
        attributes.push(self.attribute_set(b, &[function]));
        let ret_attrs: Vec<Attribute> = if ret != Type::VOID && self.t.chance(2) {
            let mut chosen = vec![Attribute::Noundef];
            chosen.extend(self.value_attribute(b, ret));
            chosen
        } else {
            Vec::new()
        };
        attributes.push(self.attribute_set(b, &ret_attrs));
        for &param in params {
            let mut chosen: Vec<Attribute> = Vec::new();
            if self.t.chance(2) {
                if param == Type::PTR {
                    chosen.push(self.pointer_attribute(b));
                } else if param.is_integer(b) {
                    chosen.push(self.t.pick(&[Attribute::Zeroext, Attribute::Signext]));
                }
                chosen.extend(self.value_attribute(b, param));
                if self.t.chance(2) && !chosen.contains(&Attribute::Noundef) {
                    chosen.push(Attribute::Noundef);
                }
            }
            attributes.push(self.attribute_set(b, &chosen));
        }
        let attributes = self.intern(b, "fn_attrs", move |b| b.fn_attrs(&attributes));
        f.set_attributes(attributes, b);
    }

    /// A pointer parameter attribute.
    fn pointer_attribute(&mut self, b: &mut Builder) -> Attribute {
        match self.t.below(6) {
            0 => {
                let components = |g: &mut Self| AttributeCapturesComponents {
                    address_is_null: g.t.chance(2),
                    address: g.t.chance(2),
                    read_provenance: g.t.chance(2),
                    provenance: g.t.chance(2),
                };
                Attribute::Captures(AttributeCaptures {
                    other: components(self),
                    ret: components(self),
                    _padding: 0,
                })
            }
            1 => Attribute::DeadOnReturn(None),
            2 => {
                // Sorted ranges with a gap between them.
                let first = self.t.below(16) as i64 - 8;
                let ranges = if self.t.chance(2) {
                    vec![[first, first + 4]]
                } else {
                    vec![[first, first + 4], [first + 8, first + 16]]
                };
                Attribute::Initializes(self.intern(b, "initializes_ranges", move |b| {
                    b.initializes_ranges(&ranges)
                }))
            }
            _ => self
                .t
                .pick(&[Attribute::Noalias, Attribute::Nonnull, Attribute::Noundef]),
        }
    }

    /// A `range` attribute for an integer (or integer vector) `ty`, or a
    /// `nofpclass` attribute for a floating-point (or floating-point vector)
    /// `ty`, sometimes; nothing for other types.
    fn value_attribute(&mut self, b: &mut Builder, ty: Type) -> Option<Attribute> {
        let scalar_ty = ty.is_integer(b) || ty.is_floating_point() || ty.is_vector(b);
        if !scalar_ty || !self.t.chance(2) {
            return None;
        }
        let scalar = ty.scalar_type(b);
        if scalar.is_integer(b) {
            let bits = scalar.scalar_bits(b);
            let (lower, upper) = if bits < 4 { (0, 1) } else { (-1, 7) };
            let lower = self.intern(b, "int_const", move |b| b.int_const(scalar, lower));
            let upper = self.intern(b, "int_const", move |b| b.int_const(scalar, upper));
            Some(Attribute::Range([lower, upper]))
        } else if scalar.is_floating_point() {
            Some(Attribute::Nofpclass(AttributeFpClass {
                signaling_nan: self.t.chance(2),
                quiet_nan: self.t.chance(2),
                negative_infinity: self.t.chance(2),
                negative_normal: self.t.chance(2),
                negative_subnormal: self.t.chance(2),
                negative_zero: self.t.chance(2),
                positive_zero: self.t.chance(2),
                positive_subnormal: self.t.chance(2),
                positive_normal: self.t.chance(2),
                positive_infinity: true,
                _padding: 0,
            }))
        } else {
            None
        }
    }

    fn attribute_set(&mut self, b: &mut Builder, attributes: &[Attribute]) -> Attributes {
        let mut indices = Vec::new();
        for &attribute in attributes {
            indices.push(self.intern(b, "attr", move |b| b.attr(attribute)));
        }
        self.intern(b, "attrs", move |b| {
            let mut indices = indices.clone();
            b.attrs(&mut indices)
        })
    }

    fn named_metadata(&mut self, b: &mut Builder) {
        let mut operands = Vec::new();
        for _ in 0..self.t.below(3) {
            let mut elements = Vec::new();
            for _ in 0..self.t.below(4) {
                let element = match self.t.below(4) {
                    0 => self.metadata_string(b, "text").to_metadata().to_optional(),
                    1 => {
                        let ty = self.t.pick(&self.ints.clone());
                        let value = self.int_const(b, ty);
                        self.intern(b, "metadata_constant", move |b| b.metadata_constant(value))
                            .to_optional()
                    }
                    2 => MetadataOptional::NONE,
                    _ => self
                        .intern(b, "metadata_tuple", |b| b.metadata_tuple(&[]))
                        .to_optional(),
                };
                elements.push(element);
            }
            let tuple = self.intern(b, "metadata_tuple_optionals", move |b| {
                b.metadata_tuple_optionals(&elements)
            });
            operands.push(tuple);
        }
        // Names that are not identifiers are escaped (`!needs\5Cescape`).
        let name = self
            .t
            .pick(&["gleam.meta", "random.named", "needs\\escape", "with space"]);
        let name = self.string(b, name);
        b.add_named_metadata(name, &operands);
    }

    // Function bodies

    fn body(&mut self, b: &mut Builder, f: FunctionIndex, subprogram: Option<Metadata>) {
        let fn_ty = f.type_of(b);
        let ret = fn_ty.function_return(b);
        let params = fn_ty.function_parameters(b);

        // The CFG, planned up front so every block knows its predecessors:
        // block i branches to i + 1 (so every block is reachable) and to
        // distinct later blocks.
        let blocks_len = 1 + self.t.below(5);
        let mut successors: Vec<Vec<usize>> = Vec::new();
        for i in 0..blocks_len - 1 {
            let mut targets = vec![i + 1];
            for _ in 0..self.t.below(3) {
                let target = i + 1 + self.t.below(blocks_len - i - 1);
                if !targets.contains(&target) {
                    targets.push(target);
                }
            }
            successors.push(targets);
        }
        let mut predecessors = vec![Vec::new(); blocks_len];
        for (i, targets) in successors.iter().enumerate() {
            for &target in targets {
                predecessors[target].push(i);
            }
        }

        let mut wip = WipFunction::init(
            b,
            WipFunctionInitOptions {
                function: f,
                strip: self.strip,
            },
        );
        // Some blocks are unnamed (numbered); after the planned blocks come up
        // to two unreachable ones (no predecessors).
        let dead_len = if self.t.chance(3) {
            1 + self.t.below(2)
        } else {
            0
        };
        let blocks: Vec<WipFunctionBlockIndex> = (0..blocks_len + dead_len)
            .map(|i| {
                let name = if self.t.chance(5) {
                    std::string::String::new()
                } else {
                    format!("b{i}")
                };
                let incoming = predecessors.get(i).map_or(0, Vec::len);
                wip.block(incoming as u32, name.as_bytes())
            })
            .collect();
        let mut body = Body {
            values: vec![Vec::new(); blocks_len + dead_len],
            allocas: vec![Vec::new(); blocks_len + dead_len],
            subprogram,
            current: 0,
            unreachable: false,
        };
        for (index, &ty) in params.iter().enumerate() {
            body.values[0].push((wip.arg(index as u32), ty));
        }

        for i in 0..blocks_len {
            body.current = i;
            wip.cursor = WipFunctionCursor {
                block: blocks[i],
                instruction: 0,
            };
            if i > 0 {
                for _ in 0..self.t.below(3) {
                    self.phi(&mut wip, &mut body, &predecessors[i], &blocks);
                }
            }
            for _ in 0..self.t.below(14) {
                self.instruction(&mut wip, &mut body, f);
            }
            self.locate(&mut wip, &body);
            match successors.get(i) {
                Some(targets) => self.branch(&mut wip, &body, targets, &blocks),
                None => {
                    if self.t.chance(6) {
                        wip.unreachable();
                    } else if ret == Type::VOID {
                        wip.ret_void();
                    } else {
                        let value = self.operand(&mut wip, &body, ret);
                        wip.ret(value);
                    }
                }
            }
        }
        // The unreachable blocks are laid out in creation order, after the
        // others; each may use any value, so filling them last first makes
        // the earlier ones use values defined after them.
        body.unreachable = true;
        for i in (blocks_len..blocks_len + dead_len).rev() {
            body.current = i;
            wip.cursor = WipFunctionCursor {
                block: blocks[i],
                instruction: 0,
            };
            for _ in 0..1 + self.t.below(8) {
                self.instruction(&mut wip, &mut body, f);
            }
            self.locate(&mut wip, &body);
            wip.unreachable();
        }
        wip.finish();
        wip.deinit();
    }

    /// Sets a random line on the next instructions of a function with debug
    /// info (every instruction gets one, so calls do too).
    fn locate(&mut self, wip: &mut WipFunction<'_>, body: &Body) {
        if let Some(sp) = body.subprogram {
            let scope = self.scope(wip.builder, sp);
            wip.debug_location = DebugLocation::Location(DebugLocationLocation {
                line: 1 + self.t.below(200) as u32,
                column: self.t.below(80) as u32,
                scope: scope.to_optional(),
                inlined_at: MetadataOptional::NONE,
            });
        }
    }

    /// The subprogram `sp`, or a new lexical block in it (`DILexicalBlock`s
    /// are distinct, so this is not an interning call).
    fn scope(&mut self, b: &mut Builder, sp: Metadata) -> Metadata {
        match self.debug {
            Some(debug) if self.t.chance(4) => {
                let line = self.t.below(100) as u32;
                let column = self.t.below(80) as u32;
                b.debug_lexical_block(Some(sp), Some(debug.file), line, column)
            }
            _ => sp,
        }
    }

    /// An available value of type `ty`, or a constant.
    fn operand(&mut self, wip: &mut WipFunction<'_>, body: &Body, ty: Type) -> Value {
        let available: Vec<Value> = body
            .available()
            .filter(|&&(_, value_ty)| value_ty == ty)
            .map(|&(value, _)| value)
            .collect();
        if !available.is_empty() && !self.t.chance(4) {
            return self.t.pick(&available);
        }
        self.constant(wip.builder, ty, 0).to_value()
    }

    /// Some available value and its type, or a fresh constant.
    fn any_operand(&mut self, wip: &mut WipFunction<'_>, body: &Body) -> (Value, Type) {
        let available: Vec<(Value, Type)> = body.available().copied().collect();
        if !available.is_empty() && !self.t.chance(4) {
            return self.t.pick(&available);
        }
        let ty = self.value_type();
        (self.constant(wip.builder, ty, 0).to_value(), ty)
    }

    fn phi(
        &mut self,
        wip: &mut WipFunction<'_>,
        body: &mut Body,
        predecessors: &[usize],
        blocks: &[WipFunctionBlockIndex],
    ) {
        // LLVM 22's parser drops a phi's fast-math flags when the phi has a
        // metadata attachment (`LLParser::parseInstruction` returns before
        // setting them when `parsePHI` ate the comma), so LLVM-valid modules
        // only have `phi fast` without a debug location.
        let fast = (!self.valid() || body.subprogram.is_none()) && self.t.chance(4);
        let ty = if fast {
            Type::DOUBLE
        } else {
            self.value_type()
        };
        self.locate(wip, body);
        let name = self.name();
        let open = !fast && self.t.chance(3);
        let phi = if fast {
            wip.phi_fast(ty, name)
        } else if open {
            wip.open_phi(ty, name)
        } else {
            wip.phi(ty, name)
        };
        let mut values = Vec::new();
        let mut incoming = Vec::new();
        for &pred in predecessors {
            // Values available at the end of `pred`: the entry block's and
            // its own.
            let candidates: Vec<Value> = body.values[0]
                .iter()
                .chain(if pred == 0 {
                    &[][..]
                } else {
                    &body.values[pred][..]
                })
                .filter(|&&(_, value_ty)| value_ty == ty)
                .map(|&(value, _)| value)
                .collect();
            let value = if !candidates.is_empty() && !self.t.chance(3) {
                self.t.pick(&candidates)
            } else {
                self.constant(wip.builder, ty, 0).to_value()
            };
            values.push(value);
            incoming.push(blocks[pred]);
        }
        if open {
            phi.finish_open(&values, &incoming, wip);
        } else {
            phi.finish(&values, &incoming, wip);
        }
        body.push(phi.to_value(), ty);
    }

    fn branch(
        &mut self,
        wip: &mut WipFunction<'_>,
        body: &Body,
        targets: &[usize],
        blocks: &[WipFunctionBlockIndex],
    ) {
        let targets: Vec<WipFunctionBlockIndex> = targets.iter().map(|&i| blocks[i]).collect();
        match (targets.len(), self.t.below(4)) {
            (1, 0 | 1) => {
                wip.br(targets[0]);
            }
            (2, 0 | 1) => {
                let cond = self.operand(wip, body, Type::I1);
                let weights = self.t.pick(&[
                    WipFunctionBrCondWeights::None,
                    WipFunctionBrCondWeights::Unpredictable,
                    WipFunctionBrCondWeights::ThenLikely,
                    WipFunctionBrCondWeights::ElseLikely,
                ]);
                wip.br_cond(cond, targets[0], targets[1], weights);
            }
            (_, 2) => {
                let addr = self.operand(wip, body, Type::PTR);
                wip.indirectbr(addr, &targets);
            }
            _ => {
                let ty = self.t.pick(&[Type::I8, Type::I16, Type::I32, Type::I64]);
                let value = self.operand(wip, body, ty);
                let weights = if self.t.chance(2) {
                    FunctionInstructionBrCondWeights::UNPREDICTABLE
                } else {
                    FunctionInstructionBrCondWeights::NONE
                };
                let cases = &targets[1..];
                let mut switch = wip.switch(value, targets[0], cases.len() as u32, weights);
                let start = self.t.below(100) as i64;
                for (offset, &dest) in cases.iter().enumerate() {
                    let case = start + offset as i64;
                    let case =
                        self.intern(wip.builder, "int_const", move |b| b.int_const(ty, case));
                    switch.add_case(case, dest, wip);
                }
                switch.finish(wip);
            }
        }
    }

    fn instruction(&mut self, wip: &mut WipFunction<'_>, body: &mut Body, function: FunctionIndex) {
        use FunctionInstructionTag as T;
        self.locate(wip, body);
        let name = self.name();
        let result = match self.t.below(25) {
            0 | 1 => {
                let ty = self.int_or_int_vector();
                let lhs = self.operand(wip, body, ty);
                let rhs = self.operand(wip, body, ty);
                let tag = self.t.pick(INT_BIN);
                Some(wip.bin(tag, lhs, rhs, name))
            }
            2 => {
                let ty = self.float_or_float_vector();
                let lhs = self.operand(wip, body, ty);
                let rhs = self.operand(wip, body, ty);
                let tag = self.t.pick(FLOAT_BIN);
                Some(wip.bin(tag, lhs, rhs, name))
            }
            3 => {
                let ty = self.float_or_float_vector();
                let val = self.operand(wip, body, ty);
                let tag = self.t.pick(&[T::Fneg, T::FnegFast]);
                Some(wip.un(tag, val, name))
            }
            4 => {
                let ty = if self.t.chance(4) {
                    Type::PTR
                } else {
                    self.int_or_int_vector()
                };
                let lhs = self.operand(wip, body, ty);
                let rhs = self.operand(wip, body, ty);
                let cond = self.t.pick(INT_CONDS);
                Some(wip.icmp(cond, lhs, rhs, name))
            }
            5 => {
                let ty = self.float_or_float_vector();
                let lhs = self.operand(wip, body, ty);
                let rhs = self.operand(wip, body, ty);
                let cond = self.t.pick(FLOAT_CONDS);
                let fast = self.t.pick(&[FastMathKind::Normal, FastMathKind::Fast]);
                Some(wip.fcmp(fast, cond, lhs, rhs, name))
            }
            6 => {
                let ty = self.value_type();
                let cond = self.operand(wip, body, Type::I1);
                let lhs = self.operand(wip, body, ty);
                let rhs = self.operand(wip, body, ty);
                let fast = if ty.is_floating_point() && self.t.chance(2) {
                    FastMathKind::Fast
                } else {
                    FastMathKind::Normal
                };
                Some(wip.select(fast, cond, lhs, rhs, name))
            }
            7 => self.conversion(wip, body, name),
            8 => {
                let ty = self.value_type();
                let alignment = self.alignment();
                let ptr = if self.t.chance(2) {
                    wip.alloca_in_entry(ty, Value::NONE, alignment, AddrSpace::DEFAULT, name)
                } else {
                    wip.alloca(
                        FunctionInstructionAllocaKind::Normal,
                        ty,
                        Value::NONE,
                        alignment,
                        AddrSpace::DEFAULT,
                        name,
                    )
                };
                // An entry alloca dominates everything, but this one is only
                // used from here on, which is simpler to track.
                body.allocas[body.current].push(ptr);
                Some(ptr)
            }
            9 => {
                let ty = self.value_type();
                let ptr = self.operand(wip, body, Type::PTR);
                let kind = self.access_kind();
                let alignment = self.alignment();
                Some(wip.load(kind, ty, ptr, alignment, name))
            }
            10 => {
                let (value, _) = self.any_operand(wip, body);
                let ptr = self.operand(wip, body, Type::PTR);
                let kind = self.access_kind();
                let alignment = self.alignment();
                wip.store(kind, value, ptr, alignment);
                None
            }
            11 => self.atomic(wip, body, name),
            12 => {
                let ordering = self.t.pick(&[
                    AtomicOrdering::Acquire,
                    AtomicOrdering::Release,
                    AtomicOrdering::AcqRel,
                    AtomicOrdering::SeqCst,
                ]);
                let scope = self.t.pick(SYNC_SCOPES);
                wip.fence(scope, ordering);
                None
            }
            13 => self.gep(wip, body, name),
            14 => self.vector_op(wip, body, name),
            15 => self.aggregate_op(wip, body, name),
            16 | 17 => self.call(wip, body, function, name),
            18 | 19 => self.intrinsic(wip, body, name),
            20 => {
                let list = self.operand(wip, body, Type::PTR);
                let ty = self.scalar_type();
                Some(wip.va_arg(list, ty, name))
            }
            21 => self.debug_intrinsic(wip, body),
            22 => {
                let ty = self.int_or_int_vector();
                let val = self.operand(wip, body, ty);
                Some(wip.not(val, name))
            }
            23 => {
                let (val, _) = self.any_operand(wip, body);
                Some(wip.freeze(val, name))
            }
            _ => None,
        };
        if let Some(value) = result {
            let ty = value.type_of_wip(wip);
            if ty != Type::VOID {
                body.push(value, ty);
            }
        }
    }

    fn int_or_int_vector(&mut self) -> Type {
        if !self.int_vectors.is_empty() && self.t.chance(4) {
            self.t.pick(&self.int_vectors.clone())
        } else {
            self.t.pick(&self.ints.clone())
        }
    }

    fn float_or_float_vector(&mut self) -> Type {
        if !self.float_vectors.is_empty() && self.t.chance(4) {
            self.t.pick(&self.float_vectors.clone())
        } else {
            self.t.pick(&self.floats.clone())
        }
    }

    fn alignment(&mut self) -> Alignment {
        if self.t.chance(2) {
            Alignment::DEFAULT
        } else {
            Alignment::from_byte_units(1 << self.t.below(5))
        }
    }

    fn access_kind(&mut self) -> MemoryAccessKind {
        if self.t.chance(4) {
            MemoryAccessKind::Volatile
        } else {
            MemoryAccessKind::Normal
        }
    }

    fn conversion(&mut self, wip: &mut WipFunction<'_>, body: &Body, name: &[u8]) -> Option<Value> {
        use ConstantCastSignedness as S;
        use FunctionInstructionTag as T;
        let signedness = |g: &mut Self| g.t.pick(&[S::Signed, S::Unsigned]);
        match self.t.below(5) {
            0 => {
                // Integer to integer, extending or truncating.
                let from = self.t.pick(&self.ints.clone());
                let to = self.t.pick(&self.ints.clone());
                let val = self.operand(wip, body, from);
                let (a, c) = (signedness(self), signedness(self));
                Some(wip.conv(a, val, c, to, name))
            }
            1 => {
                // Between integers and floats, or floats and floats.
                let (from, to) = if self.t.chance(2) {
                    (
                        self.t.pick(&self.ints.clone()),
                        self.t.pick(&self.floats.clone()),
                    )
                } else {
                    (
                        self.t.pick(&self.floats.clone()),
                        self.t.pick(&self.ints.clone()),
                    )
                };
                let from = if self.t.chance(3) {
                    self.t.pick(&self.floats.clone())
                } else {
                    from
                };
                let to = if from.is_floating_point() && to.is_floating_point() && self.t.chance(2) {
                    self.t.pick(&self.ints.clone())
                } else {
                    to
                };
                let val = self.operand(wip, body, from);
                if from.is_floating_point()
                    && to.is_floating_point()
                    && from != to
                    && from.scalar_bits(wip.builder) == to.scalar_bits(wip.builder)
                {
                    // `half`/`bfloat`, `fp128`/`ppc_fp128`: no conversion
                    // instruction, but a bitcast.
                    return Some(wip.cast(T::Bitcast, val, to, name));
                }
                let (a, c) = (signedness(self), signedness(self));
                Some(wip.conv(a, val, c, to, name))
            }
            2 => {
                let to = self.t.pick(&self.ints.clone());
                let val = self.operand(wip, body, Type::PTR);
                Some(wip.cast(T::Ptrtoint, val, to, name))
            }
            3 => {
                let from = self.t.pick(&self.ints.clone());
                let val = self.operand(wip, body, from);
                Some(wip.cast(T::Inttoptr, val, Type::PTR, name))
            }
            _ => {
                // Bitcasts between types of the same size.
                let (from, to) = self.t.pick(&[
                    (Type::I32, Type::FLOAT),
                    (Type::FLOAT, Type::I32),
                    (Type::I64, Type::DOUBLE),
                    (Type::DOUBLE, Type::I64),
                    (Type::I16, Type::HALF),
                ]);
                let val = self.operand(wip, body, from);
                Some(wip.cast(T::Bitcast, val, to, name))
            }
        }
    }

    fn atomic(&mut self, wip: &mut WipFunction<'_>, body: &Body, name: &[u8]) -> Option<Value> {
        use AtomicOrdering as O;
        use FunctionInstructionAtomicRmwOperation as Op;
        let (ty, size) = self.t.pick(ATOMIC_TYPES);
        let alignment = Alignment::from_byte_units(size);
        let ptr = self.operand(wip, body, Type::PTR);
        let scope = self.t.pick(SYNC_SCOPES);
        let kind = self.access_kind();
        match self.t.below(4) {
            0 => {
                let ordering = self
                    .t
                    .pick(&[O::Unordered, O::Monotonic, O::Acquire, O::SeqCst]);
                Some(wip.load_atomic(kind, ty, ptr, scope, ordering, alignment, name))
            }
            1 => {
                let ordering = self
                    .t
                    .pick(&[O::Unordered, O::Monotonic, O::Release, O::SeqCst]);
                let value = self.operand(wip, body, ty);
                wip.store_atomic(kind, value, ptr, scope, ordering, alignment);
                None
            }
            2 => {
                // Integers and pointers only.
                let (ty, size) = self.t.pick(&ATOMIC_TYPES[..5]);
                let cmp = self.operand(wip, body, ty);
                let new = self.operand(wip, body, ty);
                let success =
                    self.t
                        .pick(&[O::Monotonic, O::Acquire, O::Release, O::AcqRel, O::SeqCst]);
                let failure = self.t.pick(&[O::Monotonic, O::Acquire, O::SeqCst]);
                let strength = self.t.pick(&[
                    FunctionInstructionCmpXchgKind::Strong,
                    FunctionInstructionCmpXchgKind::Weak,
                ]);
                Some(wip.cmpxchg(
                    strength,
                    kind,
                    ptr,
                    cmp,
                    new,
                    scope,
                    success,
                    failure,
                    Alignment::from_byte_units(size),
                    name,
                ))
            }
            _ => {
                let operation = if ty.is_floating_point() {
                    self.t
                        .pick(&[Op::Xchg, Op::Fadd, Op::Fsub, Op::Fmax, Op::Fmin])
                } else if ty == Type::PTR {
                    Op::Xchg
                } else {
                    self.t.pick(&[
                        Op::Xchg,
                        Op::Add,
                        Op::Sub,
                        Op::And,
                        Op::Nand,
                        Op::Or,
                        Op::Xor,
                        Op::Max,
                        Op::Min,
                        Op::Umax,
                        Op::Umin,
                    ])
                };
                let value = self.operand(wip, body, ty);
                let ordering =
                    self.t
                        .pick(&[O::Monotonic, O::Acquire, O::Release, O::AcqRel, O::SeqCst]);
                Some(wip.atomicrmw(
                    kind, operation, ptr, value, scope, ordering, alignment, name,
                ))
            }
        }
    }

    fn gep(&mut self, wip: &mut WipFunction<'_>, body: &Body, name: &[u8]) -> Option<Value> {
        let base = self.operand(wip, body, Type::PTR);
        let kind = self.t.pick(&[
            FunctionInstructionGetElementPtrKind::Normal,
            FunctionInstructionGetElementPtrKind::Inbounds,
        ]);
        let index_ty = self.t.pick(&[Type::I64, Type::I32]);
        let first = self.operand(wip, body, index_ty);
        let structs: Vec<Type> = self
            .aggregates
            .iter()
            .copied()
            .filter(|ty| ty.is_struct(wip.builder))
            .collect();
        if !structs.is_empty() && self.t.chance(2) {
            let ty = self.t.pick(&structs);
            let field = self.t.below(ty.aggregate_len(wip.builder));
            if self.t.chance(2) {
                return Some(wip.gep_struct(ty, base, field, name));
            }
            let field = self.intern(wip.builder, "int_const", move |b| {
                b.int_const(Type::I32, field as i64)
            });
            return Some(wip.gep(kind, ty, base, &[first, field.to_value()], name));
        }
        let ty = self.scalar_type();
        Some(wip.gep(kind, ty, base, &[first], name))
    }

    fn vector_op(&mut self, wip: &mut WipFunction<'_>, body: &Body, name: &[u8]) -> Option<Value> {
        if self.vectors.is_empty() {
            return None;
        }
        let ty = self.t.pick(&self.vectors.clone());
        let child = ty.child_type(wip.builder);
        let len = ty.vector_len(wip.builder);
        let index_ty = self.t.pick(&[Type::I32, Type::I64]);
        match self.t.below(4) {
            0 => {
                let vector = self.operand(wip, body, ty);
                let index = self.operand(wip, body, index_ty);
                Some(wip.extract_element(vector, index, name))
            }
            1 => {
                let vector = self.operand(wip, body, ty);
                let elem = self.operand(wip, body, child);
                let index = self.operand(wip, body, index_ty);
                Some(wip.insert_element(vector, elem, index, name))
            }
            2 => {
                let lhs = self.operand(wip, body, ty);
                let rhs = self.operand(wip, body, ty);
                let mask_len = 1 + self.t.below(8) as u32;
                let mask_ty = self.intern(wip.builder, "vector_type", move |b| {
                    b.vector_type(TypeVectorKind::Normal, mask_len, Type::I32)
                });
                let mut elems = Vec::new();
                for _ in 0..mask_len {
                    let elem = if self.t.chance(6) {
                        self.intern(wip.builder, "poison_const", |b| b.poison_const(Type::I32))
                    } else {
                        let lane = self.t.below(2 * len as usize) as i64;
                        self.intern(wip.builder, "int_const", move |b| {
                            b.int_const(Type::I32, lane)
                        })
                    };
                    elems.push(elem);
                }
                let mask = self.intern(wip.builder, "vector_const", move |b| {
                    b.vector_const(mask_ty, &elems)
                });
                Some(wip.shuffle_vector(lhs, rhs, mask.to_value(), name))
            }
            _ => {
                let elem = self.operand(wip, body, child);
                Some(wip.splat_vector(ty, elem, name))
            }
        }
    }

    fn aggregate_op(
        &mut self,
        wip: &mut WipFunction<'_>,
        body: &Body,
        name: &[u8],
    ) -> Option<Value> {
        if self.aggregates.is_empty() {
            return None;
        }
        let ty = self.t.pick(&self.aggregates.clone());
        let len = ty.aggregate_len(wip.builder);
        let index = self.t.below(len) as u32;
        let field_ty = ty.child_type_at(&[index], wip.builder);
        match self.t.below(3) {
            0 => {
                let agg = self.operand(wip, body, ty);
                Some(wip.extract_value(agg, &[index], name))
            }
            1 => {
                let agg = self.operand(wip, body, ty);
                let elem = self.operand(wip, body, field_ty);
                Some(wip.insert_value(agg, elem, &[index], name))
            }
            _ => {
                let elems: Vec<Value> = (0..len as u32)
                    .map(|i| {
                        let field_ty = ty.child_type_at(&[i], wip.builder);
                        self.operand(wip, body, field_ty)
                    })
                    .collect();
                Some(wip.build_aggregate(ty, &elems, name))
            }
        }
    }

    fn call(
        &mut self,
        wip: &mut WipFunction<'_>,
        body: &Body,
        _function: FunctionIndex,
        name: &[u8],
    ) -> Option<Value> {
        let callee = self.t.pick(&self.functions.clone());
        let ty = callee.type_of(wip.builder);
        let params = ty.function_parameters(wip.builder);
        if params.iter().any(|param| {
            param.is_vector(wip.builder)
                && param.vector_kind(wip.builder) == TypeVectorKind::Scalable
        }) {
            return None;
        }
        let mut args: Vec<Value> = params
            .iter()
            .map(|&param| self.operand(wip, body, param))
            .collect();
        if ty.function_kind(wip.builder) == TypeFunctionKind::Vararg {
            for _ in 0..self.t.below(3) {
                let extra = self
                    .t
                    .pick(&[Type::I32, Type::DOUBLE, Type::PTR, Type::I64]);
                args.push(self.operand(wip, body, extra));
            }
        }
        let kind = self.t.pick(&[
            FunctionInstructionCallKind::Normal,
            FunctionInstructionCallKind::Tail,
            FunctionInstructionCallKind::Notail,
        ]);
        let callee_value = callee.to_value(wip.builder);
        let call_conv = callee.ptr_const(wip.builder).call_conv;
        let name = if ty.function_return(wip.builder) == Type::VOID {
            &b""[..]
        } else {
            name
        };
        Some(wip.call(
            kind,
            call_conv,
            FunctionAttributes::NONE,
            ty,
            callee_value,
            &args,
            name,
        ))
    }

    fn intrinsic(
        &mut self,
        wip: &mut WipFunction<'_>,
        body: &mut Body,
        name: &[u8],
    ) -> Option<Value> {
        let attrs = FunctionAttributes::NONE;
        match self.t.below(8) {
            0 => {
                let ty = self.t.pick(&self.ints.clone());
                let x = self.operand(wip, body, ty);
                let (id, extra) = self.t.pick(&[
                    (Intrinsic::Ctpop, false),
                    (Intrinsic::Ctlz, true),
                    (Intrinsic::Cttz, true),
                    (Intrinsic::Bitreverse, false),
                    (Intrinsic::Abs, true),
                ]);
                let args: Vec<Value> = if extra {
                    vec![x, Value::FALSE]
                } else {
                    vec![x]
                };
                Some(wip.call_intrinsic(FastMathKind::Normal, attrs, id, &[ty], &args, name))
            }
            1 => {
                let ty = self.t.pick(&self.ints.clone());
                let lhs = self.operand(wip, body, ty);
                let rhs = self.operand(wip, body, ty);
                let id = self.t.pick(&[
                    Intrinsic::Smax,
                    Intrinsic::Smin,
                    Intrinsic::Umax,
                    Intrinsic::Umin,
                    Intrinsic::SaddWithOverflow,
                    Intrinsic::UaddWithOverflow,
                    Intrinsic::SsubWithOverflow,
                    Intrinsic::UsubWithOverflow,
                    Intrinsic::SmulWithOverflow,
                    Intrinsic::UmulWithOverflow,
                ]);
                Some(wip.call_intrinsic(FastMathKind::Normal, attrs, id, &[ty], &[lhs, rhs], name))
            }
            2 => {
                let ty = self.t.pick(&[Type::I16, Type::I32, Type::I64, Type::I128]);
                let x = self.operand(wip, body, ty);
                Some(wip.call_intrinsic(
                    FastMathKind::Normal,
                    attrs,
                    Intrinsic::Bswap,
                    &[ty],
                    &[x],
                    name,
                ))
            }
            3 => {
                let ty = self.t.pick(&[Type::FLOAT, Type::DOUBLE]);
                let fast = self.t.pick(&[FastMathKind::Normal, FastMathKind::Fast]);
                if self.t.chance(2) {
                    let x = self.operand(wip, body, ty);
                    let id = self.t.pick(&[Intrinsic::Fabs, Intrinsic::Sqrt]);
                    Some(wip.call_intrinsic(fast, attrs, id, &[ty], &[x], name))
                } else {
                    let lhs = self.operand(wip, body, ty);
                    let rhs = self.operand(wip, body, ty);
                    let id = self.t.pick(&[Intrinsic::Minnum, Intrinsic::Maxnum]);
                    Some(wip.call_intrinsic(fast, attrs, id, &[ty], &[lhs, rhs], name))
                }
            }
            4 => {
                let dst = self.operand(wip, body, Type::PTR);
                let src = self.operand(wip, body, Type::PTR);
                let len_ty = self.t.pick(&[Type::I64, Type::I32]);
                let len = self.operand(wip, body, len_ty);
                let kind = self.access_kind();
                let (dst_align, src_align) = (self.alignment(), self.alignment());
                match self.t.below(3) {
                    0 => wip.call_mem_cpy(
                        dst,
                        dst_align,
                        src,
                        src_align,
                        len,
                        kind,
                        self.t.chance(3),
                    ),
                    1 => wip.call_mem_move(dst, dst_align, src, src_align, len, kind),
                    _ => {
                        let byte = self.operand(wip, body, Type::I8);
                        wip.call_mem_set(dst, dst_align, byte, len, kind, self.t.chance(3))
                    }
                };
                None
            }
            5 => {
                // LLVM 22's lifetime intrinsics take an alloca.
                let allocas: Vec<Value> = body.allocas[body.current].clone();
                if allocas.is_empty() {
                    return None;
                }
                let ptr = self.t.pick(&allocas);
                let id = self
                    .t
                    .pick(&[Intrinsic::LifetimeStart, Intrinsic::LifetimeEnd]);
                wip.call_intrinsic(FastMathKind::Normal, attrs, id, &[Type::PTR], &[ptr], b"");
                None
            }
            6 => {
                // A bare metadata string operand (a type id).
                let ptr = self.operand(wip, body, Type::PTR);
                let type_id = self.metadata_string(wip.builder, "_ZTS6Random");
                let args = [ptr, type_id.to_metadata().to_value()];
                Some(wip.call_intrinsic(
                    FastMathKind::Normal,
                    attrs,
                    Intrinsic::TypeTest,
                    &[],
                    &args,
                    name,
                ))
            }
            _ => {
                wip.call_intrinsic(
                    FastMathKind::Normal,
                    attrs,
                    Intrinsic::Donothing,
                    &[],
                    &[],
                    b"",
                );
                None
            }
        }
    }

    /// `dbg.value` or `dbg.declare` on a local variable of this function.
    fn debug_intrinsic(&mut self, wip: &mut WipFunction<'_>, body: &Body) -> Option<Value> {
        let (Some(sp), Some(debug)) = (body.subprogram, self.debug) else {
            return None;
        };
        let var_name = self.metadata_string(wip.builder, "local");
        let line = self.t.below(100) as u32;
        let ty = self.t.pick(&[
            debug.int_ty,
            debug.float_ty,
            debug.pair_ty,
            debug.vector_ty,
            debug.void_ptr_ty,
        ]);
        let file = debug.file;
        let scope = self.scope(wip.builder, sp);
        let variable = self.intern(wip.builder, "debug_local_var", move |b| {
            b.debug_local_var(Some(var_name), Some(file), Some(scope), line, Some(ty))
        });
        let allocas = &body.allocas[body.current];
        let (id, value) = if !allocas.is_empty() && self.t.chance(2) {
            (Intrinsic::DbgDeclare, self.t.pick(allocas))
        } else {
            let (value, _) = self.any_operand(wip, body);
            (Intrinsic::DbgValue, value)
        };
        let value = wip.debug_value(value).to_value();
        let expression = if self.t.chance(3) {
            self.intern(wip.builder, "debug_expression", |b| {
                b.debug_expression(&[16, 1, 34])
            })
        } else {
            self.intern(wip.builder, "debug_expression", |b| b.debug_expression(&[]))
        };
        wip.call_intrinsic(
            FastMathKind::Normal,
            FunctionAttributes::NONE,
            id,
            &[],
            &[value, variable.to_value(), expression.to_value()],
            b"",
        );
        None
    }
}

/// The values a function body has defined so far.
struct Body {
    /// Per block, the values it defines (block 0's include the arguments).
    values: Vec<Vec<(Value, Type)>>,
    /// Per block, the allocas it defines.
    allocas: Vec<Vec<Value>>,
    subprogram: Option<Metadata>,
    current: usize,
    /// Whether the current block is unreachable, so it may use every value.
    unreachable: bool,
}

impl Body {
    /// Values usable in the current block: the entry block's and its own, or
    /// every value in an unreachable block.
    fn available(&self) -> Box<dyn Iterator<Item = &(Value, Type)> + '_> {
        if self.unreachable {
            return Box::new(self.values.iter().flatten());
        }
        let own: &[(Value, Type)] = if self.current == 0 {
            &[]
        } else {
            &self.values[self.current]
        };
        Box::new(self.values[0].iter().chain(own))
    }

    fn push(&mut self, value: Value, ty: Type) {
        self.values[self.current].push((value, ty));
    }
}
