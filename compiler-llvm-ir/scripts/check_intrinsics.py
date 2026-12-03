#!/usr/bin/env python3
"""Cross-check the Rust `Intrinsic` enum and signature table against Zig.

Usage (from compiler-llvm-ir/):

    python3 scripts/check_intrinsics.py oracle/reference/Builder.zig [intrinsic.rs]

(the reference adds Roc's `lifetime.start`/`lifetime.end`; upstream's
`../../tools/upstream/Builder.zig` lacks them).

Parses upstream's `Intrinsic` enum and `Intrinsic.signatures` table
(`std.enums.EnumArray(Intrinsic, Signature).init(.{ ... })`) with a small
parser for Zig anonymous literals, parses the Rust `zig_enum!` and
`Intrinsic::signature` match in `src/builder/intrinsic.rs` (or the given
Rust file) with a separate
regex-based parser, and compares, per intrinsic:

- the tag text, declaration order and discriminant;
- `ret_len`;
- the parameter count, and each parameter's kind and attribute list;
- the function attribute list (order included).

`memory` attributes are compared by their (argmem, inaccessiblemem, other)
effects and `align` by its byte value, so the Rust consts that spell them
are checked too. It also sanity-checks the Zig parse against plain text
counts (number of `.kind =` and `.ret_len =` occurrences). Exits non-zero
on any mismatch.
"""

import os
import re
import sys

RUST = os.path.join(os.path.dirname(__file__), '..', 'src', 'builder', 'intrinsic.rs')

# --- Zig side -------------------------------------------------------------


class ZigParser:
    """Recursive-descent parser for the subset of Zig expressions that the
    signatures table uses: anonymous struct/tuple literals (`.{ ... }`,
    `&.{ ... }`), enum literals (`.foo`, `.@"foo.bar"`), integers, field
    paths (`Type.ptr_amdgpu_constant`) and calls (`.all(.none)`)."""

    TOKEN = re.compile(r'\s*(?:(\.@"[^"]*")|(@"[^"]*")|([A-Za-z_][A-Za-z0-9_]*)|(\d+)|(&\.\{|\.\{|[{}(),=.&]))')

    def __init__(self, text):
        self.toks = []
        pos = 0
        text = re.sub(r'//[^\n]*', '', text)
        while True:
            m = self.TOKEN.match(text, pos)
            if not m:
                if text[pos:].strip():
                    raise SyntaxError(f'cannot tokenize at: {text[pos:pos + 40]!r}')
                break
            pos = m.end()
            if m.group(1):
                self.toks.append(('dotname', m.group(1)[3:-1]))
            elif m.group(2):
                self.toks.append(('name', m.group(2)[2:-1]))
            elif m.group(3):
                self.toks.append(('name', m.group(3)))
            elif m.group(4):
                self.toks.append(('int', int(m.group(4))))
            else:
                self.toks.append(('punct', m.group(5)))
        self.i = 0

    def peek(self, k=0):
        return self.toks[self.i + k] if self.i + k < len(self.toks) else (None, None)

    def take(self, kind=None, val=None):
        tok = self.toks[self.i]
        if (kind and tok[0] != kind) or (val is not None and tok[1] != val):
            raise SyntaxError(f'expected {kind} {val!r}, got {tok!r}')
        self.i += 1
        return tok

    def value(self):
        kind, val = self.peek()
        if kind == 'punct' and val in ('.{', '&.{'):
            self.take()
            return self.literal_body()
        if kind == 'int':
            self.take()
            return val
        if kind == 'punct' and val == '.':
            # `.name` enum literal (or `.name(args)` call on the result type)
            self.take()
            _, name = self.take('name')
            return self.maybe_call(('enum', name))
        if kind == 'dotname':
            self.take()
            return self.maybe_call(('enum', val))
        if kind == 'name':
            path = [self.take()[1]]
            while self.peek() == ('punct', '.') and self.peek(1)[0] == 'name':
                self.take()
                path.append(self.take()[1])
            return self.maybe_call(('path', '.'.join(path)))
        raise SyntaxError(f'unexpected token {self.peek()!r}')

    def maybe_call(self, callee):
        if self.peek() != ('punct', '('):
            return callee
        self.take()
        args = []
        while self.peek() != ('punct', ')'):
            args.append(self.value())
            if self.peek() == ('punct', ','):
                self.take()
        self.take('punct', ')')
        return ('call', callee[1], args)

    def literal_body(self):
        """After `.{`: either a struct (`.field = value, ...`) or a tuple."""
        fields, items = {}, []
        while self.peek() != ('punct', '}'):
            is_field = (
                (self.peek()[0] == 'punct' and self.peek()[1] == '.' and self.peek(1)[0] == 'name'
                 and self.peek(2) == ('punct', '='))
                or (self.peek()[0] == 'dotname' and self.peek(1) == ('punct', '='))
            )
            if is_field:
                if self.peek()[0] == 'dotname':
                    name = self.take()[1]
                else:
                    self.take()
                    name = self.take('name')[1]
                self.take('punct', '=')
                fields[name] = self.value()
            else:
                items.append(self.value())
            if self.peek() == ('punct', ','):
                self.take()
        self.take('punct', '}')
        if fields and items:
            raise SyntaxError('mixed struct/tuple literal')
        return ('struct', fields) if fields else ('tuple', items)


