//! `Inspect` in the interpreter: the same output as `gleam_rt_inspect` in
//! the C runtime (see "Type descriptors" in the design document).

use super::{Data, Heap, HeapError, Word};
use crate::native::bits::Bits;
use crate::native::nir::{self, CustomTypeDesc, Symbol, TypeDesc};
use std::collections::HashMap;
use std::fmt::Write;
use std::rc::Rc;

/// The custom type descriptors of a program, by symbol.
pub type CustomTypes = HashMap<Symbol, CustomTypeDesc>;

const UNKNOWN: TypeDesc = TypeDesc::Unknown;

/// The arguments of the custom type whose fields are being printed: a field's
/// [`TypeDesc::Param`] `n` is `args[n]`, itself relative to `outer`.
struct Env<'a> {
    args: &'a [TypeDesc],
    outer: EnvRef<'a>,
}

type EnvRef<'a> = Option<Rc<Env<'a>>>;

/// `word` (of type `desc`) in Gleam syntax.
pub fn inspect(
    heap: &Heap,
    types: &CustomTypes,
    word: Word,
    desc: &TypeDesc,
) -> Result<String, HeapError> {
    let mut inspector = Inspector {
        heap,
        types,
        out: String::new(),
    };
    inspector.value(word, desc, None)?;
    Ok(inspector.out)
}

struct Inspector<'a> {
    heap: &'a Heap,
    types: &'a CustomTypes,
    out: String,
}

impl<'a> Inspector<'a> {
    fn value(&mut self, word: Word, desc: &'a TypeDesc, env: EnvRef<'a>) -> Result<(), HeapError> {
        let (desc, env) = resolve(desc, env);
        let heap = self.heap;
        let data = if word.is_pointer() {
            Some(&heap.object(word)?.data)
        } else {
            None
        };
        match (desc, data) {
            (TypeDesc::Int | TypeDesc::UtfCodepoint, None) => {
                let _ = write!(self.out, "{}", (word.0 as i64) >> 1);
            }
            (TypeDesc::Float, Some(Data::Float(x))) => self.out.push_str(&format_float(*x)),
            (TypeDesc::String, Some(Data::String(string))) => self.string(string),
            (TypeDesc::Bool, None) if word == Word::TRUE => self.out.push_str("True"),
            (TypeDesc::Bool, None) if word == Word::FALSE => self.out.push_str("False"),
            (TypeDesc::Nil, None) if word == Word::NIL => self.out.push_str("Nil"),
            (TypeDesc::List(element), _) if self.is_list(word)? => {
                self.list(word, element, &env)?;
            }
            (TypeDesc::Result(ok, error), Some(Data::Fields { fields, raw: 0 }))
                if fields.len() == 1 =>
            {
                let (name, desc) = match heap.object(word)?.tag {
                    0 => ("Ok", ok),
                    _ => ("Error", error),
                };
                self.out.push_str(name);
                self.fields(fields, 0, &[desc], &env)?;
            }
            (TypeDesc::Tuple(elements), None) if elements.is_empty() => {
                self.out.push_str("#()");
            }
            (TypeDesc::Tuple(elements), Some(Data::Fields { fields, raw: 0 }))
                if fields.len() == elements.len() =>
            {
                self.out.push('#');
                let descs: Vec<_> = elements.iter().collect();
                self.fields(fields, 0, &descs, &env)?;
            }
            (TypeDesc::Fn { arity }, Some(Data::Closure { .. })) => self.function(Some(*arity)),
            (TypeDesc::Custom { symbol, args }, _) if self.custom(word, symbol, args, &env)? => {}
            _ => self.untyped(word)?,
        }
        Ok(())
    }

