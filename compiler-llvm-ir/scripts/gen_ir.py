#!/usr/bin/env python3
"""Generate src/ir.rs from the reference ir.zig (upstream plus Roc's additions).

ir.zig is purely declarative (blocks, code enums, abbreviation records), so
the Rust port is generated mechanically and then checked in. Usage (from
compiler-llvm-ir/):

    python3 scripts/gen_ir.py oracle/reference/ir.zig > src/ir.rs

Translation rules (see PORTING.md):
- nested containers are flattened (`ModuleBlock.ConstantsBlock.Code` ->
  `ModuleBlockConstantsBlockCode`);
- `Code` enums and `BlockId`/`FixedMetadataKind` become `zig_enum!`s;
- records become `abbrev!` structs, blocks implement `Block` via `block!`;
- `Builder.X.Y` types become `crate::builder::XY`.
"""

import re
import sys

DWARF = {
    'std.dwarf.LANG.C99': '0x000c',
    'std.dwarf.TAG.base_type': '0x24',
}

RUST_KEYWORDS = {'type', 'fn', 'struct', 'enum', 'match', 'ref', 'mod', 'move', 'loop', 'impl', 'use', 'crate', 'self', 'super', 'as', 'in', 'let', 'mut', 'pub', 'static', 'trait', 'where', 'while', 'for', 'if', 'else', 'return', 'true', 'false', 'const', 'unsafe', 'extern', 'dyn', 'async', 'await', 'box', 'priv', 'macro', 'yield', 'try', 'abstract', 'become', 'do', 'final', 'override', 'typeof', 'unsized', 'virtual'}


def camel(name):
    name = name.strip('@"')
    parts = [p for p in re.split(r'[^A-Za-z0-9]+', name) if p]
    out = []
    for p in parts:
        if p.isupper() or p.isdigit():
            out.append(p[:1].upper() + p[1:].lower())
        else:
            out.append(p[:1].upper() + p[1:])
    return ''.join(out)


def flat(path):
    return ''.join(path)


def field_name(name):
    return name + '_' if name in RUST_KEYWORDS else name


def bits_for(n):
    b = 0
    while (1 << b) < n:
        b += 1
    return b


class Container:
    def __init__(self, path, kind, doc):
        self.path = path  # list of zig names
        self.kind = kind  # 'struct', 'enum', 'packed'
        self.doc = doc
        self.block_id = None
        self.abbrevs = None
        self.consts = []  # (name, value, doc)
        self.aliases = {}  # local alias name -> zig path string
        self.ops = None  # list of (expr, comment)
        self.fields = []  # (name, zig type, default, doc)
        self.children = []
        self.enum_repr = None
        self.enum_tags = []  # (name, value expr or None, doc)
        self.packed_backing = None

    @property
    def rust(self):
        return flat(self.path)


def split_default(ty):
    """Split `T = default` (the default never contains parentheses)."""
    m = re.match(r'(.+?) = ([^()]+)$', ty)
    if m:
        return m.group(1), m.group(2)
    return ty, None