def zig_block(text, start_pat, open_tok, close_tok):
    start = text.index(start_pat)
    begin = text.index(open_tok, start) + len(open_tok)
    depth, i = 1, begin
    while depth:
        if text.startswith('{', i):
            depth += 1
        elif text.startswith('}', i):
            depth -= 1
        i += 1
    end = i - 1
    assert text.startswith(close_tok, end), text[end:end + 10]
    return text[begin:end]


def zig_enum_tags(text):
    body = zig_block(text, 'pub const Intrinsic = enum {', '{', '}')
    body = body[:body.index('const Signature')]
    body = re.sub(r'//[^\n]*', '', body)
    tags = []
    for item in body.split(','):
        item = item.strip()
        if not item:
            continue
        m = re.fullmatch(r'@"([^"]+)"|([a-z_][a-z0-9_]*)', item)
        assert m, item
        tags.append(m.group(1) or m.group(2))
    return tags


def zig_memory(value):
    """`.memory` payload -> (argmem, inaccessiblemem, other)."""
    if value[0] == 'call':
        assert value[1] == 'all' and len(value[2]) == 1, value
        e = value[2][0][1]
        return (e, e, e)
    assert value[0] == 'struct', value
    fields = {k: v[1] for k, v in value[1].items()}
    assert set(fields) <= {'argmem', 'inaccessiblemem', 'other'}, fields
    return tuple(fields.get(k, 'none') for k in ('argmem', 'inaccessiblemem', 'other'))


def zig_attr(value):
    if value[0] == 'enum':
        return value[1]
    assert value[0] == 'struct' and len(value[1]) == 1, value
    (name, payload), = value[1].items()
    if name == 'memory':
        return ('memory', zig_memory(payload))
    if name == 'align':
        # `.wrap(.fromByteUnits(n))`
        assert payload[0] == 'call' and payload[1] == 'wrap', payload
        inner = payload[2][0]
        assert inner[0] == 'call' and inner[1] == 'fromByteUnits', inner
        return ('align', inner[2][0])
    raise ValueError(f'unhandled attribute {value!r}')


def zig_type(value):
    if value[0] == 'enum':
        return value[1]
    assert value[0] == 'path' and value[1].startswith('Type.'), value
    return value[1][len('Type.'):]


def zig_kind(value):
    if value[0] == 'enum':
        assert value[1] == 'overloaded', value
        return ('overloaded',)
    assert value[0] == 'struct' and len(value[1]) == 1, value
    (name, payload), = value[1].items()
    if name == 'type':
        return ('type', zig_type(payload))
    if name in ('matches', 'matches_scalar'):
        return (name, payload)
    if name == 'matches_changed_scalar':
        f = payload[1]
        return (name, f['index'], zig_type(f['scalar']))
    raise ValueError(f'unhandled kind {value!r}')