    /// A value of a custom type; false if the type or constructor is not
    /// known.
    fn custom(
        &mut self,
        word: Word,
        symbol: &Symbol,
        args: &'a [TypeDesc],
        env: &EnvRef<'a>,
    ) -> Result<bool, HeapError> {
        let types = self.types;
        let heap = self.heap;
        let Some(custom_type) = types.get(symbol) else {
            return Ok(false);
        };
        let (tag, fields) = match word.immediate() {
            Some(tag) => (tag, None),
            None => {
                let object = heap.object(word)?;
                match &object.data {
                    Data::Fields { fields, raw } => (i64::from(object.tag), Some((fields, *raw))),
                    _ => return Ok(false),
                }
            }
        };
        let Some(constructor) = usize::try_from(tag)
            .ok()
            .and_then(|tag| custom_type.constructors.get(tag))
        else {
            return Ok(false);
        };
        match fields {
            None if constructor.fields.is_empty() => self.out.push_str(&constructor.name),
            Some((fields, raw)) if fields.len() == constructor.fields.len() => {
                self.out.push_str(&constructor.name);
                let env = Some(Rc::new(Env {
                    args,
                    outer: env.clone(),
                }));
                let descs: Vec<_> = constructor.fields.iter().collect();
                self.fields(fields, raw, &descs, &env)?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// `(a, b)`. The fields whose bit is set in `raw` are doubles.
    fn fields(
        &mut self,
        fields: &[Word],
        raw: u64,
        descs: &[&'a TypeDesc],
        env: &EnvRef<'a>,
    ) -> Result<(), HeapError> {
        self.out.push('(');
        for (i, field) in fields.iter().enumerate() {
            if i > 0 {
                self.out.push_str(", ");
            }
            if nir::is_raw(raw, i as u32) {
                self.out.push_str(&format_float(f64::from_bits(field.0)));
                continue;
            }
            let desc = descs.get(i).copied().unwrap_or(&UNKNOWN);
            self.value(*field, desc, env.clone())?;
        }
        self.out.push(')');
        Ok(())
    }

    /// Whether `word` is a list: `[]`, or cells with tag 1 and 2 fields
    /// ending with `[]`.
    fn is_list(&self, mut word: Word) -> Result<bool, HeapError> {
        loop {
            if word == Word::nullary(0) {
                return Ok(true);
            }
            match self.list_cell(word)? {
                Some((_, tail)) => word = tail,
                None => return Ok(false),
            }
        }
    }

    fn list_cell(&self, word: Word) -> Result<Option<(Word, Word)>, HeapError> {
        if !word.is_pointer() {
            return Ok(None);
        }
        let object = self.heap.object(word)?;
        Ok(match &object.data {
            Data::Fields { fields, raw: 0 } if object.tag == 1 => match fields.as_slice() {
                [head, tail] => Some((*head, *tail)),
                _ => None,
            },
            _ => None,
        })
    }

    /// A list, `[1, 2]`, or `charlist.from_string("ab")` when every element
    /// is an Int (or unknown immediate) in 32..=126, like on Erlang.
    fn list(
        &mut self,
        list: Word,
        element: &'a TypeDesc,
        env: &EnvRef<'a>,
    ) -> Result<(), HeapError> {
        let mut elements = vec![];
        let mut word = list;
        while let Some((head, tail)) = self.list_cell(word)? {
            elements.push(head);
            word = tail;
        }
        let (resolved, _) = resolve(element, env.clone());
        let could_be_char = matches!(
            resolved,
            TypeDesc::Int | TypeDesc::UtfCodepoint | TypeDesc::Unknown
        );
        let printable = |word: &Word| word.immediate().is_some_and(|n| (32..=126).contains(&n));
        if could_be_char && !elements.is_empty() && elements.iter().all(printable) {
            self.out.push_str("charlist.from_string(\"");
            for word in elements {
                let n = word.immediate().unwrap_or_default();
                self.out.push(char::from(n as u8));
            }
            self.out.push_str("\")");
            return Ok(());
        }
        self.out.push('[');
        for (i, head) in elements.into_iter().enumerate() {
            if i > 0 {
                self.out.push_str(", ");
            }
            self.value(head, element, env.clone())?;
        }
        self.out.push(']');
        Ok(())
    }

    /// `//fn(a, b) { ... }`, or `//fn(...) { ... }` when the arity is not
    /// known.
    fn function(&mut self, arity: Option<u32>) {
        self.out.push_str("//fn(");
        match arity {
            Some(arity) => {
                for i in 0..arity {
                    if i > 0 {
                        self.out.push_str(", ");
                    }
                    self.out.push(char::from(b'a' + (i % 26) as u8));
                }
            }
            None => self.out.push_str("..."),
        }
        self.out.push_str(") { ... }");
    }

    /// A value whose type is not known: immediates are Ints, `FIELDS`
    /// objects tuples or lists when they look like one.
    fn untyped(&mut self, word: Word) -> Result<(), HeapError> {
        if let Some(n) = word.immediate() {
            let _ = write!(self.out, "{n}");
            return Ok(());
        }
        let heap = self.heap;
        let object = heap.object(word)?;
        match &object.data {
            Data::Float(x) => self.out.push_str(&format_float(*x)),
            Data::String(string) => self.string(string),
            Data::Int(n) => {
                let _ = write!(self.out, "{n}");
            }
            Data::Bits(_) => {
                let bits = heap.read_bits(word)?;
                self.bit_array(&bits);
            }
            // A closure does not record its arity.
            Data::Closure { .. } => self.function(None),
            Data::Fields { .. } if self.is_list(word)? => self.list(word, &UNKNOWN, &None)?,
            Data::Fields { fields, raw } if object.tag == 0 => {
                self.out.push('#');
                self.fields(fields, *raw, &[], &None)?;
            }
            Data::Fields { fields, raw } => {
                let _ = write!(self.out, "//native(#{}", object.tag);
                self.fields(fields, *raw, &[], &None)?;
                self.out.push(')');
            }
        }
        Ok(())
    }

    /// A bit array: a quoted string when it is whole bytes of valid UTF-8,
    /// like Erlang's `echo`, otherwise `<<1, 2, 3:size(2)>>`.
    fn bit_array(&mut self, bits: &Bits) {
        let whole = (bits.len() / 8) as usize;
        let trailing = (bits.len() % 8) as u32;
        let bytes = bits.bytes();
        if trailing == 0
            && let Ok(string) = std::str::from_utf8(bytes.get(..whole).unwrap_or_default())
        {
            self.string(string);
            return;
        }
        self.out.push_str("<<");
        for (i, byte) in bytes.iter().take(whole).enumerate() {
            if i > 0 {
                self.out.push_str(", ");
            }
            let _ = write!(self.out, "{byte}");
        }
        if trailing != 0 {
            if whole > 0 {
                self.out.push_str(", ");
            }
            let last = bytes.get(whole).copied().unwrap_or(0);
            let _ = write!(self.out, "{}:size({trailing})", last >> (8 - trailing));
        }
        self.out.push_str(">>");
    }

    /// A quoted string with Erlang's `echo` escapes.
    fn string(&mut self, string: &str) {
        self.out.push('"');
        for c in string.chars() {
            match c {
                '"' => self.out.push_str("\\\""),
                '\\' => self.out.push_str("\\\\"),
                '\r' => self.out.push_str("\\r"),
                '\n' => self.out.push_str("\\n"),
                '\t' => self.out.push_str("\\t"),
                '\u{c}' => self.out.push_str("\\f"),
                '\0'..='\u{1f}' | '\u{7f}'..='\u{9f}' => {
                    let _ = write!(self.out, "\\u{{{:04X}}}", c as u32);
                }
                c => self.out.push(c),
            }
        }
        self.out.push('"');
    }
}

/// `desc` with type parameters replaced by their arguments.
fn resolve<'a>(mut desc: &'a TypeDesc, mut env: EnvRef<'a>) -> (&'a TypeDesc, EnvRef<'a>) {
    while let TypeDesc::Param(n) = desc {
        let Some(arg) = env.as_ref().and_then(|env| env.args.get(*n as usize)) else {
            return (&UNKNOWN, None);
        };
        desc = arg;
        env = env.and_then(|env| env.outer.clone());
    }
    (desc, env)
}

/// A `Float` like Erlang's `float_to_list(X, [short])`: the shortest digits
/// that read back as `x`, in decimal notation (`0.001`, `123.0`) when that is
/// no longer than the scientific notation (`1.0e-4`, `1.0e3`) and the
/// magnitude is below 2^53, else scientific.
pub fn format_float(x: f64) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    let sign = if x.is_sign_negative() { "-" } else { "" };
    if x == 0.0 {
        return format!("{sign}0.0");
    }
    // The shortest correctly rounded digits that read back as `x`, like the
    // C runtime. (`{:e}` alone picks a different digit for some ties, where
    // Erlang picks the even one.)
    let scientific = (0..=17)
        .map(|precision| format!("{:.precision$e}", x.abs()))
        .find(|text| text.parse::<f64>() == Ok(x.abs()))
        .expect("17 digits read back");
    let (mantissa, exponent) = scientific
        .split_once('e')
        .expect("exponent in scientific notation");
    let exponent: i64 = exponent.parse().expect("exponent");
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let digits = match digits.trim_end_matches('0') {
        "" => "0",
        digits => digits,
    };
    let decimal_allowed = x.abs() < 2f64.powi(53);
    format!(
        "{sign}{}",
        float_notation(digits, exponent, decimal_allowed)
    )
}

/// The digits `d1 d2 ...` of `d1.d2... * 10^exponent`, in the shorter of
/// decimal and scientific notation (decimal when equally long, and only if
/// `decimal_allowed`).
fn float_notation(digits: &str, exponent: i64, decimal_allowed: bool) -> String {
    let length = digits.len() as i64;
    let decimal = if exponent >= 0 {
        let integer = (exponent + 1) as usize;
        if length <= exponent + 1 {
            format!("{digits}{}.0", "0".repeat(integer - digits.len()))
        } else {
            format!("{}.{}", &digits[..integer], &digits[integer..])
        }
    } else {
        format!("0.{}{digits}", "0".repeat((-exponent - 1) as usize))
    };
    let fraction = if digits.len() > 1 { &digits[1..] } else { "0" };
    let scientific = format!("{}.{fraction}e{exponent}", &digits[..1]);
    if decimal_allowed && decimal.len() <= scientific.len() {
        decimal
    } else {
        scientific
    }
}
