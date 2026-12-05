//! An interpreter for NIR, to test `lower` and `rc` without LLVM.
//!
//! The heap mirrors the C runtime (`docs/native-backend.md`): every value is
//! a 64-bit [`Word`], an odd word is an immediate (a fixnum `Int` or a
//! constructor without fields) and an even word points to an object with a
//! reference count, a tag and fields. An `Int` outside the fixnum range is a
//! `BIGINT` object ([`Data::Int`]); one inside it is always a fixnum, which
//! the interpreter checks. Static data (literals, constants, closures of
//! top-level functions) is immortal (rc 0).
//!
//! Unlike the runtime, the interpreter checks every memory access: a freed
//! object's slot gets a new generation, so a stale pointer is detected
//! when it is read ([`MemoryFault::UseAfterFree`]), dropped
//! ([`MemoryFault::DoubleFree`]) or dupped ([`MemoryFault::DupAfterFree`]).
//! [`Program::run`] also reports the objects still alive after the result is
//! dropped ([`InterpError::Leaks`]).
//!
//! Calls run on an explicit stack, so deep recursion does not grow the Rust
//! stack, and tail calls (`let x = call ..; return x`) reuse their frame.
//!
//! What `echo` writes to stderr is collected in [`Program::stderr`].

mod inspect;

pub use inspect::{CustomTypes, format_float, inspect};

use super::bits::{Bits, COPY_MAX_BITS};
use super::nir::{
    self, BitArrayOp, ConstantValue, Expr, Function, JoinId, ObjectLayout, PanicKind, PrimOp, Repr,
    Segment, Stmt, SwitchOn, Symbol, Var,
};
use ecow::EcoString;
use num_bigint::BigInt;
use num_traits::{ToPrimitive, Zero};
use std::collections::{HashMap, HashSet};
use std::fmt;

/// The smallest and largest fixnum `Int`s: [-2^62, 2^62).
pub const MIN_INT: i64 = nir::MIN_FIXNUM;
pub const MAX_INT: i64 = nir::MAX_FIXNUM;

/// A value: an immediate (odd) or a pointer (even, never 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Word(pub u64);

impl Word {
    pub const FALSE: Word = Word(1);
    pub const TRUE: Word = Word(3);
    pub const NIL: Word = Word(1);

    /// The fixnum `n`, if it is in range.
    pub fn int(n: i64) -> Option<Word> {
        (MIN_INT..=MAX_INT)
            .contains(&n)
            .then_some(Word(((n << 1) | 1) as u64))
    }

    /// A constructor without fields.
    pub fn nullary(tag: u32) -> Word {
        Word((u64::from(tag) << 1) | 1)
    }

    pub fn bool(value: bool) -> Word {
        if value { Word::TRUE } else { Word::FALSE }
    }

    pub fn is_pointer(self) -> bool {
        self.0 & 1 == 0
    }

    /// The value of an immediate (an `Int` or a tag).
    pub fn immediate(self) -> Option<i64> {
        (!self.is_pointer()).then_some((self.0 as i64) >> 1)
    }

    fn pointer(slot: usize, generation: u32) -> Word {
        Word((u64::from(generation) << 32) | ((slot as u64 + 1) << 3))
    }

    fn slot(self) -> usize {
        (((self.0 & 0xFFFF_FFFF) >> 3) as usize).wrapping_sub(1)
    }

    fn generation(self) -> u32 {
        (self.0 >> 32) as u32
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    /// The reference count; 0 for static (immortal) objects.
    pub rc: u32,
    pub tag: u16,
    pub data: Data,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Data {
    /// A `FIELDS` object, or a `RAW_FIELDS` one when `raw` is not 0: the
    /// fields whose bit is set in `raw` hold the bits of a double, not a word
    /// (see [`nir::ObjectLayout`]).
    Fields {
        fields: Vec<Word>,
        raw: u64,
    },
    Closure {
        code: Code,
        captures: Vec<Word>,
    },
    Float(f64),
    String(EcoString),
    Bits(BitsData),
    /// A `BIGINT`: an `Int` outside the fixnum range.
    Int(BigInt),
}

/// A `BITS` object, like the runtime's (see "Bit arrays" in the design
/// document): its own bytes, or a slice of a flat bit array it holds a
/// reference to.
#[derive(Clone, Debug, PartialEq)]
pub enum BitsData {
    Flat(Bits),
    Slice {
        /// A flat bit array.
        owner: Word,
        /// The first bit in the owner.
        offset: u64,
        len: u64,
    },
}

/// What calling a closure runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Code {
    /// An anonymous function's code: called with the closure first.
    Anonymous(Symbol),
    /// The static closure of a top-level function (`$closure`): its code
    /// drops the closure and calls the function.
    Function { symbol: Symbol, arity: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryFault {
    /// Reading a freed object.
    UseAfterFree,
    /// Dropping a freed object.
    DoubleFree,
    /// Dupping a freed object.
    DupAfterFree,
}

/// An error from the heap, without the function it happened in.
#[derive(Clone, Debug, PartialEq)]
pub enum HeapError {
    Memory {
        fault: MemoryFault,
        word: Word,
    },
    /// Not the kind of value the operation expects: an ill-typed program.
    Malformed(String),
}

impl fmt::Display for HeapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HeapError::Memory { fault, word } => write!(f, "{fault:?} of {:#x}", word.0),
            HeapError::Malformed(message) => f.write_str(message),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum InterpError {
    /// A `Panic` statement ran.
    Panic {
        kind: PanicKind,
        message: Option<String>,
        function: EcoString,
        line: u32,
    },
    /// A reference counting error.
    Memory {
        fault: MemoryFault,
        function: Symbol,
        word: Word,
    },
    /// Objects still alive when the program finished, rendered with their
    /// reference counts.
    Leaks(Vec<String>),
    /// The program is not well formed: an unknown function, a variable read
    /// before it is defined, a value of the wrong kind, ...
    Malformed { function: Symbol, message: String },
    /// An external returned an error.
    External { symbol: Symbol, message: String },
}

impl fmt::Display for InterpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InterpError::Panic {
                kind,
                message,
                function,
                line,
            } => {
                write!(f, "{kind:?} in {function} line {line}")?;
                if let Some(message) = message {
                    write!(f, ": {message}")?;
                }
                Ok(())
            }
            InterpError::Memory {
                fault,
                function,
                word,
            } => write!(f, "{fault:?} of {:#x} in {function}", word.0),
            InterpError::Leaks(objects) => write!(f, "leaked {}", objects.join(", ")),
            InterpError::Malformed { function, message } => write!(f, "{function}: {message}"),
            InterpError::External { symbol, message } => {
                write!(f, "external {symbol}: {message}")
            }
        }
    }
}

impl HeapError {
    fn in_function(self, function: &Symbol) -> InterpError {
        match self {
            HeapError::Memory { fault, word } => InterpError::Memory {
                fault,
                function: function.clone(),
                word,
            },
            HeapError::Malformed(message) => InterpError::Malformed {
                function: function.clone(),
                message,
            },
        }
    }
}

fn malformed<T>(message: impl Into<String>) -> Result<T, HeapError> {
    Err(HeapError::Malformed(message.into()))
}

// --- Heap -------------------------------------------------------------------

#[derive(Debug, Default)]
pub struct Heap {
    slots: Vec<Slot>,
    free: Vec<usize>,
    static_strings: HashMap<EcoString, Word>,
    static_bits: HashMap<Bits, Word>,
    static_floats: HashMap<u64, Word>,
    static_ints: HashMap<BigInt, Word>,
    static_closures: HashMap<Symbol, Word>,
}