def zig_signatures(text):
    body = zig_block(text, 'const signatures = std.enums.EnumArray(Intrinsic, Signature).init(.{', '.init(.{', '})')
    raw_kinds = len(re.findall(r'\.kind\s*=', body))
    raw_ret = len(re.findall(r'\.ret_len\s*=', body))
    parsed = ZigParser('.{' + body + '}')
    parsed.take('punct', '.{')
    top = parsed.literal_body()
    assert parsed.i == len(parsed.toks)
    assert top[0] == 'struct'
    sigs = {}
    order = []
    for name, sig in top[1].items():
        assert sig[0] == 'struct', name
        f = sig[1]
        assert set(f) <= {'ret_len', 'params', 'attrs'}, (name, f.keys())
        params = []
        for p in f['params'][1]:
            pf = p[1]
            assert set(pf) <= {'kind', 'attrs'}, (name, pf.keys())
            attrs = [zig_attr(a) for a in pf['attrs'][1]] if 'attrs' in pf else []
            params.append((zig_kind(pf['kind']), attrs))
        attrs = [zig_attr(a) for a in f['attrs'][1]] if 'attrs' in f else []
        sigs[name] = (f['ret_len'], params, attrs)
        order.append(name)
    nparams = sum(len(s[1]) for s in sigs.values())
    assert nparams == raw_kinds, f'parsed {nparams} params but found {raw_kinds} `.kind =`'
    assert len(sigs) == raw_ret, f'parsed {len(sigs)} signatures but found {raw_ret} `.ret_len =`'
    return order, sigs


# --- Rust side ------------------------------------------------------------


def snake(camel):
    return re.sub(r'(?<=[a-z0-9])(?=[A-Z])', '_', camel).lower()


def rust_enum(text):
    body = text[text.index('pub enum Intrinsic: u8'):]
    body = body[:body.index('\n    }\n')]
    return [(m.group(1), int(m.group(2)), m.group(3))
            for m in re.finditer(r'^\s*(\w+) = (\d+) => "([^"]+)",$', body, re.M)]


def rust_consts(text):
    """Private `const NAME: Attribute = ...;` items, resolved to attributes."""
    out = {}
    for m in re.finditer(r'^const (\w+): Attribute =\s*(.*?);$', text, re.M | re.S):
        name, expr = m.group(1), ' '.join(m.group(2).split())
        mm = re.fullmatch(
            r'Attribute::Memory\(AttributeMemory \{ argmem: AttributeMemoryEffect::(\w+), '
            r'inaccessiblemem: AttributeMemoryEffect::(\w+), other: AttributeMemoryEffect::(\w+), '
            r'_padding: 0,? \}\)', expr)
        if mm:
            out[name] = ('memory', tuple(snake(g) for g in mm.groups()))
            continue
        mm = re.fullmatch(r'Attribute::Align\(AlignmentLazy\((\d+)\)\)', expr)
        if mm:
            out[name] = ('align', 1 << int(mm.group(1)))
            continue
        raise ValueError(f'unrecognized const {name}: {expr}')
    return out


def split_top(s):
    """Split on commas not nested in brackets."""
    parts, depth, cur = [], 0, ''
    for ch in s:
        if ch in '([{':
            depth += 1
        elif ch in ')]}':
            depth -= 1
        if ch == ',' and depth == 0:
            parts.append(cur.strip())
            cur = ''
        else:
            cur += ch
    if cur.strip():
        parts.append(cur.strip())
    return parts


def rust_attr_list(s, consts):
    s = s.strip()
    assert s.startswith('&[') and s.endswith(']'), s
    out = []
    for a in split_top(s[2:-1]):
        if a in consts:
            out.append(consts[a])
        else:
            m = re.fullmatch(r'A::(\w+)', a)
            assert m, a
            out.append(snake(m.group(1)))
    return out


def rust_type(s):
    m = re.fullmatch(r'Type::(\w+)', s.strip())
    assert m, s
    return m.group(1).lower()


def rust_kind(s):
    s = s.strip()
    if s == 'K::Overloaded':
        return ('overloaded',)
    m = re.fullmatch(r'K::Type\((.*)\)', s)
    if m:
        return ('type', rust_type(m.group(1)))
    m = re.fullmatch(r'K::(Matches|MatchesScalar)\((\d+)\)', s)
    if m:
        return (snake(m.group(1)), int(m.group(2)))
    m = re.fullmatch(r'K::MatchesChangedScalar\(KC \{ index: (\d+), scalar: (.*?),? \}\)', s)
    if m:
        return ('matches_changed_scalar', int(m.group(1)), rust_type(m.group(2)))
    raise ValueError(f'unrecognized kind {s}')


