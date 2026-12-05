//! NIR: the native backend's intermediate representation.
//!
//! A first-order, A-normal-form IR: every operand is a variable, functions
//! are closure converted, and pattern matching is already compiled to
//! switches and join points. See `docs/native-backend.md` for the value
//! representation and calling convention.
//!
//! `lower` produces NIR without `Dup`/`Drop`; `rc` inserts them so every
//! variable is consumed exactly once; `llvm` turns the result into bitcode.

use ecow::EcoString;
use num_bigint::BigInt;
use std::fmt::{self, Write};

/// A variable, local to a function: an index into [`Function::vars`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Var(pub u32);

/// A join point, local to a function.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct JoinId(pub u32);

/// A symbol in the linked program: a function, a constant, or a C external.
/// Gleam functions are `"<module>.<name>"`, see the design document.
pub type Symbol = EcoString;

/// What a variable's word can be, from its static type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Repr {
    /// Never a pointer: `Bool`, `Nil`, `UtfCodepoint`, custom types whose
    /// constructors have no fields, `Int`s known to be fixnums (literals,
    /// bit array lengths). Not reference counted.
    Immediate,
    /// Always a pointer: `String`, `BitArray`, tuples, functions, custom
    /// types whose constructors all have fields, boxed `Float`s.
    Boxed,
    /// Either: `Int` (a fixnum or a `BIGINT` object), type variables, `List`,
    /// other custom types.
    Any,
    /// An unboxed `Float`: the bits of an IEEE 754 double, not a word (it
    /// may look like a pointer). Not reference counted. Variables whose
    /// static type is `Float` have it; a `Float` in a uniform position (a
    /// field, a closure's argument or result, a generic function's argument
    /// or result, an external's argument or result) is a `Boxed` `FLOAT`
    /// object instead, converted with [`PrimOp::FloatBox`] and
    /// [`PrimOp::FloatUnbox`] (see "Float boxing" in the design document).
    Float,
}

/// The smallest and largest fixnum `Int`s: [-2^62, 2^62). An `Int` in this
/// range is always a fixnum; one outside is a `BIGINT` object.
pub const MIN_FIXNUM: i64 = -(1 << 62);
pub const MAX_FIXNUM: i64 = (1 << 62) - 1;

/// The value of `n` as a fixnum, if it is in the fixnum range.
pub fn fixnum_value(n: &BigInt) -> Option<i64> {
    i64::try_from(n)
        .ok()
        .filter(|n| (MIN_FIXNUM..=MAX_FIXNUM).contains(n))
}