#[derive(Debug)]
struct Slot {
    generation: u32,
    object: Option<Object>,
}

impl Heap {
    fn alloc(&mut self, object: Object) -> Word {
        match self.free.pop() {
            Some(index) => {
                let Some(slot) = self.slots.get_mut(index) else {
                    unreachable!("free slot out of range");
                };
                slot.object = Some(object);
                Word::pointer(index, slot.generation)
            }
            None => {
                self.slots.push(Slot {
                    generation: 0,
                    object: Some(object),
                });
                Word::pointer(self.slots.len() - 1, 0)
            }
        }
    }

    fn alloc_data(&mut self, rc: u32, tag: u16, data: Data) -> Word {
        self.alloc(Object { rc, tag, data })
    }

    /// A new `String` (rc 1).
    pub fn string(&mut self, string: &str) -> Word {
        self.alloc_data(1, 0, Data::String(string.into()))
    }

    /// A new `Float` (rc 1).
    pub fn float(&mut self, value: f64) -> Word {
        self.alloc_data(1, 0, Data::Float(value))
    }

    /// The `Int` `value`: a fixnum, or a new `BIGINT` (rc 1) outside the
    /// fixnum range.
    pub fn int(&mut self, value: &BigInt) -> Word {
        match nir::fixnum_value(value).and_then(Word::int) {
            Some(word) => word,
            None => self.alloc_data(1, 0, Data::Int(value.clone())),
        }
    }

    fn static_int(&mut self, value: &BigInt) -> Word {
        if let Some(word) = nir::fixnum_value(value).and_then(Word::int) {
            return word;
        }
        if let Some(word) = self.static_ints.get(value) {
            return *word;
        }
        let word = self.alloc_data(0, 0, Data::Int(value.clone()));
        let _ = self.static_ints.insert(value.clone(), word);
        word
    }

    /// A new `FIELDS` object (rc 1), taking ownership of the fields.
    pub fn construct(&mut self, tag: u16, fields: Vec<Word>) -> Word {
        self.construct_raw(tag, fields, 0)
    }

    /// A new `FIELDS` object (rc 1), taking ownership of the fields, whose
    /// fields with their bit set in `raw` hold doubles.
    pub fn construct_raw(&mut self, tag: u16, fields: Vec<Word>, raw: u64) -> Word {
        self.alloc_data(1, tag, Data::Fields { fields, raw })
    }

    /// `Reset`: consumes `word`, a `FIELDS` object, returning a reuse
    /// token: the object itself with its fields dropped (and set to `Nil`)
    /// when it is unique, else `Nil` after dropping a reference. `kept`
    /// fields (index, value read from it) take over the object's reference
    /// when it is unique and are dupped otherwise.
    pub fn reset(&mut self, word: Word, kept: &[(u32, Word)]) -> Result<Word, HeapError> {
        let object = self.object_mut(word, MemoryFault::DoubleFree)?;
        let rc = object.rc;
        let Data::Fields { fields, raw } = &mut object.data else {
            return malformed(format!("reset of {:#x}, which has no fields", word.0));
        };
        let raw = *raw;
        for (index, value) in kept {
            if nir::is_raw(raw, *index) || fields.get(*index as usize) != Some(value) {
                return malformed(format!(
                    "reset of {:#x} keeps a wrong field {index}",
                    word.0
                ));
            }
        }
        if rc == 1 {
            let dropped = std::mem::replace(fields, vec![Word::NIL; fields.len()]);
            for (index, field) in dropped.into_iter().enumerate() {
                let index = index as u32;
                if !nir::is_raw(raw, index) && !kept.iter().any(|(kept, _)| *kept == index) {
                    self.drop_value(field)?;
                }
            }
            return Ok(word);
        }
        if rc > 1 {
            object.rc -= 1;
        }
        for (_, value) in kept {
            self.dup(*value)?;
        }
        Ok(Word::NIL)
    }

    /// Fails unless `word` is an object with exactly one reference (a
    /// [`nir::Expr::Reset`] known to be unique).
    pub fn check_unique(&mut self, word: Word) -> Result<(), HeapError> {
        let object = self.object_mut(word, MemoryFault::DoubleFree)?;
        if object.rc != 1 {
            return malformed(format!(
                "unique reset of {:#x}, which has {} references",
                word.0, object.rc
            ));
        }
        Ok(())
    }

    /// `Reuse`: constructs in the memory of `token` (consumed) when it is a
    /// reset object of the same size (as many fields, and raw ones in both
    /// or neither, like the runtime's kind and count), else allocates
    /// (dropping `token`).
    pub fn reuse(
        &mut self,
        token: Word,
        tag: u16,
        fields: Vec<Word>,
        raw: u64,
    ) -> Result<Word, HeapError> {
        if token.is_pointer() {
            let object = self.object_mut(token, MemoryFault::UseAfterFree)?;
            match &object.data {
                Data::Fields {
                    fields: old,
                    raw: old_raw,
                } if object.rc == 1
                    && old.len() == fields.len()
                    && (*old_raw == 0) == (raw == 0)
                    && old.iter().all(|field| *field == Word::NIL) =>
                {
                    object.tag = tag;
                    object.data = Data::Fields { fields, raw };
                    return Ok(token);
                }
                Data::Fields { fields: old, .. } if old.iter().all(|field| *field == Word::NIL) => {
                    self.drop_value(token)?
                }
                _ => return malformed(format!("reuse of {:#x}, which is not a token", token.0)),
            }
        }
        Ok(self.construct_raw(tag, fields, raw))
    }

    fn static_string(&mut self, string: &EcoString) -> Word {
        if let Some(word) = self.static_strings.get(string) {
            return *word;
        }
        let word = self.alloc_data(0, 0, Data::String(string.clone()));
        let _ = self.static_strings.insert(string.clone(), word);
        word
    }

    fn static_float(&mut self, value: f64) -> Word {
        if let Some(word) = self.static_floats.get(&value.to_bits()) {
            return *word;
        }
        let word = self.alloc_data(0, 0, Data::Float(value));
        let _ = self.static_floats.insert(value.to_bits(), word);
        word
    }

    fn static_bits(&mut self, bits: Bits) -> Word {
        if let Some(word) = self.static_bits.get(&bits) {
            return *word;
        }
        let word = self.alloc_data(0, 0, Data::Bits(BitsData::Flat(bits.clone())));
        let _ = self.static_bits.insert(bits, word);
        word
    }

    /// A new flat bit array (rc 1).
    pub fn new_bits(&mut self, bits: Bits) -> Word {
        self.alloc_data(1, 0, Data::Bits(BitsData::Flat(bits)))
    }

    /// The contents of a bit array.
    pub fn read_bits(&self, word: Word) -> Result<Bits, HeapError> {
        match &self.object(word)?.data {
            Data::Bits(BitsData::Flat(bits)) => Ok(bits.clone()),
            Data::Bits(BitsData::Slice { owner, offset, len }) => {
                match &self.object(*owner)?.data {
                    Data::Bits(BitsData::Flat(bits)) if offset + len <= bits.len() => {
                        Ok(bits.slice(*offset, *len))
                    }
                    _ => malformed(format!("{:#x} is not a valid slice", word.0)),
                }
            }
            _ => malformed(format!("{:#x} is not a BitArray", word.0)),
        }
    }