def rust_signatures(text, consts):
    body = text[text.index('fn signature(self)'):]
    body = body[:body.index('\n    }\n}\n')]
    body = ' '.join(body.split())
    sigs = {}
    order = []
    for m in re.finditer(
            r'Intrinsic::(\w+) => &IntrinsicSignature \{ ret_len: (\d+), params: &\[(.*?)\], '
            r'attrs: (&\[[^\]]*\]),? \},', body):
        variant, ret_len, params_s, attrs_s = m.groups()
        params = []
        for p in re.finditer(r'P \{ kind: (.*?), attrs: (&\[[^\]]*\]),? \}', params_s):
            params.append((rust_kind(p.group(1)), rust_attr_list(p.group(2), consts)))
        assert len(params) == params_s.count('P {'), variant
        sigs[variant] = (int(ret_len), params, rust_attr_list(attrs_s, consts))
        order.append(variant)
    assert len(sigs) == body.count('=> &IntrinsicSignature'), 'unparsed signature arms'
    return order, sigs


# --- Compare --------------------------------------------------------------


def main():
    if len(sys.argv) not in (2, 3):
        print(__doc__, file=sys.stderr)
        return 2
    with open(sys.argv[1]) as f:
        zig = f.read()
    with open(sys.argv[2] if len(sys.argv) == 3 else RUST) as f:
        rust = f.read()

    errors = []
    tags = zig_enum_tags(zig)
    zig_order, zig_sigs = zig_signatures(zig)
    variants = rust_enum(rust)
    consts = rust_consts(rust)
    rust_order, rust_sigs = rust_signatures(rust, consts)

    if len(tags) != len(variants):
        errors.append(f'enum: Zig has {len(tags)} tags, Rust has {len(variants)}')
    for i, (tag, (variant, disc, text)) in enumerate(zip(tags, variants)):
        if tag != text or disc != i:
            errors.append(f'enum[{i}]: Zig {tag!r}, Rust {variant} = {disc} => {text!r}')
        expected = ''.join(w[:1].upper() + w[1:] for w in re.split(r'[^A-Za-z0-9]+', tag) if w)
        if variant != expected:
            errors.append(f'enum[{i}]: variant {variant} should be {expected}')
    if zig_order != tags:
        errors.append('Zig signatures table is not in enum order (or is incomplete)')
    if len(zig_sigs) != len(tags):
        errors.append(f'Zig table has {len(zig_sigs)} entries for {len(tags)} tags')
    if len(rust_sigs) != len(variants):
        errors.append(f'Rust table has {len(rust_sigs)} arms for {len(variants)} variants')

    variant_of = {text: variant for variant, _, text in variants}
    nparams = 0
    nattrs = 0
    for tag in tags:
        z = zig_sigs.get(tag)
        r = rust_sigs.get(variant_of.get(tag))
        if z is None or r is None:
            errors.append(f'{tag}: missing ({"Zig" if z is None else "Rust"})')
            continue
        zr, zp, za = z
        rr, rp, ra = r
        if zr != rr:
            errors.append(f'{tag}: ret_len Zig {zr}, Rust {rr}')
        if len(zp) != len(rp):
            errors.append(f'{tag}: {len(zp)} params in Zig, {len(rp)} in Rust')
        for i, ((zk, zpa), (rk, rpa)) in enumerate(zip(zp, rp)):
            if zk != rk:
                errors.append(f'{tag}: param {i} kind Zig {zk}, Rust {rk}')
            if zpa != rpa:
                errors.append(f'{tag}: param {i} attrs Zig {zpa}, Rust {rpa}')
            nattrs += len(zpa)
        if za != ra:
            errors.append(f'{tag}: fn attrs Zig {za}, Rust {ra}')
        nparams += len(zp)
        nattrs += len(za)

    for e in errors:
        print(e)
    print(f'{len(tags)} intrinsics, {nparams} parameters, {nattrs} attributes compared; '
          f'{len(errors)} mismatches')
    return 1 if errors else 0


if __name__ == '__main__':
    sys.exit(main())