def parse(path):
    lines = open(path).read().split('\n')
    root = Container([], 'struct', [])
    stack = [(-1, root)]
    doc = []
    i = 0
    n = len(lines)
    while i < n:
        line = lines[i]
        stripped = line.strip()
        ind = len(line) - len(line.lstrip(' '))
        cur = stack[-1][1]
        if stripped.startswith('///'):
            doc.append(stripped[3:].strip() if stripped[3:4] == ' ' or stripped[3:] == '' else stripped[3:])
            if stripped[3:4] == ' ':
                doc[-1] = stripped[4:]
            else:
                doc[-1] = stripped[3:]
            i += 1
            continue
        if stripped.startswith('}') and len(stack) > 1 and ind == stack[-1][0]:
            stack.pop()
            doc = []
            i += 1
            continue
        if stripped == '' or stripped.startswith('//') or stripped.startswith('const std') or stripped.startswith('const Builder') or stripped.startswith('const bitcode_writer') or stripped.startswith('const AbbrevOp'):
            if stripped == '':
                doc = []
            i += 1
            continue

        m = re.match(r'(?:pub )?const (\w+)(?:: [\w.]+)? = (packed struct(?:\((u\d+)\))?|struct|enum\((u\d+)\)) \{$', stripped)
        if m:
            name, kind, pbacking, erepr = m.group(1), m.group(2), m.group(3), m.group(4)
            if kind.startswith('packed'):
                c = Container(cur.path + [name], 'packed', doc)
                c.packed_backing = pbacking
            elif kind.startswith('enum'):
                c = Container(cur.path + [name], 'enum', doc)
                c.enum_repr = erepr
            else:
                c = Container(cur.path + [name], 'struct', doc)
            cur.children.append(c)
            stack.append((ind, c))
            doc = []
            i += 1
            continue

        if cur.kind == 'enum':
            m = re.match(r'([@"\w.]+)(?: = (.+))?,$', stripped)
            if m:
                cur.enum_tags.append((m.group(1), m.group(2), doc))
                doc = []
                i += 1
                continue
            m = re.match(r'pub const (\w+) = (\d+);$', stripped)
            if m:
                cur.consts.append((m.group(1), m.group(2), doc))
                doc = []
                i += 1
                continue
            raise SystemExit(f'unparsed enum line {i + 1}: {line}')

        m = re.match(r'pub const id: BlockId = \.(\w+);$', stripped)
        if m:
            cur.block_id = m.group(1)
            doc = []
            i += 1
            continue

        m = re.match(r'pub const abbrevs = \[_\]type\{(.*)$', stripped)
        if m:
            rest = m.group(1)
            items = []
            if rest.endswith('};'):
                items = [x.strip() for x in rest[:-2].split(',') if x.strip()]
            else:
                i += 1
                while not lines[i].strip().startswith('};'):
                    items.append(lines[i].strip().rstrip(','))
                    i += 1
            cur.abbrevs = items
            doc = []
            i += 1
            continue

        m = re.match(r'pub const ops = \[_\]AbbrevOp\{$', stripped)
        if m:
            ops = []
            i += 1
            while not lines[i].strip().startswith('};'):
                op = lines[i].strip()
                comment = ''
                if '//' in op:
                    op, comment = op.split('//', 1)
                    op = op.strip()
                    comment = comment.strip()
                # A comment on a line of its own is kept as a comment line.
                ops.append((op.rstrip(',') or None, comment))
                i += 1
            cur.ops = ops
            doc = []
            i += 1
            continue

        m = re.match(r'(?:pub )?const (\w+) = (\w+)\{ \.(\w+) = (\d+) \};$', stripped)
        if m:
            cur.consts.append((m.group(1), (m.group(3), m.group(4)), doc))
            doc = []
            i += 1
            continue

        m = re.match(r'pub const (\w+): u32 = (0x[0-9a-f]+);$', stripped)
        if m:
            cur.consts.append((m.group(1), ('u32', m.group(2)), doc))
            doc = []
            i += 1
            continue

        m = re.match(r'pub const (\w+) = (\d+);$', stripped)
        if m:
            cur.consts.append((m.group(1), ('int', m.group(2)), doc))
            doc = []
            i += 1
            continue

        m = re.match(r'const (\w+) = (Builder\.[\w.]+);$', stripped)
        if m:
            cur.aliases[m.group(1)] = m.group(2)
            doc = []
            i += 1
            continue

        # anonymous packed struct field
        m = re.match(r'(\w+): packed struct\((u\d+)\) \{$', stripped)
        if m:
            name = m.group(1)
            c = Container(cur.path + [camel(name)], 'packed', [])
            c.packed_backing = m.group(2)
            cur.children.append(c)
            cur.fields.append((name, '@anon:' + c.rust, None, doc))
            i += 1
            while not lines[i].strip().startswith('},'):
                fm = re.match(r'(\w+): (.+),$', lines[i].strip())
                ty, default = split_default(fm.group(2))
                c.fields.append((fm.group(1), ty, default, []))
                i += 1
            doc = []
            i += 1
            continue

        m = re.match(r'(\w+): (.+),$', stripped)
        if m:
            ty, default = split_default(m.group(2))
            cur.fields.append((m.group(1), ty, default, doc))
            doc = []
            i += 1
            continue

        raise SystemExit(f'unparsed line {i + 1}: {line}')
    return root


BUILDER_TYPES = {
    'Builder.Type': 'Type',
    'Builder.Constant': 'Constant',
    'Builder.Value': 'Value',
    'Builder.Metadata': 'Metadata',
    'Builder.Metadata.Optional': 'MetadataOptional',
    'Builder.Metadata.String.Optional': 'MetadataStringOptional',
    'Builder.Metadata.String': 'MetadataString',
    'Builder.FunctionAttributes': 'FunctionAttributes',
}