    /// The `len` bits of the bit array `word` (borrowed) from `offset`, as a
    /// new reference: the same object, a copy, or a slice sharing the bytes,
    /// like `gleam_rt_bits_slice`.
    pub fn slice_bits(&mut self, word: Word, offset: u64, len: u64) -> Result<Word, HeapError> {
        let bits = self.read_bits(word)?;
        if offset.checked_add(len).is_none_or(|end| end > bits.len()) {
            return malformed(format!(
                "slice of {len} bits at {offset} of a bit array of {} bits",
                bits.len()
            ));
        }
        if offset == 0 && len == bits.len() {
            self.dup(word)?;
            return Ok(word);
        }
        if len <= COPY_MAX_BITS {
            return Ok(self.new_bits(bits.slice(offset, len)));
        }
        let (owner, start) = match &self.object(word)?.data {
            Data::Bits(BitsData::Slice {
                owner,
                offset: start,
                ..
            }) => (*owner, *start),
            _ => (word, 0),
        };
        self.dup(owner)?;
        Ok(self.alloc_data(
            1,
            0,
            Data::Bits(BitsData::Slice {
                owner,
                offset: start + offset,
                len,
            }),
        ))
    }

    fn static_closure(&mut self, symbol: &Symbol, arity: u32) -> Word {
        if let Some(word) = self.static_closures.get(symbol) {
            return *word;
        }
        let code = Code::Function {
            symbol: symbol.clone(),
            arity,
        };
        let captures = vec![];
        let word = self.alloc_data(0, 0, Data::Closure { code, captures });
        let _ = self.static_closures.insert(symbol.clone(), word);
        word
    }

    /// The object `word` points to, if it is alive.
    pub fn object(&self, word: Word) -> Result<&Object, HeapError> {
        if !word.is_pointer() {
            return malformed(format!("{:#x} is not a pointer", word.0));
        }
        match self.slots.get(word.slot()) {
            Some(Slot {
                generation,
                object: Some(object),
            }) if *generation == word.generation() => Ok(object),
            Some(_) => Err(HeapError::Memory {
                fault: MemoryFault::UseAfterFree,
                word,
            }),
            None => malformed(format!("{:#x} is not a heap pointer", word.0)),
        }
    }

    fn object_mut(&mut self, word: Word, fault: MemoryFault) -> Result<&mut Object, HeapError> {
        if !word.is_pointer() {
            return malformed(format!("{:#x} is not a pointer", word.0));
        }
        match self.slots.get_mut(word.slot()) {
            Some(Slot {
                generation,
                object: Some(object),
            }) if *generation == word.generation() => Ok(object),
            Some(_) => Err(HeapError::Memory { fault, word }),
            None => malformed(format!("{:#x} is not a heap pointer", word.0)),
        }
    }

    /// Checks that `word` is an immediate or points to a live object.
    pub fn check(&self, word: Word) -> Result<(), HeapError> {
        if word.is_pointer() {
            let _ = self.object(word)?;
        }
        Ok(())
    }

    /// The value of an `Int`: a fixnum or a `BIGINT` (which must be outside
    /// the fixnum range).
    pub fn read_int(&self, word: Word) -> Result<BigInt, HeapError> {
        if let Some(n) = word.immediate() {
            return Ok(BigInt::from(n));
        }
        match &self.object(word)?.data {
            Data::Int(n) if nir::fixnum_value(n).is_none() => Ok(n.clone()),
            Data::Int(n) => malformed(format!("BIGINT {n} is in the fixnum range")),
            _ => malformed(format!("{:#x} is not an Int", word.0)),
        }
    }

    pub fn read_float(&self, word: Word) -> Result<f64, HeapError> {
        match self.object(word)?.data {
            Data::Float(value) => Ok(value),
            _ => malformed(format!("{:#x} is not a Float", word.0)),
        }
    }

    pub fn read_string(&self, word: Word) -> Result<&EcoString, HeapError> {
        match &self.object(word)?.data {
            Data::String(string) => Ok(string),
            _ => malformed(format!("{:#x} is not a String", word.0)),
        }
    }

    /// `Dup`: one more reference.
    pub fn dup(&mut self, word: Word) -> Result<(), HeapError> {
        if word.is_pointer() {
            let object = self.object_mut(word, MemoryFault::DupAfterFree)?;
            if object.rc > 0 {
                object.rc += 1;
            }
        }
        Ok(())
    }

    /// `Drop`: one reference less, freeing the object (and dropping its
    /// fields, iteratively) at zero.
    pub fn drop_value(&mut self, word: Word) -> Result<(), HeapError> {
        // The common cases, without allocating the work list.
        if !word.is_pointer() {
            return Ok(());
        }
        let object = self.object_mut(word, MemoryFault::DoubleFree)?;
        if object.rc != 1 {
            object.rc = object.rc.saturating_sub(1);
            return Ok(());
        }
        let mut work = vec![word];
        while let Some(word) = work.pop() {
            if !word.is_pointer() {
                continue;
            }
            let object = self.object_mut(word, MemoryFault::DoubleFree)?;
            match object.rc {
                0 => continue,
                1 => {}
                _ => {
                    object.rc -= 1;
                    continue;
                }
            }
            let index = word.slot();
            let Some(slot) = self.slots.get_mut(index) else {
                unreachable!("live object out of range");
            };
            let object = slot.object.take();
            slot.generation = slot.generation.wrapping_add(1);
            self.free.push(index);
            match object.map(|object| object.data) {
                Some(Data::Fields { fields, raw }) => work.extend(
                    fields
                        .into_iter()
                        .enumerate()
                        .filter(|(index, _)| !nir::is_raw(raw, *index as u32))
                        .map(|(_, field)| field),
                ),
                Some(Data::Closure { captures, .. }) => work.extend(captures),
                Some(Data::Bits(BitsData::Slice { owner, .. })) => work.push(owner),
                Some(
                    Data::Float(_) | Data::String(_) | Data::Int(_) | Data::Bits(BitsData::Flat(_)),
                )
                | None => {}
            }
        }
        Ok(())
    }

