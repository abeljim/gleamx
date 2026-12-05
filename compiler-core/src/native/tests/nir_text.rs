//! A parser for the NIR printer's output, so tests can write NIR as text.
//! `parse(&module.to_string()) == module` for modules whose variables all
//! appear in the code and whose functions are on line 1.

use crate::native::bits::Bits;
use crate::native::nir::{
    BitArrayOp, Constant, ConstantValue, ConstructorDesc, CustomTypeDesc, Encoding, Endianness,
    Expr, External, Function, JoinId, Linkage, Module, ObjectLayout, PanicKind, PrimOp, Repr,
    Segment, Stmt, SwitchOn, TypeDesc, Var, VarInfo,
};
use ecow::EcoString;
use num_bigint::BigInt;

const PRIM_OPS: [PrimOp; 31] = [
    PrimOp::IntAdd,
    PrimOp::IntSub,
    PrimOp::IntMul,
    PrimOp::IntDiv,
    PrimOp::IntRem,
    PrimOp::IntNegate,
    PrimOp::IntLt,
    PrimOp::IntLtEq,
    PrimOp::IntGt,
    PrimOp::IntGtEq,
    PrimOp::IntEq,
    PrimOp::FloatAdd,
    PrimOp::FloatSub,
    PrimOp::FloatMul,
    PrimOp::FloatDiv,
    PrimOp::FloatNegate,
    PrimOp::FloatLt,
    PrimOp::FloatLtEq,
    PrimOp::FloatGt,
    PrimOp::FloatGtEq,
    PrimOp::BoolNot,
    PrimOp::EqImmediate,
    PrimOp::EqFloat,
    PrimOp::FloatBox,
    PrimOp::FloatUnbox,
    PrimOp::EqString,
    PrimOp::Eq,
    PrimOp::StringConcat,
    PrimOp::StringStartsWith,
    PrimOp::StringDropPrefix,
    PrimOp::Echo,
];

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Word(String),
    Var(u32, Option<EcoString>, Repr),
    Number(String),
    String(EcoString),
    Punct(&'static str),
}

fn tokenize(text: &str) -> Vec<Token> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = vec![];
    let mut i = 0;
    let word_char = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$';
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '"' {
            let mut string = String::new();
            i += 1;
            while chars[i] != '"' {
                if chars[i] == '\\' {
                    i += 1;
                    string.push(match chars[i] {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        '0' => '\0',
                        other => other,
                    });
                } else {
                    string.push(chars[i]);
                }
                i += 1;
            }
            i += 1;
            tokens.push(Token::String(string.into()));
        } else if c == '-' && chars.get(i + 1) == Some(&'>') {
            tokens.push(Token::Punct("->"));
            i += 2;
        } else if c == '<' && chars.get(i + 1) == Some(&'<') {
            tokens.push(Token::Punct("<<"));
            i += 2;
        } else if c == '>' && chars.get(i + 1) == Some(&'>') {
            tokens.push(Token::Punct(">>"));
            i += 2;
        } else if c.is_ascii_digit() || (c == '-' && chars[i + 1].is_ascii_alphanumeric()) {
            let start = i;
            i += 1;
            while i < chars.len()
                && (chars[i].is_ascii_alphanumeric()
                    || (chars[i] == '.' && chars[i + 1].is_ascii_digit())
                    || ((chars[i] == '-' || chars[i] == '+') && chars[i - 1] == 'e'))
            {
                i += 1;
            }
            tokens.push(Token::Number(chars[start..i].iter().collect()));
        } else if word_char(c) {
            let start = i;
            while i < chars.len() && word_char(chars[i]) {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let is_var = word.len() > 1
                && word.starts_with('v')
                && word[1..].chars().all(|c| c.is_ascii_digit());
            if !is_var {
                tokens.push(Token::Word(word));
                continue;
            }
            let index = word[1..].parse().expect("variable index");
            let mut name = None;
            if chars.get(i) == Some(&':') {
                let start = i + 1;
                i += 1;
                while i < chars.len() && word_char(chars[i]) {
                    i += 1;
                }
                name = Some(chars[start..i].iter().collect::<String>().into());
            }
            let repr = match chars.get(i) {
                Some('!') => Repr::Immediate,
                Some('*') => Repr::Boxed,
                Some('%') => Repr::Float,
                _ => Repr::Any,
            };
            if repr != Repr::Any {
                i += 1;
            }
            tokens.push(Token::Var(index, name, repr));
        } else {
            let punct = match c {
                '(' => "(",
                ')' => ")",
                '[' => "[",
                ']' => "]",
                '{' => "{",
                '}' => "}",
                ',' => ",",
                '=' => "=",
                '/' => "/",
                '.' => ".",
                '#' => "#",
                '@' => "@",
                '&' => "&",
                '|' => "|",
                ':' => ":",
                _ => panic!("unexpected character {c:?}"),
            };
            tokens.push(Token::Punct(punct));
            i += 1;
        }
    }
    tokens
}