def builder_type(zig):
    if zig in BUILDER_TYPES:
        return BUILDER_TYPES[zig]
    assert zig.startswith('Builder.'), zig
    return ''.join(p for p in zig.split('.')[1:])


class Ctx:
    def __init__(self, root):
        self.root = root
        self.index = {}

        def walk(c):
            self.index['.'.join(c.path)] = c
            for ch in c.children:
                walk(ch)
        walk(root)

    def resolve_container(self, cur, name):
        """Resolve a Zig name relative to container `cur` (searching outward)."""
        path = list(cur.path)
        while True:
            cand = '.'.join(path + name.split('.'))
            if cand in self.index:
                return self.index[cand]
            if not path:
                return None
            path.pop()

    def bit_size(self, cur, expr):
        expr = expr.strip()
        if expr in cur.aliases:
            expr = cur.aliases[expr]
        if expr.startswith('Builder.'):
            return f'{builder_type(expr)}::BITS as u16'
        c = self.resolve_container(cur, expr)
        assert c is not None, expr
        return f'{c.rust}::BITS as u16'

    def backing_int(self, cur, expr):
        expr = expr.strip()
        # Path.Code.TAG
        parts = expr.split('.')
        if parts[0] == 'Builder':
            ty = builder_type('.'.join(parts[:-1]))
            return f'{ty}::{camel(parts[-1])} as u32'
        c = self.resolve_container(cur, '.'.join(parts[:-1]))
        assert c is not None, expr
        return f'{c.rust}::{camel(parts[-1])} as u32'

    def op(self, cur, op):
        op = op.strip()
        named = {
            'ValueAbbrev': 'VALUE_ABBREV',
            'ValueArrayAbbrev': 'VALUE_ARRAY_ABBREV',
            'ConstantAbbrev': 'CONSTANT_ABBREV',
            'ConstantArrayAbbrev': 'CONSTANT_ARRAY_ABBREV',
            'MetadataAbbrev': 'METADATA_ABBREV',
            'MetadataArrayAbbrev': 'METADATA_ARRAY_ABBREV',
            'LineAbbrev': 'LINE_ABBREV',
            'ColumnAbbrev': 'COLUMN_ABBREV',
            'BlockAbbrev': 'BLOCK_ABBREV',
            'BlockArrayAbbrev': 'BLOCK_ARRAY_ABBREV',
        }
        if op in named:
            return named[op]
        if op == '.blob':
            return 'AbbrevOp::Blob'
        if op == '.array_char6':
            return 'AbbrevOp::ArrayChar6'
        if op == '.char6':
            return 'AbbrevOp::Char6'
        m = re.match(r'\.\{ \.(\w+) = (.+) \}$', op)
        assert m, op
        kind, value = m.group(1), m.group(2)
        variant = camel(kind)
        if kind in ('fixed_runtime', 'array_fixed_runtime'):
            assert value.startswith('Builder.'), value
            return f'AbbrevOp::{variant}(WidthType::{builder_type(value)})'
        mb = re.match(r'@backingInt\((.+)\)$', value)
        mbs = re.match(r'@bitSizeOf\((.+)\)$', value)
        if mb:
            v = self.backing_int(cur, mb.group(1))
        elif mbs:
            v = self.bit_size(cur, mbs.group(1))
        elif value in DWARF:
            v = DWARF[value] + ' /* ' + value + ' */'
        else:
            v = value
        if kind == 'literal':
            if mbs:
                v = f'({v}) as u32'
            return f'AbbrevOp::Literal({v})'
        return f'AbbrevOp::{variant}({v})'

    def field_type(self, cur, zig):
        zig = zig.strip()
        if zig.startswith('@anon:'):
            return zig[6:], False
        if zig.startswith('[]const '):
            inner, _ = self.field_type(cur, zig[len('[]const '):])
            return f"&'a [{inner}]", True
        m = re.match(r'@Int\(\.unsigned, @bitSizeOf\((.+)\)\)$', zig)
        if m:
            return 'u8', False
        m = re.match(r'u(\d+)$', zig)
        if m:
            w = int(m.group(1))
            for rw in (8, 16, 32, 64):
                if w <= rw:
                    return f'u{rw}', False
        if zig in ('usize', 'bool'):
            return zig, False
        if zig.startswith('Builder.'):
            return builder_type(zig), False
        if zig in cur.aliases:
            return builder_type(cur.aliases[zig]), False
        c = self.resolve_container(cur, zig)
        assert c is not None, zig
        return c.rust, False