    /// The objects with a non-zero reference count.
    pub fn live_objects(&self) -> Vec<Word> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(index, slot)| match &slot.object {
                Some(object) if object.rc > 0 => Some(Word::pointer(index, slot.generation)),
                _ => None,
            })
            .collect()
    }

    /// The live objects, rendered with their reference counts.
    pub fn leaks(&self) -> Vec<String> {
        self.live_objects()
            .into_iter()
            .map(|word| {
                let rc = self.object(word).map(|object| object.rc).unwrap_or(0);
                format!("{} (rc {rc})", self.render(word))
            })
            .collect()
    }

    /// The value as text: immediates as integers, `#tag(fields)`, floats,
    /// quoted strings, `closure "code"[captures]`, `<freed>` for a freed
    /// object.
    pub fn render(&self, word: Word) -> String {
        enum Item {
            Word(Word),
            /// A raw field: the bits of a double.
            Raw(u64),
            Text(&'static str),
        }
        let mut out = String::new();
        let mut work = vec![Item::Word(word)];
        while let Some(item) = work.pop() {
            let word = match item {
                Item::Text(text) => {
                    out.push_str(text);
                    continue;
                }
                Item::Raw(bits) => {
                    out.push_str(&format!("{:?}", f64::from_bits(bits)));
                    continue;
                }
                Item::Word(word) => word,
            };
            if let Some(n) = word.immediate() {
                out.push_str(&n.to_string());
                continue;
            }
            let Ok(object) = self.object(word) else {
                out.push_str("<freed>");
                continue;
            };
            let (words, raw) = match &object.data {
                Data::Float(value) => {
                    out.push_str(&format!("{value:?}"));
                    continue;
                }
                Data::String(string) => {
                    out.push_str(&format!("{string:?}"));
                    continue;
                }
                Data::Int(n) => {
                    out.push_str(&n.to_string());
                    continue;
                }
                Data::Bits(_) => {
                    match self.read_bits(word) {
                        Ok(bits) => {
                            let _ = nir::write_bits(&mut out, bits.bytes(), bits.len());
                        }
                        Err(_) => out.push_str("<bad bit array>"),
                    }
                    continue;
                }
                Data::Fields { fields, raw } => {
                    out.push_str(&format!("#{}(", object.tag));
                    work.push(Item::Text(")"));
                    (fields, *raw)
                }
                Data::Closure { code, captures } => {
                    match code {
                        Code::Anonymous(symbol) => out.push_str(&format!("closure {symbol:?}[")),
                        Code::Function { symbol, arity } => {
                            out.push_str(&format!("fn {symbol:?}/{arity}["));
                        }
                    }
                    work.push(Item::Text("]"));
                    (captures, 0)
                }
            };
            for (i, word) in words.iter().enumerate().rev() {
                work.push(if nir::is_raw(raw, i as u32) {
                    Item::Raw(word.0)
                } else {
                    Item::Word(*word)
                });
                if i > 0 {
                    work.push(Item::Text(", "));
                }
            }
        }
        out
    }

    /// Structural equality, iteratively. Closures are equal when they are
    /// the same object.
    pub fn equal(&self, left: Word, right: Word) -> Result<bool, HeapError> {
        let mut work = vec![(left, right)];
        while let Some((left, right)) = work.pop() {
            if left == right {
                self.check(left)?;
                continue;
            }
            if !left.is_pointer() || !right.is_pointer() {
                return Ok(false);
            }
            let (left_word, right_word) = (left, right);
            let (left, right) = (self.object(left)?, self.object(right)?);
            match (&left.data, &right.data) {
                (Data::Bits(_), Data::Bits(_)) => {
                    if self.read_bits(left_word)? != self.read_bits(right_word)? {
                        return Ok(false);
                    }
                }
                (
                    Data::Fields {
                        fields: a,
                        raw: a_raw,
                    },
                    Data::Fields {
                        fields: b,
                        raw: b_raw,
                    },
                ) => {
                    if left.tag != right.tag || a.len() != b.len() || a_raw != b_raw {
                        return Ok(false);
                    }
                    for (index, (a, b)) in a.iter().zip(b).enumerate() {
                        if !nir::is_raw(*a_raw, index as u32) {
                            work.push((*a, *b));
                        } else if f64::from_bits(a.0) != f64::from_bits(b.0) {
                            // Like the runtime's `FLOAT`s: `==` on doubles.
                            return Ok(false);
                        }
                    }
                }
                (Data::Float(a), Data::Float(b)) if a == b => {}
                (Data::String(a), Data::String(b)) if a == b => {}
                (Data::Int(a), Data::Int(b)) if a == b => {}
                _ => return Ok(false),
            }
        }
        Ok(true)
    }
}

// --- Program ----------------------------------------------------------------

/// Functions by symbol, looked up on every call: hashed with FNV-1a, much
/// faster than the default hasher in the debug builds the tests use.
type Functions = HashMap<Symbol, Function, std::hash::BuildHasherDefault<Fnv>>;

#[derive(Default)]
struct Fnv(u64);

impl std::hash::Hasher for Fnv {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        let mut hash = if self.0 == 0 {
            0xcbf2_9ce4_8422_2325
        } else {
            self.0
        };
        for byte in bytes {
            hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        }
        self.0 = hash;
    }
}

/// A C external: borrows its arguments, returns an owned value.
pub type External = Box<dyn FnMut(&mut Heap, &[Word]) -> Result<Word, String>>;

/// A set of NIR modules, with a heap, ready to call.
pub struct Program {
    functions: Functions,
    constants: HashMap<Symbol, Word>,
    externals: HashMap<Symbol, External>,
    heap: Heap,
    custom_types: CustomTypes,
    /// What `echo` wrote.
    stderr: String,
}

impl fmt::Debug for Program {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Program")
            .field("functions", &self.functions.keys().collect::<Vec<_>>())
            .field("constants", &self.constants)
            .field("externals", &self.externals.keys().collect::<Vec<_>>())
            .field("heap", &self.heap)
            .finish()
    }
}

impl Program {
    /// Loads the modules and evaluates their constants (as static data).
    pub fn new(modules: &[nir::Module]) -> Result<Program, InterpError> {
        let program_error = |message: String| InterpError::Malformed {
            function: "<program>".into(),
            message,
        };
        let mut functions = Functions::default();
        let mut definitions = HashMap::new();
        let mut custom_types = CustomTypes::new();
        for module in modules {
            for custom_type in &module.custom_types {
                if custom_types
                    .insert(custom_type.symbol.clone(), custom_type.clone())
                    .is_some()
                {
                    return Err(program_error(format!(
                        "{} defined twice",
                        custom_type.symbol
                    )));
                }
            }
            for function in &module.functions {
                if functions
                    .insert(function.symbol.clone(), clone_function(function))
                    .is_some()
                {
                    return Err(program_error(format!("{} defined twice", function.symbol)));
                }
            }
            for constant in &module.constants {
                if definitions
                    .insert(constant.symbol.clone(), &constant.value)
                    .is_some()
                {
                    return Err(program_error(format!("{} defined twice", constant.symbol)));
                }
            }
        }

        let mut heap = Heap::default();
        let mut constants = HashMap::new();
        let mut symbols: Vec<_> = definitions.keys().cloned().collect();
        symbols.sort();
        for symbol in symbols {
            let _ = constant(
                &mut heap,
                &definitions,
                &mut constants,
                &mut HashSet::new(),
                &symbol,
            )
            .map_err(program_error)?;
        }

        Ok(Program {
            functions,
            constants,
            externals: HashMap::new(),
            heap,
            custom_types,
            stderr: String::new(),
        })
    }

    /// Provides the C external `symbol`.
    pub fn external(
        &mut self,
        symbol: &str,
        function: impl FnMut(&mut Heap, &[Word]) -> Result<Word, String> + 'static,
    ) -> &mut Self {
        let _ = self.externals.insert(symbol.into(), Box::new(function));
        self
    }

    pub fn heap(&mut self) -> &mut Heap {
        &mut self.heap
    }

    /// What `echo` has written to stderr so far.
    pub fn stderr(&self) -> &str {
        &self.stderr
    }

    /// Calls the function `symbol`, which takes ownership of `args`, and
    /// returns its (owned) result.
    pub fn call(&mut self, symbol: &str, args: Vec<Word>) -> Result<Word, InterpError> {
        let mut machine = Machine {
            functions: &self.functions,
            constants: &self.constants,
            externals: &mut self.externals,
            heap: &mut self.heap,
            custom_types: &self.custom_types,
            stderr: &mut self.stderr,
        };
        machine.call(symbol, args)
    }

    /// Calls `symbol`, renders its result, drops it, and checks that nothing
    /// else is left alive.
    ///
    /// A function with unboxed `Float` parameters or result is called through
    /// its `$boxed` wrapper, when it has one, so `args` and the result are
    /// words.
    pub fn run(&mut self, symbol: &str, args: Vec<Word>) -> Result<String, InterpError> {
        let boxed = super::boxed_symbol(symbol);
        let symbol = if self.functions.contains_key(boxed.as_str()) {
            boxed.as_str()
        } else {
            symbol
        };
        let result = self.call(symbol, args)?;
        let text = self.heap.render(result);
        self.heap
            .drop_value(result)
            .map_err(|error| error.in_function(&symbol.into()))?;
        let leaks = self.heap.leaks();
        if leaks.is_empty() {
            Ok(text)
        } else {
            Err(InterpError::Leaks(leaks))
        }
    }