impl Repr {
    pub fn is_counted(self) -> bool {
        matches!(self, Repr::Boxed | Repr::Any)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Module {
    /// The Gleam module name, e.g. `gleam/list`.
    pub name: EcoString,
    pub functions: Vec<Function>,
    pub constants: Vec<Constant>,
    /// C functions this module calls (`@external(native, ...)`), with their
    /// source files.
    pub externals: Vec<External>,
    /// The constructors of the custom types this module defines, for
    /// [`Expr::Inspect`]. Every custom type has one, so other modules can
    /// refer to it by symbol (see "Type descriptors" in the design document).
    pub custom_types: Vec<CustomTypeDesc>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Linkage {
    Public,
    Private,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    pub symbol: Symbol,
    pub linkage: Linkage,
    /// The parameters. For the code of an anonymous function the first one is
    /// the closure itself (`Repr::Boxed`), read with
    /// [`Expr::Field`] and [`ObjectLayout::Closure`].
    pub params: Vec<Var>,
    /// Indexed by [`Var`].
    pub vars: Vec<VarInfo>,
    pub body: Stmt,
    /// The 1-based source line of the definition, for panics and debug info.
    pub line: u32,
    /// The parameters the function borrows (inferred by `borrow`): its
    /// callers keep their references, and it neither consumes nor drops
    /// them. The others are owned, as by default.
    pub borrowed: Vec<Var>,
    /// The index of the borrowed parameter the result is borrowed from
    /// (inferred by `borrow`): every return returns that parameter's
    /// fields (transitively) without a reference of its own, and a caller
    /// treats the result like a field of the argument (see
    /// [`Expr::Field`]).
    pub borrowed_return: Option<u32>,
    /// Local variables that do not own a reference (inferred by `rc`): each
    /// with the variable it is borrowed from (a field read's object, or a
    /// borrowed return's argument). Neither dupped nor dropped, they are
    /// valid as long as that variable is, which `rc` keeps alive until
    /// their last use.
    pub lent: Vec<(Var, Var)>,
}

impl Function {
    /// The representation of `var`; `Any` for a variable without
    /// [`VarInfo`].
    pub fn repr(&self, var: Var) -> Repr {
        self.vars
            .get(var.0 as usize)
            .map_or(Repr::Any, |info| info.repr)
    }
}

/// A function's body is a chain of statements as long as the function, so
/// dropping it with the derived (recursive) drop could overflow the stack.
impl Drop for Function {
    fn drop(&mut self) {
        let mut stack = vec![std::mem::replace(&mut self.body, Stmt::Return(Var(0)))];
        while let Some(stmt) = stack.pop() {
            match stmt {
                Stmt::Let { body, .. } | Stmt::Dup { body, .. } | Stmt::Drop { body, .. } => {
                    stack.push(*body)
                }
                Stmt::Switch { cases, default, .. } => {
                    stack.extend(cases.into_iter().map(|(_, case)| case));
                    stack.push(*default);
                }
                Stmt::If {
                    then, otherwise, ..
                } => {
                    stack.push(*then);
                    stack.push(*otherwise);
                }
                Stmt::Join { body, rest, .. } => {
                    stack.push(*body);
                    stack.push(*rest);
                }
                Stmt::Return(_) | Stmt::Jump { .. } | Stmt::Panic { .. } => {}
            }
        }
    }
}

/// Runs `f`, first growing the stack if it is nearly exhausted. Statements
/// nest as deep as a function is long (every `let` holds the rest of the
/// block), so every recursive walk over them goes through this.
pub fn with_stack<R>(f: impl FnOnce() -> R) -> R {
    stacker::maybe_grow(64 * 1024, 1024 * 1024, f)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VarInfo {
    /// The Gleam name this variable came from, if any.
    pub name: Option<EcoString>,
    pub repr: Repr,
    /// Where in the source the variable is defined: the expression a `let`
    /// computes, or the function, for a parameter. The code of its `let`
    /// has this location in the debug info (see "Debug info" in the design
    /// document).
    pub location: Location,
}

impl VarInfo {
    /// A variable without a source location, such as one added by a pass.
    pub fn new(name: Option<EcoString>, repr: Repr) -> Self {
        VarInfo {
            name,
            repr,
            location: Location::NONE,
        }
    }
}

/// A position in the module's source: a 1-based line and column (in bytes),
/// or [`Location::NONE`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Location {
    pub line: u32,
    pub column: u32,
}

impl Location {
    pub const NONE: Location = Location { line: 0, column: 0 };

    pub fn is_none(self) -> bool {
        self.line == 0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Constant {
    pub symbol: Symbol,
    pub linkage: Linkage,
    pub value: ConstantValue,
}

/// A value known at compile time: emitted as static data with rc 0.
#[derive(Clone, Debug, PartialEq)]
pub enum ConstantValue {
    /// A fixnum `Int`, in [`MIN_FIXNUM`, `MAX_FIXNUM`].
    Int(i64),
    /// An `Int` outside the fixnum range: a static `BIGINT` object.
    BigInt(BigInt),
    Float(f64),
    String(EcoString),
    /// A constructor without fields.
    Nullary {
        tag: u32,
    },
    /// A `FIELDS` object: a constructor with fields, a tuple or a list cell;
    /// a `RAW_FIELDS` object when `raw` is not 0 (see [`ObjectLayout`]),
    /// whose raw fields are [`ConstantValue::Float`]s.
    Object {
        tag: u32,
        fields: Vec<ConstantValue>,
        raw: u64,
    },
    /// A top-level Gleam function used as a value.
    FunctionRef {
        symbol: Symbol,
        arity: u32,
    },
    /// The value of another constant, possibly in another module.
    ConstantRef(Symbol),
    /// A `BITS` object holding `size` bits of `bytes`, most significant bit
    /// first (see [`BitArrayOp`]).
    BitArray {
        bytes: Vec<u8>,
        size: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct External {
    /// The C symbol.
    pub symbol: Symbol,
    pub arity: u32,
    /// The C source file, as written in `@external(native, <file>, ...)`,
    /// relative to the module.
    pub file: EcoString,
}

/// How [`Expr::Inspect`] prints a value of a type: the type with its
/// arguments substituted, as far as it is known where the value is inspected.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TypeDesc {
    /// Not known (a type variable): printed from the word alone, best effort.
    Unknown,
    Int,
    Float,
    String,
    BitArray,
    UtfCodepoint,
    Bool,
    Nil,
    List(Box<TypeDesc>),
    Result(Box<TypeDesc>, Box<TypeDesc>),
    /// `gleam/dict.Dict(key, value)`: the runtime's dicts.
    Dict(Box<TypeDesc>, Box<TypeDesc>),
    Tuple(Vec<TypeDesc>),
    Fn {
        arity: u32,
    },
    /// A custom type: the [`CustomTypeDesc`] `symbol` (defined by the type's
    /// module) applied to `args`.
    Custom {
        symbol: Symbol,
        args: Vec<TypeDesc>,
    },
    /// Parameter `n` of the custom type whose constructor field this
    /// describes: only inside a [`CustomTypeDesc`].
    Param(u32),
}

/// The constructors of a custom type, emitted as static data by the module
/// defining the type, under `symbol` (`"<module>.<Type>$type"`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomTypeDesc {
    pub symbol: Symbol,
    /// The number of type parameters: fields refer to them with
    /// [`TypeDesc::Param`].
    pub parameters: u32,
    /// Indexed by constructor tag. Empty for an external type.
    pub constructors: Vec<ConstructorDesc>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConstructorDesc {
    pub name: EcoString,
    pub fields: Vec<TypeDesc>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stmt {
    /// `let var = expr` then `body`.
    Let {
        var: Var,
        expr: Expr,
        body: Box<Stmt>,
    },
    /// Return the (owned) variable. `Let x = Call..; Return x` is a tail call.
    Return(Var),
    /// Branch on `value` (borrowed). `cases` are distinct keys.
    Switch {
        value: Var,
        on: SwitchOn,
        cases: Vec<(i64, Stmt)>,
        default: Box<Stmt>,
    },
    /// Branch on a `Bool` variable (borrowed).
    If {
        condition: Var,
        then: Box<Stmt>,
        otherwise: Box<Stmt>,
    },
    /// Define join point `id`: `body` runs with `params` bound when `rest`
    /// (or `body` itself, for loops) jumps to it. `body` may use variables in
    /// scope at the `Join`.
    Join {
        id: JoinId,
        params: Vec<Var>,
        body: Box<Stmt>,
        rest: Box<Stmt>,
    },
    /// Jump to a join point, passing (owned) arguments.
    Jump { id: JoinId, args: Vec<Var> },
    /// Increment the reference count of `var`. Inserted by `rc` only.
    Dup { var: Var, body: Box<Stmt> },
    /// Decrement the reference count of `var`, freeing it at zero. Inserted
    /// by `rc` only.
    Drop { var: Var, body: Box<Stmt> },
    /// Stop the program. `message` (a `String`, borrowed) is the user's
    /// message, if any.
    Panic {
        kind: PanicKind,
        message: Option<Var>,
        /// The Gleam function the panic is in.
        function: EcoString,
        line: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwitchOn {
    /// The constructor tag. How to read it depends on the variable's
    /// [`Repr`]: `Immediate` is `word >> 1`, `Boxed` is the header tag, `Any`
    /// checks the low bit first.
    Tag,
    /// The value of an `Int` (or `UtfCodepoint`); keys are fixnums. A
    /// `BIGINT` never equals a fixnum, so it takes the default branch.
    Int,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanicKind {
    Panic,
    Todo,
    LetAssert,
    Assert,
}

impl PanicKind {
    pub fn code(self) -> u32 {
        match self {
            PanicKind::Panic => 0,
            PanicKind::Todo => 1,
            PanicKind::LetAssert => 2,
            PanicKind::Assert => 3,
        }
    }
}

/// The kind of object a [`Expr::Field`] reads. The count is at most 255 and
/// does not change the field's offset (see the design document).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectLayout {
    /// A `FIELDS` object with `count` fields, or a `RAW_FIELDS` object when
    /// `raw` is not 0: field `i` is a raw double (an unboxed `Float`, not a
    /// word) when bit `i` of `raw` is set. Exactly the fields whose declared
    /// type in their constructor is `Float` are raw, if their index is below
    /// [`MAX_RAW_FIELDS`] (see "Float boxing" in the design document).
    Fields { count: u32, raw: u64 },
    /// A `CLOSURE` object with this many captured values.
    Closure(u32),
}

impl ObjectLayout {
    /// A `FIELDS` object without raw fields.
    pub fn fields(count: u32) -> Self {
        ObjectLayout::Fields { count, raw: 0 }
    }

    /// Whether field `index` is a raw double.
    pub fn is_raw(self, index: u32) -> bool {
        match self {
            ObjectLayout::Fields { raw, .. } => is_raw(raw, index),
            ObjectLayout::Closure(_) => false,
        }
    }
}

/// Only fields of index below this can be raw doubles: the mask of an
/// object's raw fields is one word.
pub const MAX_RAW_FIELDS: u32 = 64;

/// Whether bit `index` of the raw field mask `raw` is set.
pub fn is_raw(raw: u64, index: u32) -> bool {
    index < MAX_RAW_FIELDS && (raw >> index) & 1 == 1
}

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    /// The same word as another variable (a move: `rc` treats it as a use).
    Var(Var),
    /// An `Int` literal in the fixnum range ([`MIN_FIXNUM`, `MAX_FIXNUM`]).
    Int(i64),
    /// An `Int` literal outside the fixnum range (a static `BIGINT` object).
    BigInt(BigInt),
    /// A `Float` literal: the unboxed double when the variable it is bound
    /// to is [`Repr::Float`], else a static `FLOAT` object.
    Float(f64),
    /// A `String` literal (a static object).
    String(EcoString),
    /// A constructor without fields.
    Nullary { tag: u32 },
    /// The value of a module constant.
    Constant(Symbol),
    /// A top-level Gleam function as a value (its static closure).
    FunctionRef { symbol: Symbol, arity: u32 },
    /// Call a Gleam function. Arguments are owned.
    Call { symbol: Symbol, args: Vec<Var> },
    /// Call a closure. The closure and the arguments are owned.
    CallClosure { closure: Var, args: Vec<Var> },
    /// Call a C external. Arguments are borrowed, the result is owned.
    CallExternal { symbol: Symbol, args: Vec<Var> },
    /// A primitive operation. Arguments are borrowed, the result is owned.
    Prim { op: PrimOp, args: Vec<Var> },
    /// Allocate a `FIELDS` object. Fields are owned (moved in); at least one.
    /// When `raw` is not 0 it is a `RAW_FIELDS` object, whose fields with
    /// their bit set in `raw` are unboxed `Float`s (see [`ObjectLayout`]).
    Construct {
        tag: u32,
        fields: Vec<Var>,
        raw: u64,
    },
    /// Allocate a closure for the anonymous function `code`. Captures are
    /// owned.
    MakeClosure { code: Symbol, captures: Vec<Var> },
    /// Perceus reuse (inserted by `reuse`): consume `object`, a `FIELDS`
    /// object, and make a reuse token. When `object` is unique its fields
    /// are dropped (and overwritten with `Nil`) and the token is the object's
    /// memory; otherwise one reference to it is dropped and the token is
    /// `Nil`. A token is counted like any value: dropping an unused one frees
    /// the memory.
    ///
    /// `kept` are results of `Field` reads of `object` (index, variable)
    /// that take over their field's reference instead of being dupped
    /// (inserted by `rc`, which would otherwise dup them after the read):
    /// a unique object's fields are dropped except those, and for a shared
    /// object each of them is dupped. They own a reference afterwards.
    ///
    /// `unique` (set by `unique`) when `object` is known to be unique: the
    /// reset does not check.
    Reset {
        object: Var,
        kept: Vec<(u32, Var)>,
        unique: bool,
    },
    /// [`Expr::Construct`] in the memory of `token` (owned), a token from
    /// [`Expr::Reset`], when it holds an object of the same size (the same
    /// kind and field count), else in newly allocated memory (freeing the
    /// token's).
    Reuse {
        token: Var,
        tag: u32,
        fields: Vec<Var>,
        raw: u64,
    },
    /// Read field `index` of `object` (borrowed). The result is borrowed
    /// from `object`: `rc` dups it. A raw field (see [`ObjectLayout`]) is
    /// read into a [`Repr::Float`] variable as it is; any other field read
    /// into a [`Repr::Float`] variable is a boxed `Float`, and the result is
    /// its unboxed double.
    Field {
        object: Var,
        index: u32,
        layout: ObjectLayout,
    },
    /// The `String` showing `value` (borrowed) in Gleam syntax, like
    /// `string.inspect` and `echo` on the Erlang target. `type_` is the
    /// value's type.
    Inspect { value: Var, type_: TypeDesc },
    /// A bit array operation. Operands are borrowed, the result is owned.
    BitArray(BitArrayOp),
}

/// Bit array operations: building a bit array from segments, and the tests
/// and reads of bit array patterns.
///
/// A bit array is a sequence of bits; bit 0 is the most significant bit of
/// its first byte. Offsets and sizes are `Int` variables counting bits.
/// Every operand is borrowed (segment values are copied into the new bit
/// array) and the result is owned, like [`Expr::Prim`]. A slice may share the
/// bytes of the bit array it is taken from (see "Bit arrays" in
/// `docs/native-backend.md`): it holds its own counted reference to them.
///
/// Pattern reads must stay within the bit array: lowering only reads after the
/// decision tree's size tests have passed.
#[derive(Clone, Debug, PartialEq)]
pub enum BitArrayOp {
    /// A new bit array, the segments one after the other. A bit array whose
    /// segments are all [`Segment::Literal`] is a static object.
    Build(Vec<Segment>),
    /// The number of bits of `bits` (an `Int`).
    Length { bits: Var },
    /// The `size` bits at `offset` as an `Int` (a `BIGINT` when it is
    /// outside the fixnum range).
    ReadInt {
        bits: Var,
        offset: Var,
        size: Var,
        endianness: Endianness,
        signed: bool,
    },
    /// The `size` (16, 32 or 64) bits at `offset` as an unboxed `Float`.
    /// Only read once [`BitArrayOp::IsFiniteFloat`] holds.
    ReadFloat {
        bits: Var,
        offset: Var,
        size: Var,
        endianness: Endianness,
    },
    /// Whether `size` is 16, 32 or 64 and the `size` bits at `offset` are a
    /// finite float (a `Bool`): Erlang's float segments do not match NaN or
    /// infinities.
    IsFiniteFloat {
        bits: Var,
        offset: Var,
        size: Var,
        endianness: Endianness,
    },
    /// The `size` bits at `offset` as a bit array; all the bits from
    /// `offset` when `size` is `None`.
    Slice {
        bits: Var,
        offset: Var,
        size: Option<Var>,
    },
    /// Whether the `size` bits at `offset` are the first `size` bits of
    /// `expected` (a `Bool`).
    Matches {
        bits: Var,
        offset: Var,
        expected: Vec<u8>,
        size: u64,
    },
    /// The number of bits (an `Int`) of the codepoint in `encoding` starting
    /// at `offset`: 8 to 32. 0 when no valid one does, like Erlang's `utf8`,
    /// `utf16` and `utf32` segments: too few bits left, an overlong UTF-8
    /// sequence, a surrogate, a value above U+10FFFF, or an unpaired UTF-16
    /// surrogate. `endianness` is ignored for UTF-8.
    CodepointLength {
        bits: Var,
        offset: Var,
        encoding: Encoding,
        endianness: Endianness,
    },
    /// The codepoint (a `UtfCodepoint`) in `encoding` at `offset`. Only read
    /// once [`BitArrayOp::CodepointLength`] is not 0.
    ReadCodepoint {
        bits: Var,
        offset: Var,
        encoding: Encoding,
        endianness: Endianness,
    },
}

/// A segment of [`BitArrayOp::Build`]. Sizes are in bits; a negative size
/// counts as 0, like the Erlang target's `lists:max([Size, 0])`. Lowering
/// checks the segments that can be invalid (a float size other than 16, 32
/// and 64, a bit array shorter than its segment's size) and panics before
/// building, where the Erlang target raises `badarg`.
#[derive(Clone, Debug, PartialEq)]
pub enum Segment {
    /// `size` bits of `bytes`, most significant first: a segment known at
    /// compile time.
    Literal { bytes: Vec<u8>, size: u64 },
    /// An `Int`, truncated to `size` bits (two's complement).
    Int {
        value: Var,
        size: Var,
        endianness: Endianness,
    },
    /// An unboxed `Float` as an IEEE 754 float of `size` (16, 32 or 64)
    /// bits.
    Float {
        value: Var,
        size: Var,
        endianness: Endianness,
    },
    /// A bit array: all of it, or its first `size` bits.
    Bits { value: Var, size: Option<Var> },
    /// A `String`, encoded.
    String {
        value: Var,
        encoding: Encoding,
        endianness: Endianness,
    },
    /// A `UtfCodepoint`, encoded.
    Codepoint {
        value: Var,
        encoding: Encoding,
        endianness: Endianness,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Endianness {
    Big,
    Little,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Encoding {
    Utf8,
    Utf16,
    Utf32,
}

impl BitArrayOp {
    /// The variables the operation reads.
    pub fn operands(&self) -> Vec<Var> {
        match self {
            BitArrayOp::Build(segments) => segments
                .iter()
                .flat_map(|segment| match segment {
                    Segment::Literal { .. } => vec![],
                    Segment::Int { value, size, .. } | Segment::Float { value, size, .. } => {
                        vec![*value, *size]
                    }
                    Segment::Bits { value, size } => std::iter::once(*value).chain(*size).collect(),
                    Segment::String { value, .. } | Segment::Codepoint { value, .. } => {
                        vec![*value]
                    }
                })
                .collect(),
            BitArrayOp::Length { bits } => vec![*bits],
            BitArrayOp::ReadInt {
                bits, offset, size, ..
            }
            | BitArrayOp::ReadFloat {
                bits, offset, size, ..
            }
            | BitArrayOp::IsFiniteFloat {
                bits, offset, size, ..
            } => vec![*bits, *offset, *size],
            BitArrayOp::Slice { bits, offset, size } => {
                [*bits, *offset].into_iter().chain(*size).collect()
            }
            BitArrayOp::Matches { bits, offset, .. }
            | BitArrayOp::CodepointLength { bits, offset, .. }
            | BitArrayOp::ReadCodepoint { bits, offset, .. } => vec![*bits, *offset],
        }
    }

    /// Whether the result is a static object: a `Build` of literals only.
    pub fn is_static(&self) -> bool {
        match self {
            BitArrayOp::Build(segments) => segments
                .iter()
                .all(|segment| matches!(segment, Segment::Literal { .. })),
            _ => false,
        }
    }

    /// The representation of the result.
    pub fn result_repr(&self) -> Repr {
        match self {
            BitArrayOp::Build(_) | BitArrayOp::Slice { .. } => Repr::Boxed,
            BitArrayOp::ReadFloat { .. } => Repr::Float,
            BitArrayOp::ReadInt { .. } => Repr::Any,
            BitArrayOp::Length { .. }
            | BitArrayOp::IsFiniteFloat { .. }
            | BitArrayOp::Matches { .. }
            | BitArrayOp::CodepointLength { .. }
            | BitArrayOp::ReadCodepoint { .. } => Repr::Immediate,
        }
    }
}

/// Primitive operations. They borrow their arguments and return owned values.
///
/// `Int` operations have Erlang's semantics: results outside the fixnum range
/// are `BIGINT`s (never an overflow), `IntDiv` and `IntRem` truncate (`div`
/// and `rem`) and give 0 when dividing by zero.
///
/// `Float` operations take and give unboxed `Float`s ([`Repr::Float`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrimOp {
    IntAdd,
    IntSub,
    IntMul,
    IntDiv,
    IntRem,
    IntNegate,
    IntLt,
    IntLtEq,
    IntGt,
    IntGtEq,
    /// `==` on `Int`s.
    IntEq,
    FloatAdd,
    FloatSub,
    FloatMul,
    FloatDiv,
    FloatNegate,
    FloatLt,
    FloatLtEq,
    FloatGt,
    FloatGtEq,
    BoolNot,
    /// `==` on values whose words are equal exactly when the values are:
    /// `Repr::Immediate` types (not `Int`, see [`PrimOp::IntEq`]).
    EqImmediate,
    /// `==` on `Float`s.
    EqFloat,
    /// A new `FLOAT` object holding an unboxed `Float`.
    FloatBox,
    /// The unboxed `Float` of a `FLOAT` object.
    FloatUnbox,
    /// `==` on `String`s.
    EqString,
    /// Structural `==` on any values.
    Eq,
    /// `<>`.
    StringConcat,
    /// Whether the first `String` starts with the second: a string prefix
    /// pattern's check.
    StringStartsWith,
    /// The first `String` without its first bytes, as many as the second
    /// `String` has: the rest of a string prefix pattern. The first must
    /// start with the second.
    StringDropPrefix,
    /// `echo`: writes the first `String` (the header), a newline, the second
    /// `String` (the inspected value) and a newline to stderr, after flushing
    /// stdout. Returns `Nil`.
    Echo,
}

impl PrimOp {
    pub fn name(self) -> &'static str {
        match self {
            PrimOp::IntAdd => "int_add",
            PrimOp::IntSub => "int_sub",
            PrimOp::IntMul => "int_mul",
            PrimOp::IntDiv => "int_div",
            PrimOp::IntRem => "int_rem",
            PrimOp::IntNegate => "int_negate",
            PrimOp::IntLt => "int_lt",
            PrimOp::IntLtEq => "int_lt_eq",
            PrimOp::IntGt => "int_gt",
            PrimOp::IntGtEq => "int_gt_eq",
            PrimOp::IntEq => "int_eq",
            PrimOp::FloatAdd => "float_add",
            PrimOp::FloatSub => "float_sub",
            PrimOp::FloatMul => "float_mul",
            PrimOp::FloatDiv => "float_div",
            PrimOp::FloatNegate => "float_negate",
            PrimOp::FloatLt => "float_lt",
            PrimOp::FloatLtEq => "float_lt_eq",
            PrimOp::FloatGt => "float_gt",
            PrimOp::FloatGtEq => "float_gt_eq",
            PrimOp::BoolNot => "bool_not",
            PrimOp::EqImmediate => "eq_immediate",
            PrimOp::EqFloat => "eq_float",
            PrimOp::FloatBox => "float_box",
            PrimOp::FloatUnbox => "float_unbox",
            PrimOp::EqString => "eq_string",
            PrimOp::Eq => "eq",
            PrimOp::StringConcat => "string_concat",
            PrimOp::StringStartsWith => "string_starts_with",
            PrimOp::StringDropPrefix => "string_drop_prefix",
            PrimOp::Echo => "echo",
        }
    }

    pub fn arity(self) -> usize {
        match self {
            PrimOp::IntNegate
            | PrimOp::FloatNegate
            | PrimOp::BoolNot
            | PrimOp::FloatBox
            | PrimOp::FloatUnbox => 1,
            _ => 2,
        }
    }
}

// --- Printing -----------------------------------------------------------

impl fmt::Display for Module {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "module {}", self.name)?;
        for external in &self.externals {
            writeln!(
                f,
                "external {}/{} from {:?}",
                external.symbol, external.arity, external.file
            )?;
        }
        for custom_type in &self.custom_types {
            writeln!(f, "{custom_type}")?;
        }
        for constant in &self.constants {
            writeln!(
                f,
                "{}const \"{}\" = {}",
                linkage(constant.linkage),
                constant.symbol,
                DisplayConstant(&constant.value)
            )?;
        }
        for function in &self.functions {
            writeln!(f)?;
            write!(f, "{function}")?;
        }
        Ok(())
    }
}

fn linkage(linkage: Linkage) -> &'static str {
    match linkage {
        Linkage::Public => "",
        Linkage::Private => "private ",
    }
}

struct DisplayConstant<'a>(&'a ConstantValue);

impl fmt::Display for DisplayConstant<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            ConstantValue::Int(i) => write!(f, "{i}"),
            ConstantValue::BigInt(i) => write!(f, "{i}"),
            ConstantValue::Float(x) => write!(f, "{x:?}"),
            ConstantValue::String(s) => write!(f, "{s:?}"),
            ConstantValue::Nullary { tag } => write!(f, "#{tag}"),
            ConstantValue::Object { tag, fields, raw } => {
                write!(f, "#{tag}{}(", DisplayRaw(*raw))?;
                for (i, field) in fields.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{}", DisplayConstant(field))?;
                }
                f.write_str(")")
            }
            ConstantValue::FunctionRef { symbol, arity } => write!(f, "fn \"{symbol}\"/{arity}"),
            ConstantValue::ConstantRef(symbol) => write!(f, "const \"{symbol}\""),
            ConstantValue::BitArray { bytes, size } => write_bits(f, bytes, *size),
        }
    }
}

/// ` raw[0, 2]`: the raw fields of an object; nothing when it has none.
struct DisplayRaw(u64);

impl fmt::Display for DisplayRaw {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0 == 0 {
            return Ok(());
        }
        f.write_str(" raw[")?;
        let indexes = (0..MAX_RAW_FIELDS).filter(|index| is_raw(self.0, *index));
        for (i, index) in indexes.enumerate() {
            if i > 0 {
                f.write_str(", ")?;
            }
            write!(f, "{index}")?;
        }
        f.write_str("]")
    }
}