def doc_lines(doc, indent):
    return ''.join(f'{indent}///{" " + d if d else ""}\n' for d in doc)


def emit(root):
    ctx = Ctx(root)
    out = []
    w = out.append
    w('//! LLVM bitcode format: block ids, record codes and abbreviation records.\n')
    w('//!\n')
    w("//! Ported from the Zig compiler's `lib/std/zig/llvm/ir.zig` (Zig 0.17.1),\n")
    w('//! https://codeberg.org/ziglang/zig, MIT licensed, plus the additions Roc\n')
    w('//! made in its vendored copy. See `UPSTREAM.md`.\n')
    w('//!\n')
    w('//! Generated by `scripts/gen_ir.py` from `oracle/reference/ir.zig`; nested Zig\n')
    w('//! containers are flattened (`ModuleBlock.ConstantsBlock.Code` ->\n')
    w('//! `ModuleBlockConstantsBlockCode`). Records keep their Zig field order:\n')
    w('//! `BlockWriter::write_abbrev` matches fields to the non-literal ops in order.\n')
    w('\n')
    w('// Literal ops keep upstream\'s `0 | flag` expressions.\n')
    w('#![allow(clippy::identity_op)]\n')
    w('\n')
    w('use crate::bitcode_writer::{AbbrevOp, WidthType};\n')
    w('use crate::builder::*;\n')
    w('\n')

    abbrev_types = set()

    def walk_records(c):
        if c.ops is not None:
            abbrev_types.add(c.rust)
        for ch in c.children:
            walk_records(ch)
    walk_records(root)

    packed_types = []

    def emit_container(c):
        name = c.rust
        if c.kind == 'enum':
            tags = []
            nxt = 0
            explicit_consts = {k: v for k, v, _ in c.consts}
            for tag, value, tdoc in c.enum_tags:
                if value is None:
                    v = nxt
                elif value in explicit_consts:
                    v = int(explicit_consts[value])
                else:
                    v = int(value, 0)
                tags.append((tag, v, tdoc))
                nxt = v + 1
            width = int(c.enum_repr[1:])
            repr_ = next(f'u{r}' for r in (8, 16, 32) if width <= r)
            w('crate::zig_enum! {\n')
            w(doc_lines(c.doc, '    '))
            w(f'    pub enum {name}: {repr_}, bits = {width} {{\n')
            for tag, v, tdoc in tags:
                w(doc_lines(tdoc, '        '))
                w(f'        {camel(tag)} = {v} => "{tag.strip(chr(64) + chr(34))}",\n')
            w('    }\n}\n\n')
            if c.consts:
                w(f'impl {name} {{\n')
                for k, v, kdoc in c.consts:
                    w(doc_lines(kdoc, '    '))
                    w(f'    pub const {k}: u32 = {v};\n')
                w('}\n\n')
            return
        if c.kind == 'packed':
            backing = c.packed_backing
            total = 0
            fields = []
            for fname, fty, default, fdoc in c.fields:
                rust_ty, _ = ctx.field_type(c, fty)
                m = re.match(r'u(\d+)$', fty.strip())
                width = None
                if m and int(m.group(1)) not in (8, 16, 32, 64):
                    width = int(m.group(1))
                fields.append((fname, rust_ty, width, default, fdoc))
            if backing is None:
                backing_rust = 'u32'
            else:
                bw = int(backing[1:])
                backing_rust = next(f'u{r}' for r in (8, 16, 32, 64) if bw <= r)
            w('crate::packed_struct! {\n')
            w(doc_lines(c.doc, '    '))
            if backing:
                w(f'    /// `packed struct({backing})`.\n')
            w(f'    pub struct {name}: {backing_rust} {{\n')
            for fname, rust_ty, width, default, fdoc in fields:
                w(doc_lines(fdoc, '        '))
                if default is not None:
                    w(f'        /// Zig default: `{default.strip()}`.\n')
                wspec = f' => {width}' if width else ''
                w(f'        pub {field_name(fname)}: {rust_ty}{wspec},\n')
            w('    }\n}\n\n')
            packed_types.append((name, backing))
            return
        # struct: block and/or record
        for k, v, kdoc in c.consts:
            if isinstance(v, tuple) and v[0] in ('vbr', 'array_vbr'):
                w(doc_lines(kdoc, ''))
                w(f'const {k_rust(k)}: AbbrevOp = AbbrevOp::{camel(v[0])}({v[1]});\n')
            elif isinstance(v, tuple) and v[0] == 'u32':
                w(doc_lines(kdoc, ''))
                w(f'pub const {k}: u32 = {v[1]};\n')
        if any(isinstance(v, tuple) and v[0] in ('vbr', 'array_vbr', 'u32') for _, v, _ in c.consts):
            w('\n')
        for ch in c.children:
            if ch.kind != 'struct':
                emit_container(ch)
        if c.path:
            if c.ops is not None:
                lifetime = any(ctx.field_type(c, fty)[1] for _, fty, _, _ in c.fields)
                lt = "<'a>" if lifetime else ''
                w('crate::abbrev! {\n')
                w(doc_lines(c.doc, '    '))
                w(f'    pub struct {name}{lt} {{\n')
                for fname, fty, default, fdoc in c.fields:
                    rust_ty, _ = ctx.field_type(c, fty)
                    w(doc_lines(fdoc, '        '))
                    w(f'        pub {field_name(fname)}: {rust_ty},\n')
                w('    }\n')
                w('    ops = [\n')
                for op, comment in c.ops:
                    if op is None:
                        w(f'        // {comment}\n')
                        continue
                    cm = f' // {comment}' if comment else ''
                    w(f'        {ctx.op(c, op)},{cm}\n')
                w('    ];\n}\n\n')
            elif c.block_id is not None or c.abbrevs is not None or c.consts:
                w(doc_lines(c.doc, ''))
                w('#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]\n')
                w(f'pub struct {name};\n\n')
            if c.block_id is not None:
                consts = [(k, v, kd) for k, v, kd in c.consts if isinstance(v, tuple) and v[0] == 'int']
                if consts:
                    w(f'impl {name} {{\n')
                    for k, v, kd in consts:
                        w(doc_lines(kd, '    '))
                        w(f'    pub const {k.upper()}: u32 = {v[1]};\n')
                    w('}\n\n')
                abbrevs = []
                for a in c.abbrevs or []:
                    ac = ctx.resolve_container(c, a)
                    assert ac is not None, a
                    lifetime = any(ctx.field_type(ac, fty)[1] for _, fty, _, _ in ac.fields)
                    abbrevs.append(ac.rust + ("<'a>" if lifetime else ''))
                w(f'crate::block!(\n    {name},\n    id = BlockId::{camel(c.block_id)} as u32,\n    abbrevs = [')
                if abbrevs:
                    w('\n')
                    for a in abbrevs:
                        w(f'        {a},\n')
                    w('    ],\n);\n\n')
                else:
                    w('],\n);\n\n')
        for ch in c.children:
            if ch.kind == 'struct':
                emit_container(ch)

    def k_rust(k):
        return re.sub(r'([a-z])([A-Z])', r'\1_\2', k).upper()

    emit_container(root)

    # Identity adapters for every record field type that is not adapted.
    # (gleamx fix: `Type` is adapted, since the writer renumbers types; see
    # `BitcodeWriter::id`.)
    w('crate::impl_abbrev_value_identity!(\n')
    idents = [
        'Linkage', 'CallConv', 'AddrSpace', 'Visibility', 'ThreadLocal', 'UnnamedAddr',
        'ExternallyInitialized', 'DllStorageClass', 'Preemption', 'CastOpcode', 'BinaryOpcode',
        'CmpPredicate', 'FastMath', 'AtomicOrdering', 'SyncScope', 'FunctionInstructionAtomicRmwOperation',
        'MetadataDIFlags', 'MetadataSubprogramDISPFlags', 'FunctionBlockIndex',
        'FixedMetadataKind', 'ModuleBlockConstantsBlockCode', 'ModuleBlockTypeBlockCode',
        'ComdatSelectionKind',
    ] + [p for p, _ in packed_types]
    for t in idents:
        w(f'    {t},\n')
    w(');\n\n')

    # Tests
    w('#[cfg(test)]\nmod tests {\n    use super::*;\n    use crate::bitcode_writer::{Abbrev, Block, BlockAbbrev};\n\n')
    w('    #[test]\n    fn packed_record_layouts() {\n')
    w('        let v = ModuleBlockVariableAddrSpaceAndIsConst { is_const: true, one: 1, addr_space: AddrSpace(5) };\n')
    w('        assert_eq!(ModuleBlockVariableAddrSpaceAndIsConst::BITS, 26);\n')
    w('        assert_eq!(v.to_bits(), 0b1 | 0b1 << 1 | 5 << 2);\n')
    w('        assert_eq!(ModuleBlockVariableAddrSpaceAndIsConst::from_bits(v.to_bits()), v);\n')
    w('        let call = ModuleBlockFunctionBlockCallCallType { tail: true, call_conv: CallConv(0x3ff), reserved: 0, must_tail: false, explicit_type: true, no_tail: true };\n')
    w('        assert_eq!(ModuleBlockFunctionBlockCallCallType::BITS, 17);\n')
    w('        assert_eq!(call.to_bits(), 1 | 0x3ff << 1 | 1 << 15 | 1 << 16);\n')
    w('        assert_eq!(ModuleBlockFunctionBlockCallCallType::from_bits(call.to_bits()), call);\n')
    w('        let call = ModuleBlockFunctionBlockCallFastCallType { tail: false, call_conv: CallConv(8), reserved: 0, must_tail: true, explicit_type: true, no_tail: false, fast: true };\n')
    w('        assert_eq!(ModuleBlockFunctionBlockCallFastCallType::BITS, 18);\n')
    w('        assert_eq!(call.to_bits(), 8 << 1 | 1 << 14 | 1 << 15 | 1 << 17);\n')
    w('        assert_eq!(ModuleBlockFunctionBlockCallFastCallType::from_bits(call.to_bits()), call);\n')
    w('        let flags = ModuleBlockFunctionBlockBinaryNoWrapFlags { no_unsigned_wrap: false, no_signed_wrap: true };\n')
    w('        assert_eq!(flags.to_bits(), 0b10);\n')
    w('        let flags = ModuleBlockFunctionBlockTruncNoWrapFlags { no_unsigned_wrap: true, no_signed_wrap: false };\n')
    w('        assert_eq!(flags.to_bits(), 0b01);\n')
    w('        let flags = ModuleBlockFunctionBlockAllocaFlags { align_lower: 0b10110, inalloca: false, explicit_type: true, swift_error: false, align_upper: 0b101 };\n')
    w('        assert_eq!(ModuleBlockFunctionBlockAllocaFlags::BITS, 11);\n')
    w('        assert_eq!(flags.to_bits(), 0b10110 | 1 << 6 | 0b101 << 8);\n')
    w('        assert_eq!(ModuleBlockFunctionBlockAllocaFlags::from_bits(flags.to_bits()), flags);\n')
    w('        let flags = ModuleBlockMetadataBlockEnumeratorFlags { distinct: false, unsigned: true, bigint: true };\n')
    w('        assert_eq!(ModuleBlockMetadataBlockEnumeratorFlags::BITS, 3);\n')
    w('        assert_eq!(flags.to_bits(), 0b110);\n')
    w('    }\n\n')
    w('    #[test]\n    fn block_ids_and_codes() {\n')
    w('        assert_eq!(MAGIC, 0xdec04342);\n')
    w('        assert_eq!(BlockId::Module as u32, 8);\n')
    w('        assert_eq!(BlockId::SyncScopeNames as u32, 26);\n')
    w('        assert_eq!(BlockId::Blockinfo.name(), "BLOCKINFO");\n')
    w('        assert_eq!(ModuleBlockFunctionBlockCode::DebugRecordLabel as u32, 65);\n')
    w('        assert_eq!(ModuleBlockMetadataBlockCode::AssignId as u32, 47);\n')
    w('        assert_eq!(FixedMetadataKind::ALL, &[FixedMetadataKind::Dbg, FixedMetadataKind::Prof, FixedMetadataKind::Unpredictable]);\n')
    w('        assert_eq!(FixedMetadataKind::Unpredictable as u32, 15);\n')
    w('        assert_eq!(<ModuleBlock as Block>::ID, 8);\n')
    w('        assert_eq!(<ModuleBlockConstantsBlock as Block>::ABBREVS.len(), 22);\n')
    w('        assert_eq!(<ModuleBlockFunctionBlock as Block>::ABBREVS.len(), 39);\n')
    w('        assert_eq!(<ModuleBlockMetadataBlock as Block>::ABBREVS.len(), 22);\n')
    w('        assert_eq!(<ModuleBlockTypeBlock as Block>::ABBREVS.len(), 12);\n')
    w('        assert_eq!(<BlockInfoBlock as Block>::ABBREVS.len(), 0);\n')
    w('        assert_eq!(BlockInfoBlock::SET_BLOCK_ID, 1);\n')
    w('        assert_eq!(<ModuleBlockFunctionBlockIndirectBr<\'_> as BlockAbbrev<ModuleBlockFunctionBlock>>::ABBREV_ID, 42);\n')
    w('        assert_eq!(<StrtabBlockBlob<\'_> as BlockAbbrev<StrtabBlock>>::ABBREV_ID, 4);\n')
    w('        assert_eq!(<ModuleBlockMetadataBlockGlobalDeclAttachment as BlockAbbrev<ModuleBlockMetadataBlock>>::ABBREV_ID, 25);\n')
    w('    }\n\n')
    w('    #[test]\n    fn record_ops_and_fields() {\n')
    w('        assert_eq!(\n            ModuleBlockVersion::OPS,\n            &[AbbrevOp::Literal(1), AbbrevOp::Literal(2)]\n        );\n')
    w('        assert_eq!(<ModuleBlockVersion as Abbrev>::FIELD_COUNT, 0);\n')
    w('        assert_eq!(ModuleBlockVariable::OPS.len(), 17);\n')
    w('        assert_eq!(<ModuleBlockVariable as Abbrev>::FIELD_COUNT, 15);\n')
    w('        assert_eq!(ModuleBlockVariable::OPS[4], AbbrevOp::Fixed(26));\n')
    w('        assert_eq!(ModuleBlockVariable::OPS[6], AbbrevOp::Fixed(Linkage::BITS as u16));\n')
    w('        assert_eq!(ModuleBlockVariable::OPS[14], AbbrevOp::Vbr(16));\n')
    w('        assert_eq!(ModuleBlockFunction::OPS[15], AbbrevOp::Vbr(16));\n')
    w('        assert_eq!(<ModuleBlockFunction as Abbrev>::FIELD_COUNT, 15);\n')
    w('        assert_eq!(ModuleBlockComdat::OPS, &[AbbrevOp::Literal(12), AbbrevOp::Vbr(16), AbbrevOp::Vbr(16), AbbrevOp::Fixed(3)]);\n')
    w('        assert_eq!(<ModuleBlockComdat as BlockAbbrev<ModuleBlock>>::ABBREV_ID, 9);\n')
    w('        assert_eq!(ModuleBlockFunctionBlockCall::OPS[1], AbbrevOp::FixedRuntime(WidthType::FunctionAttributes));\n')
    w('        assert_eq!(ModuleBlockFunctionBlockCall::OPS[2], AbbrevOp::Fixed(17));\n')
    w('        assert_eq!(ModuleBlockFunctionBlockTruncNoWrap::OPS[3], AbbrevOp::Literal(CastOpcode::Trunc as u32));\n')
    w('        assert_eq!(ModuleBlockMetadataBlockCompileUnit::OPS[2], AbbrevOp::Fixed(16));\n')
    w('        assert_eq!(ModuleBlockMetadataBlockBasicType::OPS[2], AbbrevOp::Literal(0x24));\n')
    w('        assert_eq!(ModuleBlockMetadataBlockSubrange::OPS[1], AbbrevOp::Literal(4));\n')
    w('        assert_eq!(ModuleBlockMetadataBlockStrings::OPS[3], AbbrevOp::Blob);\n')
    w('        assert_eq!(ModuleBlockOperandBundleTagsBlockOperandBundleTag::OPS[1], AbbrevOp::ArrayChar6);\n')
    w('        assert_eq!(ModuleBlockTypeBlockSimple::OPS, &[AbbrevOp::Vbr(4)]);\n')
    w('    }\n')
    w('}\n')
    text = ''.join(out)
    # Private op constants ir.zig declares but never uses stay, marked.
    for name in re.findall(r'^const (\w+): AbbrevOp', text, re.M):
        if len(re.findall(r'\b' + name + r'\b', text)) == 1:
            text = text.replace(f'const {name}: AbbrevOp', f'#[allow(dead_code)] // Unused in ir.zig as well.\nconst {name}: AbbrevOp')
    return text


if __name__ == '__main__':
    sys.stdout.write(emit(parse(sys.argv[1])))