    pub fn render(&self, word: Word) -> String {
        self.heap.render(word)
    }
}

/// A copy of `function`. The derived `Clone` recurses once per statement
/// (statements nest as deep as the function is long), so it runs on a stack
/// sized for the function.
fn clone_function(function: &Function) -> Function {
    if function.vars.len() < 1000 {
        return function.clone();
    }
    let stack_size = (1 << 20) + function.vars.len() * 8 * 1024;
    stacker::grow(stack_size, || function.clone())
}

/// Evaluates a constant into static data.
fn constant(
    heap: &mut Heap,
    definitions: &HashMap<Symbol, &ConstantValue>,
    done: &mut HashMap<Symbol, Word>,
    in_progress: &mut HashSet<Symbol>,
    symbol: &Symbol,
) -> Result<Word, String> {
    if let Some(word) = done.get(symbol) {
        return Ok(*word);
    }
    let Some(value) = definitions.get(symbol) else {
        return Err(format!("unknown constant {symbol}"));
    };
    if !in_progress.insert(symbol.clone()) {
        return Err(format!("constant {symbol} refers to itself"));
    }
    let word = constant_value(heap, definitions, done, in_progress, value)?;
    let _ = done.insert(symbol.clone(), word);
    Ok(word)
}

fn constant_value(
    heap: &mut Heap,
    definitions: &HashMap<Symbol, &ConstantValue>,
    done: &mut HashMap<Symbol, Word>,
    in_progress: &mut HashSet<Symbol>,
    value: &ConstantValue,
) -> Result<Word, String> {
    Ok(match value {
        ConstantValue::Int(n) => Word::int(*n).ok_or_else(|| format!("Int {n} out of range"))?,
        ConstantValue::BigInt(n) => {
            if nir::fixnum_value(n).is_some() {
                return Err(format!("BigInt {n} in the fixnum range"));
            }
            heap.static_int(n)
        }
        ConstantValue::Float(value) => heap.static_float(*value),
        ConstantValue::String(string) => heap.static_string(string),
        ConstantValue::Nullary { tag } => Word::nullary(*tag),
        ConstantValue::Object { tag, fields, raw } => {
            let tag = u16::try_from(*tag).map_err(|_| format!("tag {tag} out of range"))?;
            let fields = fields
                .iter()
                .enumerate()
                .map(|(index, field)| match field {
                    ConstantValue::Float(value) if nir::is_raw(*raw, index as u32) => {
                        Ok(Word(value.to_bits()))
                    }
                    _ if nir::is_raw(*raw, index as u32) => {
                        Err(format!("raw field {index} of a constant is not a Float"))
                    }
                    _ => constant_value(heap, definitions, done, in_progress, field),
                })
                .collect::<Result<_, _>>()?;
            heap.alloc_data(0, tag, Data::Fields { fields, raw: *raw })
        }
        ConstantValue::FunctionRef { symbol, arity } => heap.static_closure(symbol, *arity),
        ConstantValue::ConstantRef(symbol) => {
            constant(heap, definitions, done, in_progress, symbol)?
        }
        ConstantValue::BitArray { bytes, size } => heap.static_bits(Bits::from_bytes(bytes, *size)),
    })
}

// --- Execution --------------------------------------------------------------

struct Machine<'p, 'h> {
    functions: &'p Functions,
    constants: &'p HashMap<Symbol, Word>,
    externals: &'h mut HashMap<Symbol, External>,
    heap: &'h mut Heap,
    custom_types: &'p CustomTypes,
    stderr: &'h mut String,
}

struct Frame<'p> {
    function: &'p Function,
    env: Vec<Option<Word>>,
    /// The join points in scope, few enough for a linear search (faster than
    /// a `HashMap` in the debug builds the tests use).
    joins: Vec<(JoinId, &'p [Var], &'p Stmt)>,
    /// Where to continue, and the variable to bind, when the function this
    /// frame called returns.
    resume: Option<(Var, &'p Stmt)>,
}

impl<'p> Frame<'p> {
    fn error(&self, message: impl Into<String>) -> InterpError {
        InterpError::Malformed {
            function: self.function.symbol.clone(),
            message: message.into(),
        }
    }

    fn read(&self, var: Var) -> Result<Word, InterpError> {
        match self.env.get(var.0 as usize) {
            Some(Some(word)) => Ok(*word),
            _ => Err(self.error(format!("v{} is read before it is defined", var.0))),
        }
    }

    fn bind(&mut self, var: Var, word: Word) -> Result<(), InterpError> {
        let repr = match self.function.vars.get(var.0 as usize) {
            Some(info) => info.repr,
            None => return Err(self.error(format!("v{} is not in the variable table", var.0))),
        };
        match repr {
            Repr::Immediate if word.is_pointer() => {
                return Err(self.error(format!("immediate v{} bound to a pointer", var.0)));
            }
            Repr::Boxed if !word.is_pointer() => {
                return Err(self.error(format!("boxed v{} bound to an immediate", var.0)));
            }
            Repr::Immediate | Repr::Boxed | Repr::Any | Repr::Float => {}
        }
        match self.env.get_mut(var.0 as usize) {
            Some(slot) => *slot = Some(word),
            None => return Err(self.error(format!("v{} is out of range", var.0))),
        }
        Ok(())
    }

    fn heap<T>(&self, result: Result<T, HeapError>) -> Result<T, InterpError> {
        result.map_err(|error| error.in_function(&self.function.symbol))
    }
}

/// What a `let` expression gives: a value, or a call to make.
enum Eval<'p> {
    Value(Word),
    Call(&'p Function, Vec<Word>),
}