/// `List(Int)`, `#(String, _)`, `fn/2`, `"m.Tree$type"($0)`, ...
impl fmt::Display for TypeDesc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TypeDesc::Unknown => f.write_str("_"),
            TypeDesc::Int => f.write_str("Int"),
            TypeDesc::Float => f.write_str("Float"),
            TypeDesc::String => f.write_str("String"),
            TypeDesc::BitArray => f.write_str("BitArray"),
            TypeDesc::UtfCodepoint => f.write_str("UtfCodepoint"),
            TypeDesc::Bool => f.write_str("Bool"),
            TypeDesc::Nil => f.write_str("Nil"),
            TypeDesc::List(element) => write!(f, "List({element})"),
            TypeDesc::Result(ok, error) => write!(f, "Result({ok}, {error})"),
            TypeDesc::Dict(key, value) => write!(f, "Dict({key}, {value})"),
            TypeDesc::Tuple(elements) => {
                f.write_str("#")?;
                type_descs(f, elements)
            }
            TypeDesc::Fn { arity } => write!(f, "fn/{arity}"),
            TypeDesc::Custom { symbol, args } => {
                write!(f, "\"{symbol}\"")?;
                if args.is_empty() {
                    Ok(())
                } else {
                    type_descs(f, args)
                }
            }
            TypeDesc::Param(n) => write!(f, "${n}"),
        }
    }
}