pub fn parse(text: &str) -> Module {
    let mut parser = Parser {
        tokens: tokenize(text),
        position: 0,
        vars: vec![],
    };
    parser.module()
}

struct Parser {
    tokens: Vec<Token>,
    position: usize,
    /// The variables of the function being parsed.
    vars: Vec<Option<VarInfo>>,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.position)
    }

    fn next(&mut self) -> Token {
        let token = self.tokens.get(self.position).cloned();
        self.position += 1;
        token.unwrap_or_else(|| panic!("unexpected end of input"))
    }

    fn fail(&self, expected: &str) -> ! {
        let context: Vec<_> = self.tokens[self.position.saturating_sub(3)..]
            .iter()
            .take(8)
            .collect();
        panic!(
            "expected {expected} at token {}: {context:?}",
            self.position
        )
    }

    fn at_word(&self, word: &str) -> bool {
        matches!(self.peek(), Some(Token::Word(w)) if w == word)
    }

    fn at_punct(&self, punct: &str) -> bool {
        matches!(self.peek(), Some(Token::Punct(p)) if *p == punct)
    }

    fn word(&mut self) -> String {
        match self.next() {
            Token::Word(word) => word,
            _ => {
                self.position -= 1;
                self.fail("a word")
            }
        }
    }

    fn expect_word(&mut self, word: &str) {
        if !self.at_word(word) {
            self.fail(word);
        }
        self.position += 1;
    }

    fn expect(&mut self, punct: &str) {
        if !self.at_punct(punct) {
            self.fail(punct);
        }
        self.position += 1;
    }

    fn string(&mut self) -> EcoString {
        match self.next() {
            Token::String(string) => string,
            _ => {
                self.position -= 1;
                self.fail("a string")
            }
        }
    }

    fn number(&mut self) -> String {
        match self.next() {
            Token::Number(number) => number,
            _ => {
                self.position -= 1;
                self.fail("a number")
            }
        }
    }

    fn int<T: std::str::FromStr>(&mut self) -> T {
        let number = self.number();
        number
            .parse()
            .unwrap_or_else(|_| panic!("bad integer {number}"))
    }

    fn module(&mut self) -> Module {
        self.expect_word("module");
        let mut name = self.word();
        while self.at_punct("/") {
            self.position += 1;
            name.push('/');
            name.push_str(&self.word());
        }
        let mut module = Module {
            name: name.into(),
            functions: vec![],
            constants: vec![],
            externals: vec![],
            custom_types: vec![],
        };
        while self.peek().is_some() {
            if self.at_word("type") {
                self.position += 1;
                module.custom_types.push(self.custom_type());
                continue;
            }
            if self.at_word("external") {
                self.position += 1;
                let symbol = self.word().into();
                self.expect("/");
                let arity = self.int();
                self.expect_word("from");
                let file = self.string();
                module.externals.push(External {
                    symbol,
                    arity,
                    file,
                });
                continue;
            }
            let linkage = if self.at_word("private") {
                self.position += 1;
                Linkage::Private
            } else {
                Linkage::Public
            };
            if self.at_word("const") {
                self.position += 1;
                let symbol = self.string();
                self.expect("=");
                let value = self.constant_value();
                module.constants.push(Constant {
                    symbol,
                    linkage,
                    value,
                });
            } else {
                module.functions.push(self.function(linkage));
            }
        }
        module
    }

    /// `"m.T$type"/1 = A | B(Int, $0)`, after `type`.
    fn custom_type(&mut self) -> CustomTypeDesc {
        let symbol = self.string();
        self.expect("/");
        let parameters = self.int();
        self.expect("=");
        let mut constructors = vec![];
        while let Some(Token::Word(name)) = self.peek()
            && name.starts_with(|c: char| c.is_ascii_uppercase())
        {
            let name = name.as_str().into();
            self.position += 1;
            let fields = if self.at_punct("(") {
                self.type_descs()
            } else {
                vec![]
            };
            constructors.push(ConstructorDesc { name, fields });
            if !self.at_punct("|") {
                break;
            }
            self.position += 1;
        }
        CustomTypeDesc {
            symbol,
            parameters,
            constructors,
        }
    }

    /// `(a, b)`
    fn type_descs(&mut self) -> Vec<TypeDesc> {
        self.expect("(");
        let mut descs = vec![];
        while !self.at_punct(")") {
            if !descs.is_empty() {
                self.expect(",");
            }
            descs.push(self.type_desc());
        }
        self.position += 1;
        descs
    }

    fn type_desc(&mut self) -> TypeDesc {
        match self.next() {
            Token::Punct("#") => TypeDesc::Tuple(self.type_descs()),
            Token::String(symbol) => {
                let args = if self.at_punct("(") {
                    self.type_descs()
                } else {
                    vec![]
                };
                TypeDesc::Custom { symbol, args }
            }
            Token::Word(word) => match word.as_str() {
                "_" => TypeDesc::Unknown,
                "Int" => TypeDesc::Int,
                "Float" => TypeDesc::Float,
                "String" => TypeDesc::String,
                "BitArray" => TypeDesc::BitArray,
                "UtfCodepoint" => TypeDesc::UtfCodepoint,
                "Bool" => TypeDesc::Bool,
                "Nil" => TypeDesc::Nil,
                "List" => {
                    let mut args = self.type_descs();
                    assert_eq!(args.len(), 1, "List takes one argument");
                    TypeDesc::List(Box::new(args.remove(0)))
                }
                "Result" => {
                    let mut args = self.type_descs();
                    assert_eq!(args.len(), 2, "Result takes two arguments");
                    let error = args.remove(1);
                    TypeDesc::Result(Box::new(args.remove(0)), Box::new(error))
                }
                "Dict" => {
                    let mut args = self.type_descs();
                    assert_eq!(args.len(), 2, "Dict takes two arguments");
                    let value = args.remove(1);
                    TypeDesc::Dict(Box::new(args.remove(0)), Box::new(value))
                }
                "fn" => {
                    self.expect("/");
                    TypeDesc::Fn { arity: self.int() }
                }
                param if param.starts_with('$') => {
                    TypeDesc::Param(param[1..].parse().expect("type parameter index"))
                }
                other => panic!("unknown type descriptor {other}"),
            },
            _ => {
                self.position -= 1;
                self.fail("a type descriptor")
            }
        }
    }

    /// ` raw[0, 2]`, an object's raw field mask: 0 when absent.
    fn raw(&mut self) -> u64 {
        if !matches!(self.peek(), Some(Token::Word(word)) if word == "raw") {
            return 0;
        }
        self.position += 1;
        self.expect("[");
        let mut raw = 0;
        while !self.at_punct("]") {
            if raw != 0 {
                self.expect(",");
            }
            let index: u32 = self.int();
            raw |= 1u64 << index;
        }
        self.position += 1;
        raw
    }

    fn constant_value(&mut self) -> ConstantValue {
        match self.next() {
            Token::Number(number) => match int_literal(&number) {
                Some(Ok(int)) => ConstantValue::Int(int),
                Some(Err(int)) => ConstantValue::BigInt(int),
                None => ConstantValue::Float(number.parse().expect("float")),
            },
            Token::String(string) => ConstantValue::String(string),
            Token::Punct("#") => {
                let tag = self.int();
                let raw = self.raw();
                if !self.at_punct("(") {
                    return ConstantValue::Nullary { tag };
                }
                self.position += 1;
                let mut fields = vec![];
                while !self.at_punct(")") {
                    if !fields.is_empty() {
                        self.expect(",");
                    }
                    fields.push(self.constant_value());
                }
                self.position += 1;
                ConstantValue::Object { tag, fields, raw }
            }
            Token::Word(word) if word == "fn" => {
                let symbol = self.string();
                self.expect("/");
                let arity = self.int();
                ConstantValue::FunctionRef { symbol, arity }
            }
            Token::Word(word) if word == "const" => ConstantValue::ConstantRef(self.string()),
            Token::Punct("<<") => {
                self.position -= 1;
                let (bytes, size) = self.bits_literal();
                ConstantValue::BitArray { bytes, size }
            }
            _ => {
                self.position -= 1;
                self.fail("a constant")
            }
        }
    }

    fn function(&mut self, linkage: Linkage) -> Function {
        self.vars = vec![];
        self.expect_word("fn");
        let symbol = self.string();
        self.expect("(");
        let mut params = vec![];
        let mut borrowed = vec![];
        while !self.at_punct(")") {
            let is_borrowed = self.at_punct("&");
            if is_borrowed {
                self.position += 1;
            }
            let param = self.var();
            if is_borrowed {
                borrowed.push(param);
            }
            params.push(param);
            if self.at_punct(",") {
                self.position += 1;
            }
        }
        self.position += 1;
        let mut borrowed_return = None;
        if self.at_punct("->") {
            self.position += 1;
            self.expect("&");
            borrowed_return = Some(self.number().parse().expect("parameter index"));
        }
        self.expect("{");
        let mut lent = vec![];
        if self.at_word("lent") {
            self.position += 1;
            loop {
                let var = self.var();
                self.expect_word("from");
                lent.push((var, self.var()));
                if !self.at_punct(",") {
                    break;
                }
                self.position += 1;
            }
        }
        let body = self.stmt();
        self.expect("}");
        let vars = std::mem::take(&mut self.vars)
            .into_iter()
            .map(|info| {
                info.unwrap_or(VarInfo {
                    name: None,
                    repr: Repr::Any,
                })
            })
            .collect();
        Function {
            symbol,
            linkage,
            params,
            vars,
            body,
            line: 1,
            borrowed,
            borrowed_return,
            lent,
        }
    }

    fn var(&mut self) -> Var {
        match self.next() {
            Token::Var(index, name, repr) => {
                let slot = index as usize;
                if self.vars.len() <= slot {
                    self.vars.resize(slot + 1, None);
                }
                // Hand-written NIR may give the name and repr only once.
                let info = self.vars[slot].get_or_insert(VarInfo {
                    name: None,
                    repr: Repr::Any,
                });
                if info.name.is_none() {
                    info.name = name;
                }
                if info.repr == Repr::Any {
                    info.repr = repr;
                }
                Var(index)
            }
            _ => {
                self.position -= 1;
                self.fail("a variable")
            }
        }
    }

    /// `<<1, 2, 3:4>>`: bytes, the last one possibly with a size in bits.
    fn bits_literal(&mut self) -> (Vec<u8>, u64) {
        self.expect("<<");
        let mut bits = Bits::new();
        while !self.at_punct(">>") {
            if !bits.is_empty() {
                self.expect(",");
            }
            let value: u8 = self.int();
            let size = if self.at_punct(":") {
                self.position += 1;
                self.int()
            } else {
                8
            };
            bits.push_int(&BigInt::from(value), size, Endianness::Big);
        }
        self.position += 1;
        let size = bits.len();
        (bits.into_bytes(), size)
    }

    fn endianness(&mut self) -> Endianness {
        match self.word().as_str() {
            "big" => Endianness::Big,
            "little" => Endianness::Little,
            word => panic!("bad endianness {word}"),
        }
    }

    fn encoding(&mut self) -> Encoding {
        match self.word().as_str() {
            "utf8" => Encoding::Utf8,
            "utf16" => Encoding::Utf16,
            "utf32" => Encoding::Utf32,
            word => panic!("bad encoding {word}"),
        }
    }

    /// `(v1, v2, v3)`
    fn three_vars(&mut self) -> (Var, Var, Var) {
        self.expect("(");
        match self.vars_until(")").as_slice() {
            [a, b, c] => (*a, *b, *c),
            vars => panic!("expected three variables, got {}", vars.len()),
        }
    }

    fn segment(&mut self) -> Segment {
        if self.at_punct("<<") {
            let (bytes, size) = self.bits_literal();
            return Segment::Literal { bytes, size };
        }
        let kind = self.word();
        self.expect("(");
        let vars = self.vars_until(")");
        match (kind.as_str(), vars.as_slice()) {
            ("int", [value, size]) => Segment::Int {
                value: *value,
                size: *size,
                endianness: self.endianness(),
            },
            ("float", [value, size]) => Segment::Float {
                value: *value,
                size: *size,
                endianness: self.endianness(),
            },
            ("bits", [value]) => Segment::Bits {
                value: *value,
                size: None,
            },
            ("bits", [value, size]) => Segment::Bits {
                value: *value,
                size: Some(*size),
            },
            ("string", [value]) => Segment::String {
                value: *value,
                encoding: self.encoding(),
                endianness: self.endianness(),
            },
            ("codepoint", [value]) => Segment::Codepoint {
                value: *value,
                encoding: self.encoding(),
                endianness: self.endianness(),
            },
            _ => panic!("bad segment {kind}"),
        }
    }

    /// A bit array operation named `name`, if it is one.
    fn bit_array_op(&mut self, name: &str) -> Option<BitArrayOp> {
        Some(match name {
            "bits" => {
                self.expect("[");
                let mut segments = vec![];
                while !self.at_punct("]") {
                    if !segments.is_empty() {
                        self.expect(",");
                    }
                    segments.push(self.segment());
                }
                self.position += 1;
                BitArrayOp::Build(segments)
            }
            "bits_length" => {
                self.expect("(");
                let bits = self.var();
                self.expect(")");
                BitArrayOp::Length { bits }
            }
            "bits_read_int" => {
                let (bits, offset, size) = self.three_vars();
                let endianness = self.endianness();
                let signed = match self.word().as_str() {
                    "signed" => true,
                    "unsigned" => false,
                    word => panic!("bad signedness {word}"),
                };
                BitArrayOp::ReadInt {
                    bits,
                    offset,
                    size,
                    endianness,
                    signed,
                }
            }
            "bits_read_float" => {
                let (bits, offset, size) = self.three_vars();
                BitArrayOp::ReadFloat {
                    bits,
                    offset,
                    size,
                    endianness: self.endianness(),
                }
            }
            "bits_is_finite_float" => {
                let (bits, offset, size) = self.three_vars();
                BitArrayOp::IsFiniteFloat {
                    bits,
                    offset,
                    size,
                    endianness: self.endianness(),
                }
            }
            "bits_codepoint_length" | "bits_read_codepoint" => {
                self.expect("(");
                let bits = self.var();
                self.expect(",");
                let offset = self.var();
                self.expect(")");
                let encoding = self.encoding();
                let endianness = self.endianness();
                if name == "bits_codepoint_length" {
                    BitArrayOp::CodepointLength {
                        bits,
                        offset,
                        encoding,
                        endianness,
                    }
                } else {
                    BitArrayOp::ReadCodepoint {
                        bits,
                        offset,
                        encoding,
                        endianness,
                    }
                }
            }
            "bits_slice" => {
                self.expect("(");
                match self.vars_until(")").as_slice() {
                    [bits, offset] => BitArrayOp::Slice {
                        bits: *bits,
                        offset: *offset,
                        size: None,
                    },
                    [bits, offset, size] => BitArrayOp::Slice {
                        bits: *bits,
                        offset: *offset,
                        size: Some(*size),
                    },
                    _ => panic!("bad bits_slice"),
                }
            }
            "bits_matches" => {
                self.expect("(");
                let bits = self.var();
                self.expect(",");
                let offset = self.var();
                self.expect(",");
                let (expected, size) = self.bits_literal();
                self.expect(")");
                BitArrayOp::Matches {
                    bits,
                    offset,
                    expected,
                    size,
                }
            }
            _ => return None,
        })
    }

    /// Comma separated variables, then `close`.
    fn vars_until(&mut self, close: &str) -> Vec<Var> {
        let mut vars = vec![];
        while !self.at_punct(close) {
            if !vars.is_empty() {
                self.expect(",");
            }
            vars.push(self.var());
        }
        self.position += 1;
        vars
    }

    fn join_id(&mut self) -> JoinId {
        let word = self.word();
        match word.strip_prefix('j').and_then(|n| n.parse().ok()) {
            Some(n) => JoinId(n),
            None => panic!("bad join point {word}"),
        }
    }

    fn stmt(&mut self) -> Stmt {
        let keyword = self.word();
        match keyword.as_str() {
            "let" => {
                let var = self.var();
                self.expect("=");
                let expr = self.expr();
                let body = Box::new(self.stmt());
                Stmt::Let { var, expr, body }
            }
            "return" => Stmt::Return(self.var()),
            "switch" => {
                let on = match self.word().as_str() {
                    "tag" => SwitchOn::Tag,
                    "int" => SwitchOn::Int,
                    other => panic!("bad switch kind {other}"),
                };
                let value = self.var();
                self.expect("{");
                let mut cases = vec![];
                while !self.at_word("_") {
                    let key = self.int();
                    self.expect("->");
                    cases.push((key, self.stmt()));
                }
                self.position += 1;
                self.expect("->");
                let default = Box::new(self.stmt());
                self.expect("}");
                Stmt::Switch {
                    value,
                    on,
                    cases,
                    default,
                }
            }
            "if" => {
                let condition = self.var();
                self.expect("{");
                let then = Box::new(self.stmt());
                self.expect("}");
                self.expect_word("else");
                self.expect("{");
                let otherwise = Box::new(self.stmt());
                self.expect("}");
                Stmt::If {
                    condition,
                    then,
                    otherwise,
                }
            }
            "join" => {
                let id = self.join_id();
                self.expect("(");
                let params = self.vars_until(")");
                self.expect("{");
                let body = Box::new(self.stmt());
                self.expect("}");
                let rest = Box::new(self.stmt());
                Stmt::Join {
                    id,
                    params,
                    body,
                    rest,
                }
            }
            "jump" => {
                let id = self.join_id();
                self.expect("(");
                let args = self.vars_until(")");
                Stmt::Jump { id, args }
            }
            "dup" => {
                let var = self.var();
                let body = Box::new(self.stmt());
                Stmt::Dup { var, body }
            }
            "drop" => {
                let var = self.var();
                let body = Box::new(self.stmt());
                Stmt::Drop { var, body }
            }
            "panic" | "todo" | "let_assert" | "assert" => {
                let kind = match keyword.as_str() {
                    "panic" => PanicKind::Panic,
                    "todo" => PanicKind::Todo,
                    "let_assert" => PanicKind::LetAssert,
                    _ => PanicKind::Assert,
                };
                self.expect_word("in");
                let function = self.word().into();
                self.expect_word("line");
                let line = self.int();
                let message = if self.at_word("message") {
                    self.position += 1;
                    Some(self.var())
                } else {
                    None
                };
                Stmt::Panic {
                    kind,
                    message,
                    function,
                    line,
                }
            }
            _ => {
                self.position -= 1;
                self.fail("a statement")
            }
        }
    }

    fn expr(&mut self) -> Expr {
        if let Some(Token::Var(..)) = self.peek() {
            let var = self.var();
            if !self.at_punct(".") {
                return Expr::Var(var);
            }
            self.position += 1;
            let index = self.int();
            self.expect("(");
            let kind = self.word();
            self.expect("/");
            let count = self.int();
            let raw = self.raw();
            self.expect(")");
            let layout = match kind.as_str() {
                "fields" => ObjectLayout::Fields { count, raw },
                "closure" => ObjectLayout::Closure(count),
                _ => panic!("bad layout {kind}"),
            };
            return Expr::Field {
                object: var,
                index,
                layout,
            };
        }
        match self.next() {
            Token::Number(number) => match int_literal(&number) {
                Some(Ok(int)) => Expr::Int(int),
                Some(Err(int)) => Expr::BigInt(int),
                None => Expr::Float(number.parse().expect("float")),
            },
            Token::String(string) => Expr::String(string),
            Token::Punct("#") => {
                let tag = self.int();
                if self.at_punct("@") {
                    self.position += 1;
                    let token = self.var();
                    let raw = self.raw();
                    self.expect("(");
                    Expr::Reuse {
                        token,
                        tag,
                        fields: self.vars_until(")"),
                        raw,
                    }
                } else if self.at_punct("(")
                    || matches!(self.peek(), Some(Token::Word(word)) if word == "raw")
                {
                    let raw = self.raw();
                    self.expect("(");
                    Expr::Construct {
                        tag,
                        fields: self.vars_until(")"),
                        raw,
                    }
                } else {
                    Expr::Nullary { tag }
                }
            }
            Token::Word(word) => match word.as_str() {
                "const" => Expr::Constant(self.string()),
                "reset" => {
                    let unique = self.at_word("unique");
                    if unique {
                        self.position += 1;
                    }
                    let object = self.var();
                    let mut kept = vec![];
                    if matches!(self.peek(), Some(Token::Word(word)) if word == "keep") {
                        self.position += 1;
                        self.expect("(");
                        while !self.at_punct(")") {
                            let index = self.int();
                            kept.push((index, self.var()));
                            if self.at_punct(",") {
                                self.position += 1;
                            }
                        }
                        self.position += 1;
                    }
                    Expr::Reset {
                        object,
                        kept,
                        unique,
                    }
                }
                "fn" => {
                    let symbol = self.string();
                    self.expect("/");
                    let arity = self.int();
                    Expr::FunctionRef { symbol, arity }
                }
                "call" => {
                    let symbol = self.string();
                    self.expect("(");
                    Expr::Call {
                        symbol,
                        args: self.vars_until(")"),
                    }
                }
                "call_closure" => {
                    let closure = self.var();
                    self.expect("(");
                    Expr::CallClosure {
                        closure,
                        args: self.vars_until(")"),
                    }
                }
                "call_external" => {
                    let symbol = self.string();
                    self.expect("(");
                    Expr::CallExternal {
                        symbol,
                        args: self.vars_until(")"),
                    }
                }
                "inspect" => {
                    self.expect("(");
                    let value = self.var();
                    self.expect(")");
                    self.expect_word("as");
                    let type_ = self.type_desc();
                    Expr::Inspect { value, type_ }
                }
                "closure" => {
                    let code = self.string();
                    self.expect("[");
                    Expr::MakeClosure {
                        code,
                        captures: self.vars_until("]"),
                    }
                }
                name => {
                    if let Some(op) = self.bit_array_op(name) {
                        return Expr::BitArray(op);
                    }
                    let op = PRIM_OPS
                        .iter()
                        .copied()
                        .find(|op| op.name() == name)
                        .unwrap_or_else(|| panic!("unknown expression {name}"));
                    self.expect("(");
                    Expr::Prim {
                        op,
                        args: self.vars_until(")"),
                    }
                }
            },
            _ => {
                self.position -= 1;
                self.fail("an expression")
            }
        }
    }
}

/// An `Int` literal: a fixnum, or a `BigInt` outside the fixnum range.
/// `None` for a `Float`.
fn int_literal(number: &str) -> Option<Result<i64, BigInt>> {
    let int: BigInt = number.parse().ok()?;
    Some(crate::native::nir::fixnum_value(&int).ok_or(int))
}