impl<'p> Machine<'p, '_> {
    /// The word of `var`, which must be an immediate or a live object: a
    /// freed pointer is never used, even just moved.
    fn value(&self, frame: &Frame<'p>, var: Var) -> Result<Word, InterpError> {
        let word = frame.read(var)?;
        // An unboxed `Float` is the bits of a double, not a word.
        if frame.function.repr(var) != Repr::Float {
            frame.heap(self.heap.check(word))?;
        }
        Ok(word)
    }

    fn values(&self, frame: &Frame<'p>, vars: &[Var]) -> Result<Vec<Word>, InterpError> {
        // A plain loop: `collect` into a `Result` is slow in debug builds,
        // which the tests use.
        let mut words = Vec::with_capacity(vars.len());
        for var in vars {
            words.push(self.value(frame, *var)?);
        }
        Ok(words)
    }

    fn function(&self, symbol: &str) -> Result<&'p Function, InterpError> {
        self.functions
            .get(symbol)
            .ok_or_else(|| InterpError::Malformed {
                function: symbol.into(),
                message: "unknown function".into(),
            })
    }

    fn enter(&self, function: &'p Function, args: Vec<Word>) -> Result<Frame<'p>, InterpError> {
        let mut frame = Frame {
            function,
            env: vec![None; function.vars.len()],
            joins: Vec::new(),
            resume: None,
        };
        if args.len() != function.params.len() {
            return Err(frame.error(format!(
                "called with {} arguments, it takes {}",
                args.len(),
                function.params.len()
            )));
        }
        for (param, arg) in function.params.iter().zip(args) {
            frame.bind(*param, arg)?;
        }
        Ok(frame)
    }

    fn call(&mut self, symbol: &str, args: Vec<Word>) -> Result<Word, InterpError> {
        let function = self.function(symbol)?;
        let mut frame = self.enter(function, args)?;
        let mut stack: Vec<Frame<'p>> = vec![];
        let mut stmt: &'p Stmt = &function.body;
        loop {
            match stmt {
                Stmt::Let { var, expr, body } => match self.eval_into(&frame, *var, expr)? {
                    Eval::Value(word) => {
                        frame.bind(*var, word)?;
                        stmt = body;
                    }
                    Eval::Call(callee, args) => {
                        let callee_frame = self.enter(callee, args)?;
                        let tail_call = matches!(**body, Stmt::Return(result) if result == *var);
                        if tail_call {
                            frame = callee_frame;
                        } else {
                            frame.resume = Some((*var, &**body));
                            stack.push(std::mem::replace(&mut frame, callee_frame));
                        }
                        stmt = &callee.body;
                    }
                },

                Stmt::Return(var) => {
                    let word = self.value(&frame, *var)?;
                    let Some(caller) = stack.pop() else {
                        return Ok(word);
                    };
                    frame = caller;
                    let Some((var, body)) = frame.resume.take() else {
                        return Err(frame.error("returned to a frame that made no call"));
                    };
                    frame.bind(var, word)?;
                    stmt = body;
                }

                Stmt::Switch {
                    value,
                    on,
                    cases,
                    default,
                } => {
                    let word = self.value(&frame, *value)?;
                    let key = match on {
                        // A `BIGINT` takes the default branch: case keys are
                        // fixnums.
                        SwitchOn::Int => frame.heap(self.heap.read_int(word))?.to_i64(),
                        SwitchOn::Tag => Some(match word.immediate() {
                            Some(tag) => tag,
                            None => i64::from(frame.heap(self.heap.object(word))?.tag),
                        }),
                    };
                    stmt = cases
                        .iter()
                        .find(|(case, _)| Some(*case) == key)
                        .map_or(&**default, |(_, body)| body);
                }

                Stmt::If {
                    condition,
                    then,
                    otherwise,
                } => {
                    stmt = match self.value(&frame, *condition)? {
                        Word::TRUE => then,
                        Word::FALSE => otherwise,
                        word => {
                            return Err(frame.error(format!("{:#x} is not a Bool", word.0)));
                        }
                    };
                }

                Stmt::Join {
                    id,
                    params,
                    body,
                    rest,
                } => {
                    frame.joins.retain(|(join, _, _)| join != id);
                    frame.joins.push((*id, params.as_slice(), &**body));
                    stmt = rest;
                }

                Stmt::Jump { id, args } => {
                    let words = self.values(&frame, args)?;
                    let join = frame.joins.iter().rev().find(|(join, _, _)| join == id);
                    let Some((_, params, body)) = join.copied() else {
                        return Err(frame.error(format!("jump to unknown j{}", id.0)));
                    };
                    if params.len() != words.len() {
                        return Err(frame.error(format!("jump to j{} with wrong arity", id.0)));
                    }
                    for (param, word) in params.iter().zip(words) {
                        frame.bind(*param, word)?;
                    }
                    stmt = body;
                }

                Stmt::Dup { var, body } => {
                    let word = frame.read(*var)?;
                    frame.heap(self.heap.dup(word))?;
                    stmt = body;
                }

                Stmt::Drop { var, body } => {
                    let word = frame.read(*var)?;
                    frame.heap(self.heap.drop_value(word))?;
                    stmt = body;
                }

                Stmt::Panic {
                    kind,
                    message,
                    function,
                    line,
                } => {
                    let message = match message {
                        Some(var) => {
                            let word = self.value(&frame, *var)?;
                            Some(frame.heap(self.heap.read_string(word))?.to_string())
                        }
                        None => None,
                    };
                    return Err(InterpError::Panic {
                        kind: *kind,
                        message,
                        function: function.clone(),
                        line: *line,
                    });
                }
            }
        }
    }

    /// `expr` evaluated for `var`. An unboxed `Float` variable holds the bits
    /// of the double: a literal is not a static object, and a field read
    /// reads the double of the boxed `Float` in the field (a raw field holds
    /// the bits already).
    fn eval_into(
        &mut self,
        frame: &Frame<'p>,
        var: Var,
        expr: &'p Expr,
    ) -> Result<Eval<'p>, InterpError> {
        if frame.function.repr(var) != Repr::Float {
            return self.eval(frame, expr);
        }
        match expr {
            Expr::Float(value) => Ok(Eval::Value(Word(value.to_bits()))),
            Expr::Field { index, layout, .. } if !layout.is_raw(*index) => {
                match self.eval(frame, expr)? {
                    Eval::Value(word) => {
                        let value = frame.heap(self.heap.read_float(word))?;
                        Ok(Eval::Value(Word(value.to_bits())))
                    }
                    call @ Eval::Call(..) => Ok(call),
                }
            }
            _ => self.eval(frame, expr),
        }
    }

    fn eval(&mut self, frame: &Frame<'p>, expr: &'p Expr) -> Result<Eval<'p>, InterpError> {
        let word = match expr {
            Expr::Var(var) => self.value(frame, *var)?,
            Expr::Int(n) => Word::int(*n).ok_or_else(|| frame.error("Int literal out of range"))?,
            Expr::BigInt(n) => {
                if nir::fixnum_value(n).is_some() {
                    return Err(frame.error("BigInt literal in the fixnum range"));
                }
                self.heap.static_int(n)
            }
            Expr::Float(value) => self.heap.static_float(*value),
            Expr::String(string) => self.heap.static_string(string),
            Expr::Nullary { tag } => Word::nullary(*tag),
            Expr::Constant(symbol) => match self.constants.get(symbol) {
                Some(word) => *word,
                None => return Err(frame.error(format!("unknown constant {symbol}"))),
            },
            Expr::FunctionRef { symbol, arity } => self.heap.static_closure(symbol, *arity),

            Expr::Call { symbol, args } => {
                return Ok(Eval::Call(
                    self.function(symbol)?,
                    self.values(frame, args)?,
                ));
            }

            Expr::CallClosure { closure, args } => {
                let closure = self.value(frame, *closure)?;
                let mut args = self.values(frame, args)?;
                let code = match &frame.heap(self.heap.object(closure))?.data {
                    Data::Closure { code, .. } => code.clone(),
                    _ => return Err(frame.error("call_closure on a value that is not a closure")),
                };
                return match code {
                    Code::Anonymous(symbol) => {
                        args.insert(0, closure);
                        Ok(Eval::Call(self.function(&symbol)?, args))
                    }
                    Code::Function { symbol, .. } => {
                        frame.heap(self.heap.drop_value(closure))?;
                        Ok(Eval::Call(self.function(&symbol)?, args))
                    }
                };
            }

            Expr::CallExternal { symbol, args } => {
                let args = self.values(frame, args)?;
                for arg in &args {
                    frame.heap(self.heap.check(*arg))?;
                }
                let Some(external) = self.externals.get_mut(symbol) else {
                    return Err(frame.error(format!("external {symbol} is not provided")));
                };
                external(&mut *self.heap, &args).map_err(|message| InterpError::External {
                    symbol: symbol.clone(),
                    message,
                })?
            }

            Expr::Prim { op, args } => {
                let args = self.values(frame, args)?;
                frame.heap(self.prim(*op, &args))?
            }

            Expr::Construct { tag, fields, raw } => {
                let tag = u16::try_from(*tag).map_err(|_| frame.error("tag out of range"))?;
                let fields = self.values(frame, fields)?;
                self.heap.construct_raw(tag, fields, *raw)
            }

            Expr::Reset {
                object,
                kept,
                unique,
            } => {
                let word = self.value(frame, *object)?;
                let kept: Vec<(u32, Word)> = kept
                    .iter()
                    .map(|(index, var)| Ok((*index, self.value(frame, *var)?)))
                    .collect::<Result<_, InterpError>>()?;
                if *unique {
                    // `unique` proved it: check the proof.
                    frame.heap(self.heap.check_unique(word))?;
                }
                frame.heap(self.heap.reset(word, &kept))?
            }

            Expr::Reuse {
                token,
                tag,
                fields,
                raw,
            } => {
                let tag = u16::try_from(*tag).map_err(|_| frame.error("tag out of range"))?;
                let token = self.value(frame, *token)?;
                let fields = self.values(frame, fields)?;
                frame.heap(self.heap.reuse(token, tag, fields, *raw))?
            }

            Expr::MakeClosure { code, captures } => {
                let captures = self.values(frame, captures)?;
                let code = Code::Anonymous(code.clone());
                self.heap.alloc_data(1, 0, Data::Closure { code, captures })
            }

            Expr::Field {
                object,
                index,
                layout,
            } => {
                let word = self.value(frame, *object)?;
                let object = frame.heap(self.heap.object(word))?;
                let words = match (&object.data, layout) {
                    // Lowering does not know the field count of a record
                    // whose variant is not known and uses a lower bound (it
                    // does not change a field's offset). Whether the field is
                    // raw is always known.
                    (
                        Data::Fields { fields, raw },
                        ObjectLayout::Fields {
                            count,
                            raw: layout_raw,
                        },
                    ) if fields.len() >= *count as usize
                        && nir::is_raw(*raw, *index) == nir::is_raw(*layout_raw, *index) =>
                    {
                        fields
                    }
                    (
                        Data::Closure {
                            captures: fields, ..
                        },
                        ObjectLayout::Closure(count),
                    ) if fields.len() == *count as usize => fields,
                    _ => {
                        return Err(frame.error(format!(
                            "field {index} with layout {layout:?} of {}",
                            self.heap.render(word)
                        )));
                    }
                };
                match words.get(*index as usize) {
                    Some(word) => *word,
                    None => return Err(frame.error(format!("field {index} out of range"))),
                }
            }

            Expr::Inspect { value, type_ } => {
                let word = self.value(frame, *value)?;
                let text = inspect(self.heap, self.custom_types, word, type_);
                let text = frame.heap(text)?;
                self.heap.string(&text)
            }
            Expr::BitArray(op) => self.bit_array_op(frame, op)?,
        };
        Ok(Eval::Value(word))
    }

    fn bit_array_op(&mut self, frame: &Frame<'p>, op: &BitArrayOp) -> Result<Word, InterpError> {
        let int = |this: &Self, var: Var| -> Result<BigInt, InterpError> {
            let word = this.value(frame, var)?;
            frame.heap(this.heap.read_int(word))
        };
        // A size or offset: negative ones count as 0. A size beyond the
        // fixnum range panics, like `gleam_rt_int_size` (Erlang raises).
        let size = |this: &Self, var: Var| -> Result<u64, InterpError> {
            let n = int(this, var)?;
            if n.sign() == num_bigint::Sign::Minus {
                return Ok(0);
            }
            match nir::fixnum_value(&n) {
                Some(n) => Ok(n as u64),
                None => Err(InterpError::Panic {
                    kind: PanicKind::Panic,
                    message: Some(SIZE_TOO_LARGE.into()),
                    function: frame.function.symbol.clone(),
                    line: frame.function.line,
                }),
            }
        };
        let bits = |this: &Self, var: Var| -> Result<Bits, InterpError> {
            let word = this.value(frame, var)?;
            frame.heap(this.heap.read_bits(word))
        };
        // Checks that `size` bits at `offset` are within `bits`.
        let in_range = |bits: &Bits, offset: u64, size: u64| -> Result<(), InterpError> {
            if offset
                .checked_add(size)
                .is_some_and(|end| end <= bits.len())
            {
                Ok(())
            } else {
                Err(frame.error(format!(
                    "read of {size} bits at {offset} of a bit array of {} bits",
                    bits.len()
                )))
            }
        };
        Ok(match op {
            BitArrayOp::Build(segments) => {
                let mut built = Bits::new();
                for segment in segments {
                    match segment {
                        Segment::Literal { bytes, size } => built.push_slice(bytes, 0, *size),
                        Segment::Int {
                            value,
                            size: segment_size,
                            endianness,
                        } => {
                            let value = int(self, *value)?;
                            built.push_int(&value, size(self, *segment_size)?, *endianness);
                        }
                        Segment::Float {
                            value,
                            size: segment_size,
                            endianness,
                        } => {
                            let value = f64::from_bits(self.value(frame, *value)?.0);
                            let segment_size = size(self, *segment_size)?;
                            if !built.push_float(value, segment_size, *endianness) {
                                return Err(
                                    frame.error(format!("float segment of {segment_size} bits"))
                                );
                            }
                        }
                        Segment::Bits {
                            value,
                            size: segment_size,
                        } => {
                            let value = bits(self, *value)?;
                            let segment_size = match segment_size {
                                Some(var) => size(self, *var)?,
                                None => value.len(),
                            };
                            in_range(&value, 0, segment_size)?;
                            built.push_slice(value.bytes(), 0, segment_size);
                        }
                        Segment::String {
                            value,
                            encoding,
                            endianness,
                        } => {
                            let word = self.value(frame, *value)?;
                            let string = frame.heap(self.heap.read_string(word))?.clone();
                            built.push_string(&string, *encoding, *endianness);
                        }
                        Segment::Codepoint {
                            value,
                            encoding,
                            endianness,
                        } => {
                            let codepoint = int(self, *value)?;
                            let codepoint = codepoint
                                .to_u32()
                                .ok_or_else(|| frame.error("codepoint out of range"))?;
                            built.push_codepoint(codepoint, *encoding, *endianness);
                        }
                    }
                }
                if op.is_static() {
                    self.heap.static_bits(built)
                } else {
                    self.heap.new_bits(built)
                }
            }
            BitArrayOp::Length { bits: var } => {
                let length = bits(self, *var)?.len();
                Word::int(length as i64).ok_or_else(|| frame.error("length out of range"))?
            }
            BitArrayOp::ReadInt {
                bits: var,
                offset,
                size: read_size,
                endianness,
                signed,
            } => {
                let value = bits(self, *var)?;
                let (offset, read_size) = (size(self, *offset)?, size(self, *read_size)?);
                in_range(&value, offset, read_size)?;
                let int = value.read_int(offset, read_size, *endianness, *signed);
                self.heap.int(&int)
            }
            BitArrayOp::ReadFloat {
                bits: var,
                offset,
                size: read_size,
                endianness,
            } => {
                let value = bits(self, *var)?;
                let (offset, read_size) = (size(self, *offset)?, size(self, *read_size)?);
                in_range(&value, offset, read_size)?;
                match value.read_float(offset, read_size, *endianness) {
                    Some(float) if float.is_finite() => Word(float.to_bits()),
                    _ => return Err(frame.error("bits_read_float of a non finite float")),
                }
            }
            BitArrayOp::IsFiniteFloat {
                bits: var,
                offset,
                size: read_size,
                endianness,
            } => {
                let value = bits(self, *var)?;
                let (offset, read_size) = (size(self, *offset)?, size(self, *read_size)?);
                in_range(&value, offset, read_size)?;
                let finite = value
                    .read_float(offset, read_size, *endianness)
                    .is_some_and(f64::is_finite);
                Word::bool(finite)
            }
            BitArrayOp::Slice {
                bits: var,
                offset,
                size: slice_size,
            } => {
                let word = self.value(frame, *var)?;
                let length = frame.heap(self.heap.read_bits(word))?.len();
                let offset = size(self, *offset)?;
                let slice_size = match slice_size {
                    Some(var) => size(self, *var)?,
                    None => length.saturating_sub(offset),
                };
                frame.heap(self.heap.slice_bits(word, offset, slice_size))?
            }
            BitArrayOp::Matches {
                bits: var,
                offset,
                expected,
                size: match_size,
            } => {
                let value = bits(self, *var)?;
                let offset = size(self, *offset)?;
                in_range(&value, offset, *match_size)?;
                Word::bool(value.matches(offset, expected, *match_size))
            }
            BitArrayOp::CodepointLength {
                bits: var,
                offset,
                encoding,
                endianness,
            } => {
                let value = bits(self, *var)?;
                let offset = size(self, *offset)?;
                in_range(&value, offset, 0)?;
                let length = value
                    .read_codepoint(offset, *encoding, *endianness)
                    .map_or(0, |(_, length)| length);
                Word::int(length as i64).expect("a codepoint length is a fixnum")
            }
            BitArrayOp::ReadCodepoint {
                bits: var,
                offset,
                encoding,
                endianness,
            } => {
                let value = bits(self, *var)?;
                let offset = size(self, *offset)?;
                in_range(&value, offset, 0)?;
                match value.read_codepoint(offset, *encoding, *endianness) {
                    Some((codepoint, _)) => {
                        Word::int(i64::from(codepoint)).expect("a codepoint is a fixnum")
                    }
                    None => return Err(frame.error("bits_read_codepoint of an invalid codepoint")),
                }
            }
        })
    }

    /// The result of a primitive operation.
    fn prim(&mut self, op: PrimOp, args: &[Word]) -> Result<Word, HeapError> {
        let heap = &mut *self.heap;
        let arg = |i: usize| match args.get(i) {
            Some(word) => Ok(*word),
            None => malformed(format!("{} without argument {i}", op.name())),
        };
        let bool_result = |b: bool| Ok(Word::bool(b));
        // An unboxed `Float` operand: the bits of a double.
        let float = |i: usize| arg(i).map(|word| f64::from_bits(word.0));
        match op {
            PrimOp::IntAdd
            | PrimOp::IntSub
            | PrimOp::IntMul
            | PrimOp::IntDiv
            | PrimOp::IntRem
            | PrimOp::IntNegate => {
                let a = heap.read_int(arg(0)?)?;
                let b = match op {
                    PrimOp::IntNegate => BigInt::ZERO,
                    _ => heap.read_int(arg(1)?)?,
                };
                Ok(heap.int(&int_op(op, a, b)))
            }
            PrimOp::IntLt | PrimOp::IntLtEq | PrimOp::IntGt | PrimOp::IntGtEq | PrimOp::IntEq => {
                let (a, b) = (arg(0)?, arg(1)?);
                let ordering = match (a.immediate(), b.immediate()) {
                    (Some(a), Some(b)) => a.cmp(&b),
                    _ => heap.read_int(a)?.cmp(&heap.read_int(b)?),
                };
                bool_result(match op {
                    PrimOp::IntLt => ordering.is_lt(),
                    PrimOp::IntLtEq => ordering.is_le(),
                    PrimOp::IntGt => ordering.is_gt(),
                    PrimOp::IntGtEq => ordering.is_ge(),
                    _ => ordering.is_eq(),
                })
            }
            PrimOp::FloatAdd
            | PrimOp::FloatSub
            | PrimOp::FloatMul
            | PrimOp::FloatDiv
            | PrimOp::FloatNegate => {
                let a = float(0)?;
                let value = match op {
                    PrimOp::FloatNegate => -a,
                    _ => {
                        let b = float(1)?;
                        match op {
                            PrimOp::FloatAdd => a + b,
                            PrimOp::FloatSub => a - b,
                            PrimOp::FloatMul => a * b,
                            _ if b == 0.0 => 0.0,
                            _ => a / b,
                        }
                    }
                };
                Ok(Word(value.to_bits()))
            }
            PrimOp::FloatLt | PrimOp::FloatLtEq | PrimOp::FloatGt | PrimOp::FloatGtEq => {
                let a = float(0)?;
                let b = float(1)?;
                bool_result(match op {
                    PrimOp::FloatLt => a < b,
                    PrimOp::FloatLtEq => a <= b,
                    PrimOp::FloatGt => a > b,
                    _ => a >= b,
                })
            }
            PrimOp::BoolNot => match arg(0)? {
                Word::TRUE => bool_result(false),
                Word::FALSE => bool_result(true),
                word => malformed(format!("bool_not of {:#x}", word.0)),
            },
            PrimOp::EqImmediate => {
                let (a, b) = (arg(0)?, arg(1)?);
                if a.is_pointer() || b.is_pointer() {
                    return malformed("eq_immediate of a pointer");
                }
                bool_result(a == b)
            }
            PrimOp::EqFloat => bool_result(float(0)? == float(1)?),
            PrimOp::FloatBox => Ok(heap.float(float(0)?)),
            PrimOp::FloatUnbox => Ok(Word(heap.read_float(arg(0)?)?.to_bits())),
            PrimOp::EqString => {
                bool_result(heap.read_string(arg(0)?)? == heap.read_string(arg(1)?)?)
            }
            PrimOp::Eq => bool_result(heap.equal(arg(0)?, arg(1)?)?),
            PrimOp::StringConcat => {
                // Through a `String`: copying an `EcoString` on write is
                // slow in debug builds.
                let (left, right) = (heap.read_string(arg(0)?)?, heap.read_string(arg(1)?)?);
                let mut string = String::with_capacity(left.len() + right.len());
                string.push_str(left);
                string.push_str(right);
                let string = EcoString::from(string);
                Ok(heap.alloc_data(1, 0, Data::String(string)))
            }
            PrimOp::StringStartsWith => {
                let string = heap.read_string(arg(0)?)?;
                bool_result(string.starts_with(heap.read_string(arg(1)?)?.as_str()))
            }
            PrimOp::StringDropPrefix => {
                let string = heap.read_string(arg(0)?)?;
                let prefix = heap.read_string(arg(1)?)?;
                let Some(rest) = string.strip_prefix(prefix.as_str()) else {
                    return malformed(format!(
                        "string_drop_prefix: {string:?} does not start with {prefix:?}"
                    ));
                };
                let rest = rest.into();
                Ok(heap.alloc_data(1, 0, Data::String(rest)))
            }
            PrimOp::Echo => {
                let header = heap.read_string(arg(0)?)?;
                let text = heap.read_string(arg(1)?)?;
                self.stderr.push_str(&format!("{header}\n{text}\n"));
                Ok(Word::NIL)
            }
        }
    }
}

/// The message of the panic when a bit array segment's size is beyond the
/// fixnum range (`gleam_rt_int_size`).
pub const SIZE_TOO_LARGE: &str = "Bit array segment size is too large";

/// An `Int` operation, with Erlang's semantics: truncating division, and 0
/// when dividing by zero. `b` is ignored for `IntNegate`.
pub fn int_op(op: PrimOp, a: BigInt, b: BigInt) -> BigInt {
    match op {
        PrimOp::IntAdd => a + b,
        PrimOp::IntSub => a - b,
        PrimOp::IntMul => a * b,
        PrimOp::IntNegate => -a,
        PrimOp::IntDiv | PrimOp::IntRem if b.is_zero() => BigInt::ZERO,
        PrimOp::IntDiv => a / b,
        PrimOp::IntRem => a % b,
        _ => unreachable!("{} is not an Int operation", op.name()),
    }
}