/// `(a, b, c)`
fn type_descs(f: &mut fmt::Formatter<'_>, descs: &[TypeDesc]) -> fmt::Result {
    f.write_str("(")?;
    for (i, desc) in descs.iter().enumerate() {
        if i > 0 {
            f.write_str(", ")?;
        }
        write!(f, "{desc}")?;
    }
    f.write_str(")")
}

/// `type "m.Tree$type"/1 = Leaf | Node("m.Tree$type"($0), $0)`
impl fmt::Display for CustomTypeDesc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "type \"{}\"/{} =", self.symbol, self.parameters)?;
        for (i, constructor) in self.constructors.iter().enumerate() {
            f.write_str(if i == 0 { " " } else { " | " })?;
            f.write_str(&constructor.name)?;
            if !constructor.fields.is_empty() {
                type_descs(f, &constructor.fields)?;
            }
        }
        Ok(())
    }
}

impl fmt::Display for Function {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}fn \"{}\"(", linkage(self.linkage), self.symbol)?;
        for (i, param) in self.params.iter().enumerate() {
            if i > 0 {
                f.write_str(", ")?;
            }
            if self.borrowed.contains(param) {
                f.write_str("&")?;
            }
            write!(f, "{}", DisplayVar(self, *param))?;
        }
        f.write_str(")")?;
        if let Some(index) = self.borrowed_return {
            write!(f, " -> &{index}")?;
        }
        writeln!(f, " {{")?;
        if !self.lent.is_empty() {
            f.write_str("  lent")?;
            for (i, (var, lender)) in self.lent.iter().enumerate() {
                f.write_str(if i == 0 { " " } else { ", " })?;
                write!(f, "v{} from v{}", var.0, lender.0)?;
            }
            f.write_str("\n")?;
        }
        let mut out = String::new();
        print_stmt(self, &self.body, 1, &mut out)?;
        f.write_str(&out)?;
        writeln!(f, "}}")
    }
}

/// `v3`, `v3:name`, with `!` for `Immediate`, `*` for `Boxed` and `%` for
/// unboxed `Float` variables.
struct DisplayVar<'a>(&'a Function, Var);

impl fmt::Display for DisplayVar<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let info = self.0.vars.get(self.1.0 as usize);
        write!(f, "v{}", self.1.0)?;
        if let Some(info) = info {
            if let Some(name) = &info.name {
                write!(f, ":{name}")?;
            }
            match info.repr {
                Repr::Immediate => f.write_str("!")?,
                Repr::Boxed => f.write_str("*")?,
                Repr::Float => f.write_str("%")?,
                Repr::Any => {}
            }
        }
        Ok(())
    }
}

fn vars(function: &Function, vars: &[Var]) -> String {
    let mut out = String::new();
    for (i, var) in vars.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        let _ = write!(out, "{}", DisplayVar(function, *var));
    }
    out
}

fn print_stmt(function: &Function, stmt: &Stmt, depth: usize, out: &mut String) -> fmt::Result {
    with_stack(|| print_stmt_unguarded(function, stmt, depth, out))
}

fn print_stmt_unguarded(
    function: &Function,
    stmt: &Stmt,
    depth: usize,
    out: &mut String,
) -> fmt::Result {
    let indent = "  ".repeat(depth);
    let v = |var: Var| DisplayVar(function, var);
    match stmt {
        Stmt::Let { var, expr, body } => {
            write!(out, "{indent}let {} = ", v(*var))?;
            print_expr(function, expr, out)?;
            out.push('\n');
            print_stmt(function, body, depth, out)
        }
        Stmt::Return(var) => writeln!(out, "{indent}return {}", v(*var)),
        Stmt::Switch {
            value,
            on,
            cases,
            default,
        } => {
            let on = match on {
                SwitchOn::Tag => "tag",
                SwitchOn::Int => "int",
            };
            writeln!(out, "{indent}switch {on} {} {{", v(*value))?;
            for (key, case) in cases {
                writeln!(out, "{indent}  {key} ->")?;
                print_stmt(function, case, depth + 2, out)?;
            }
            writeln!(out, "{indent}  _ ->")?;
            print_stmt(function, default, depth + 2, out)?;
            writeln!(out, "{indent}}}")
        }
        Stmt::If {
            condition,
            then,
            otherwise,
        } => {
            writeln!(out, "{indent}if {} {{", v(*condition))?;
            print_stmt(function, then, depth + 1, out)?;
            writeln!(out, "{indent}}} else {{")?;
            print_stmt(function, otherwise, depth + 1, out)?;
            writeln!(out, "{indent}}}")
        }
        Stmt::Join {
            id,
            params,
            body,
            rest,
        } => {
            writeln!(out, "{indent}join j{}({}) {{", id.0, vars(function, params))?;
            print_stmt(function, body, depth + 1, out)?;
            writeln!(out, "{indent}}}")?;
            print_stmt(function, rest, depth, out)
        }
        Stmt::Jump { id, args } => {
            writeln!(out, "{indent}jump j{}({})", id.0, vars(function, args))
        }
        Stmt::Dup { var, body } => {
            writeln!(out, "{indent}dup {}", v(*var))?;
            print_stmt(function, body, depth, out)
        }
        Stmt::Drop { var, body } => {
            writeln!(out, "{indent}drop {}", v(*var))?;
            print_stmt(function, body, depth, out)
        }
        Stmt::Panic {
            kind,
            message,
            function: name,
            line,
        } => {
            let kind = match kind {
                PanicKind::Panic => "panic",
                PanicKind::Todo => "todo",
                PanicKind::LetAssert => "let_assert",
                PanicKind::Assert => "assert",
            };
            write!(out, "{indent}{kind} in {name} line {line}")?;
            if let Some(message) = message {
                write!(out, " message {}", v(*message))?;
            }
            out.push('\n');
            Ok(())
        }
    }
}

fn print_expr(function: &Function, expr: &Expr, out: &mut String) -> fmt::Result {
    match expr {
        Expr::Var(var) => write!(out, "{}", DisplayVar(function, *var)),
        Expr::Int(i) => write!(out, "{i}"),
        Expr::BigInt(i) => write!(out, "{i}"),
        Expr::Float(x) => write!(out, "{x:?}"),
        Expr::String(s) => write!(out, "{s:?}"),
        Expr::Nullary { tag } => write!(out, "#{tag}"),
        Expr::Constant(symbol) => write!(out, "const \"{symbol}\""),
        Expr::FunctionRef { symbol, arity } => write!(out, "fn \"{symbol}\"/{arity}"),
        Expr::Call { symbol, args } => write!(out, "call \"{symbol}\"({})", vars(function, args)),
        Expr::CallClosure { closure, args } => write!(
            out,
            "call_closure {}({})",
            DisplayVar(function, *closure),
            vars(function, args)
        ),
        Expr::CallExternal { symbol, args } => {
            write!(out, "call_external \"{symbol}\"({})", vars(function, args))
        }
        Expr::Prim { op, args } => write!(out, "{}({})", op.name(), vars(function, args)),
        Expr::Construct { tag, fields, raw } => write!(
            out,
            "#{tag}{}({})",
            DisplayRaw(*raw),
            vars(function, fields)
        ),
        Expr::MakeClosure { code, captures } => {
            write!(out, "closure \"{code}\"[{}]", vars(function, captures))
        }
        Expr::Reset {
            object,
            kept,
            unique,
        } => {
            let unique = if *unique { "unique " } else { "" };
            write!(out, "reset {unique}{}", DisplayVar(function, *object))?;
            if !kept.is_empty() {
                let kept: Vec<String> = kept
                    .iter()
                    .map(|(index, var)| format!("{index} {}", DisplayVar(function, *var)))
                    .collect();
                write!(out, " keep({})", kept.join(", "))?;
            }
            Ok(())
        }
        Expr::Reuse {
            token,
            tag,
            fields,
            raw,
        } => write!(
            out,
            "#{tag}@{}{}({})",
            DisplayVar(function, *token),
            DisplayRaw(*raw),
            vars(function, fields)
        ),
        Expr::Field {
            object,
            index,
            layout,
        } => {
            let layout = match layout {
                ObjectLayout::Fields { count, raw } => {
                    format!("fields/{count}{}", DisplayRaw(*raw))
                }
                ObjectLayout::Closure(n) => format!("closure/{n}"),
            };
            write!(out, "{}.{index} ({layout})", DisplayVar(function, *object))
        }
        Expr::Inspect { value, type_ } => {
            write!(out, "inspect({}) as {type_}", DisplayVar(function, *value))
        }
        Expr::BitArray(op) => print_bit_array_op(function, op, out),
    }
}

/// `<<1, 2, 5:3>>`: whole bytes, then the remaining bits as `value:size`.
pub fn write_bits(out: &mut impl Write, bytes: &[u8], size: u64) -> fmt::Result {
    out.write_str("<<")?;
    let whole = (size / 8) as usize;
    let rest = (size % 8) as u32;
    for (i, byte) in bytes.iter().take(whole).enumerate() {
        if i > 0 {
            out.write_str(", ")?;
        }
        write!(out, "{byte}")?;
    }
    if rest > 0 {
        if whole > 0 {
            out.write_str(", ")?;
        }
        let last = bytes.get(whole).copied().unwrap_or(0);
        write!(out, "{}:{rest}", last >> (8 - rest))?;
    }
    out.write_str(">>")
}

fn endianness_name(endianness: Endianness) -> &'static str {
    match endianness {
        Endianness::Big => "big",
        Endianness::Little => "little",
    }
}

fn encoding_name(encoding: Encoding) -> &'static str {
    match encoding {
        Encoding::Utf8 => "utf8",
        Encoding::Utf16 => "utf16",
        Encoding::Utf32 => "utf32",
    }
}

fn print_segment(function: &Function, segment: &Segment, out: &mut String) -> fmt::Result {
    let v = |var: Var| DisplayVar(function, var);
    match segment {
        Segment::Literal { bytes, size } => write_bits(out, bytes, *size),
        Segment::Int {
            value,
            size,
            endianness,
        } => write!(
            out,
            "int({}, {}) {}",
            v(*value),
            v(*size),
            endianness_name(*endianness)
        ),
        Segment::Float {
            value,
            size,
            endianness,
        } => write!(
            out,
            "float({}, {}) {}",
            v(*value),
            v(*size),
            endianness_name(*endianness)
        ),
        Segment::Bits { value, size: None } => write!(out, "bits({})", v(*value)),
        Segment::Bits {
            value,
            size: Some(size),
        } => write!(out, "bits({}, {})", v(*value), v(*size)),
        Segment::String {
            value,
            encoding,
            endianness,
        } => write!(
            out,
            "string({}) {} {}",
            v(*value),
            encoding_name(*encoding),
            endianness_name(*endianness)
        ),
        Segment::Codepoint {
            value,
            encoding,
            endianness,
        } => write!(
            out,
            "codepoint({}) {} {}",
            v(*value),
            encoding_name(*encoding),
            endianness_name(*endianness)
        ),
    }
}

fn print_bit_array_op(function: &Function, op: &BitArrayOp, out: &mut String) -> fmt::Result {
    let v = |var: Var| DisplayVar(function, var);
    match op {
        BitArrayOp::Build(segments) => {
            out.push_str("bits[");
            for (i, segment) in segments.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                print_segment(function, segment, out)?;
            }
            out.push(']');
            Ok(())
        }
        BitArrayOp::Length { bits } => write!(out, "bits_length({})", v(*bits)),
        BitArrayOp::ReadInt {
            bits,
            offset,
            size,
            endianness,
            signed,
        } => write!(
            out,
            "bits_read_int({}, {}, {}) {} {}",
            v(*bits),
            v(*offset),
            v(*size),
            endianness_name(*endianness),
            if *signed { "signed" } else { "unsigned" }
        ),
        BitArrayOp::ReadFloat {
            bits,
            offset,
            size,
            endianness,
        } => write!(
            out,
            "bits_read_float({}, {}, {}) {}",
            v(*bits),
            v(*offset),
            v(*size),
            endianness_name(*endianness)
        ),
        BitArrayOp::IsFiniteFloat {
            bits,
            offset,
            size,
            endianness,
        } => write!(
            out,
            "bits_is_finite_float({}, {}, {}) {}",
            v(*bits),
            v(*offset),
            v(*size),
            endianness_name(*endianness)
        ),
        BitArrayOp::Slice {
            bits,
            offset,
            size: None,
        } => write!(out, "bits_slice({}, {})", v(*bits), v(*offset)),
        BitArrayOp::Slice {
            bits,
            offset,
            size: Some(size),
        } => write!(
            out,
            "bits_slice({}, {}, {})",
            v(*bits),
            v(*offset),
            v(*size)
        ),
        BitArrayOp::Matches {
            bits,
            offset,
            expected,
            size,
        } => {
            write!(out, "bits_matches({}, {}, ", v(*bits), v(*offset))?;
            write_bits(out, expected, *size)?;
            out.push(')');
            Ok(())
        }
        BitArrayOp::CodepointLength {
            bits,
            offset,
            encoding,
            endianness,
        } => write!(
            out,
            "bits_codepoint_length({}, {}) {} {}",
            v(*bits),
            v(*offset),
            encoding_name(*encoding),
            endianness_name(*endianness)
        ),
        BitArrayOp::ReadCodepoint {
            bits,
            offset,
            encoding,
            endianness,
        } => write!(
            out,
            "bits_read_codepoint({}, {}) {} {}",
            v(*bits),
            v(*offset),
            encoding_name(*encoding),
            endianness_name(*endianness)
        ),
    }
}
