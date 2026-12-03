#!/usr/bin/env python3
"""Generate PORT_INVENTORY.md: every Zig fn and decl of the upstream sources,
its Rust path, and its port status.

Usage (from compiler-llvm-ir/):

    python3 scripts/port_inventory.py ../../tools/upstream > PORT_INVENTORY.md

Status comes from the Rust sources:
- `// zig: <File>.zig:<line> <name>` before an item marks a fully ported fn or
  decl;
- `todo!("port: <File>.zig:<line> <name>")` marks a stub (phase 2 work).

Declarations (types and consts) without a marker are matched by their
flattened Rust name. The script exits non-zero when a Zig fn has no marker or
stub, has more than one, or a marker names a different fn than the Zig line.
"""

import os
import re
import sys
from collections import defaultdict

sys.path.insert(0, os.path.dirname(__file__))
from zig_outline import outline, snake, camel_part  # noqa: E402

FILES = ['Builder.zig', 'ir.zig', 'bitcode_writer.zig']
SRC = os.path.join(os.path.dirname(__file__), '..', 'src')

MARKER = re.compile(r'^\s*// zig: (\w+\.zig):(\d+) (\S+)\s*$')
STUB = re.compile(r'todo!\("port: (\w+\.zig):(\d+) (\S+)"\)')
ITEM = re.compile(
    r'^\s*(?:pub(?:\([^)]*\))?\s+)?(?:const\s+fn|fn|struct|enum|trait|type|const|impl|mod|static)\b'
)
FN = re.compile(r'^\s*(?:pub(?:\([^)]*\))?\s+)?(?:const\s+)?fn\s+(\w+)')
IMPL = re.compile(r'^(\s*)impl(?:<[^>]*>)?\s+(?:[\w:<>\', ]+\s+for\s+)?([\w:]+)')
NAMED_ITEM = re.compile(
    r'^\s*(?:pub(?:\([^)]*\))?\s+)?(?:struct|enum|trait|type|const|static)\s+(\w+)'
)
MACRO_ITEM = re.compile(r'^\s*(?:pub(?:\([^)]*\))?\s+)?(?:struct|enum)\s+(\w+)')


def rust_sources():
    for root, _, files in os.walk(SRC):
        for f in sorted(files):
            if f.endswith('.rs'):
                yield os.path.join(root, f)


def scan_rust():
    """Return (ported, stubs, names): ported/stubs map (file, line) to a list of
    (rust_path, rust_file, rust_line, zig_name); names is the set of item
    names declared anywhere."""
    ported = defaultdict(list)
    stubs = defaultdict(list)
    names = set()
    for path in rust_sources():
        rel = os.path.relpath(path, os.path.join(SRC, '..'))
        lines = open(path).read().split('\n')
        impl_stack = []  # (indent, owner)
        pending = []
        last_fn = None
        for i, line in enumerate(lines, 1):
            stripped = line.strip()
            ind = len(line) - len(line.lstrip(' '))
            while impl_stack and stripped == '}' and ind == impl_stack[-1][0]:
                impl_stack.pop()
            m = IMPL.match(line)
            if m and line.rstrip().endswith('{'):
                impl_stack.append((len(m.group(1)), m.group(2).split('::')[-1]))
            for nm in (NAMED_ITEM.match(line), MACRO_ITEM.match(line)):
                if nm:
                    names.add(nm.group(1))
            m = MARKER.match(line)
            if m:
                pending.append((m.group(1), int(m.group(2)), m.group(3)))
                continue
            fm = FN.match(line)
            if fm:
                owner = impl_stack[-1][1] if impl_stack else None
                last_fn = (f'{owner}::{fm.group(1)}' if owner else fm.group(1), i)
            if pending and not stripped.startswith(('#', '//')) and ITEM.match(line):
                if fm:
                    rust_path = last_fn[0]
                else:
                    nm = NAMED_ITEM.match(line)
                    rust_path = nm.group(1) if nm else stripped.split('{')[0].strip()
                for zf, zl, zn in pending:
                    ported[(zf, zl)].append((rust_path, rel, i, zn))
                pending = []
            if not stripped.startswith('//'):
                for m in STUB.finditer(line):
                    path_ = last_fn[0] if last_fn else '?'
                    stubs[(m.group(1), int(m.group(2)))].append((path_, rel, i, m.group(3)))
    return ported, stubs, names


def rust_decl_name(row):
    parts = row['path'].split('.')
    return ''.join(camel_part(p) for p in parts)


def rust_const_name(row):
    parts = row['path'].split('.')
    owner = ''.join(camel_part(p) for p in parts[:-1])
    const = re.sub(r'([a-z0-9])([A-Z])', r'\1_\2', parts[-1].strip('@"')).upper()
    const = re.sub(r'[^A-Z0-9_]+', '_', const).strip('_')
    return f'{owner}::{const}' if owner else const


def loose(name):
    return re.sub(r'[^a-z0-9]', '', name.lower())


def resolve_decl(r, names):
    """The Rust name of a type or const declaration, and whether it exists.

    Types (and `const X = SomeType` aliases) become flattened UpperCamel
    names; value consts become SCREAMING_SNAKE associated consts. Names are
    matched loosely (case and underscores) to allow lint-driven spellings such
    as `AttributeKindAttrKind` for `Attribute.Kind.ATTR_KIND`."""
    loose_names = {loose(n): n for n in names}
    type_name = rust_decl_name(r)
    const_name = rust_const_name(r)
    bare_const = const_name.split('::')[-1]
    if r['kind'] == 'type':
        candidates = [type_name]
    else:
        candidates = [const_name, type_name]
    for cand in candidates:
        bare = cand.split('::')[-1]
        if bare in names:
            return cand, 'ported'
        if loose(cand) in loose_names:
            return loose_names[loose(cand)], 'ported'
    if r['kind'] == 'const' and loose(bare_const) in loose_names:
        return loose_names[loose(bare_const)], 'ported'
    return candidates[0], 'CHECK'


def main():
    upstream = sys.argv[1]
    ported, stubs, names = scan_rust()
    errors = []
    rows = []
    counts = defaultdict(lambda: defaultdict(int))
    used = set()
    grep_counts = {}
    for zf in FILES:
        text = open(os.path.join(upstream, zf)).read()
        grep_counts[zf] = len(re.findall(r'^\s*(?:pub\s+)?(?:inline\s+)?fn\s', text, re.M))
        outlined = outline(os.path.join(upstream, zf))
        n_fns = sum(1 for r in outlined if r['kind'] == 'fn')
        if n_fns != grep_counts[zf]:
            errors.append(f'{zf}: outline found {n_fns} fns, grep found {grep_counts[zf]}')
        fn_lines = {r['line'] for r in outlined if r['kind'] == 'fn'}
        for r in outlined:
            key = (zf, r['line'])
            name = r['name'].strip('@"')
            if r['kind'] == 'fn':
                p = ported.get(key, [])
                s = stubs.get(key, [])
                used.add(key)
                for entry in p + s:
                    if entry[3] != name:
                        errors.append(f'{zf}:{r["line"]} {name}: marker names {entry[3]} ({entry[1]}:{entry[2]})')
                if len(p) + len(s) > 1:
                    errors.append(f'{zf}:{r["line"]} {name}: {len(p) + len(s)} markers/stubs')
                if p:
                    status, rust = 'ported', p[0][0]
                elif s:
                    status, rust = 'stub', s[0][0]
                elif r['in_fn']:
                    status, rust = f'in body of `{r["in_fn"]}`', ''
                else:
                    status, rust = 'MISSING', ''
                    errors.append(f'{zf}:{r["line"]} {r["path"]}: no Rust fn')
                kind = 'fn (local)' if r['in_fn'] and not (p or s) else 'fn'
                rows.append((zf, r['line'], r['path'], kind, rust, status))
                counts[zf][status if status in ('ported', 'stub', 'MISSING') else 'local'] += 1
                continue
            # Declarations: skip Zig imports and fn-local declarations.
            if r['in_fn']:
                continue
            if zf == 'Builder.zig' and r['line'] <= 14:
                continue
            if zf != 'Builder.zig' and r['kind'] == 'const' and re.match(r'(std|Builder|bitcode_writer|AbbrevOp)$', name):
                continue
            p = ported.get(key, [])
            s = stubs.get(key, [])
            used.add(key)
            if s:
                status, rust = 'stub', s[0][0]
            elif p:
                status, rust = 'ported', p[0][0]
            elif r['kind'] == 'const' and re.match(r'@This\(\)', r['rhs']):
                status, rust = 'n/a (`@This()` alias)', ''
            else:
                rust, status = resolve_decl(r, names)
            rows.append((zf, r['line'], r['path'], r['kind'], rust, status))
            counts[zf]['decl ' + status] += 1
    for key, entries in list(ported.items()) + list(stubs.items()):
        if key not in used:
            for e in entries:
                errors.append(f'{key[0]}:{key[1]} {e[3]}: marker/stub at {e[1]}:{e[2]} matches no Zig fn or decl')

    out = []
    w = out.append
    w('# Port inventory\n\n')
    w('Generated by `scripts/port_inventory.py` from the upstream Zig sources and\n')
    w('the Rust sources. Do not edit by hand.\n\n')
    w('- **ported**: fully ported (Rust item carries `// zig: <file>:<line> <name>`,\n')
    w('  or, for declarations, the flattened Rust name exists).\n')
    w('- **stub**: body is `todo!("port: <file>:<line> <name>")`; phase 2 fills it in.\n')
    w('- **in body of `f`**: a fn local to another fn\'s body (a local adapter or\n')
    w('  helper struct); it is ported together with `f`.\n\n')
    w('## Summary\n\n')
    w('| File | fns ported | fns stubbed | local fns | decls ported | decls stubbed | decls to check |\n')
    w('|---|---|---|---|---|---|---|\n')
    tot = defaultdict(int)
    for zf in FILES:
        c = counts[zf]
        vals = [c['ported'], c['stub'], c['local'], c['decl ported'], c['decl stub'], c['decl CHECK']]
        for k, v in zip(['p', 's', 'l', 'dp', 'ds', 'dc'], vals):
            tot[k] += v
        w(f'| `{zf}` | ' + ' | '.join(str(v) for v in vals) + ' |\n')
    w('| **total** | ' + ' | '.join(str(tot[k]) for k in ['p', 's', 'l', 'dp', 'ds', 'dc']) + ' |\n\n')
    w('Cross-check: `fn` declarations found by `grep` in the Zig sources: ')
    w(', '.join(f'`{zf}` {grep_counts[zf]}' for zf in FILES))
    w(f' (total {sum(grep_counts.values())}); fns ported + stubbed + local: ')
    w(f'{tot["p"] + tot["s"] + tot["l"]}.\n\n')
    if errors:
        w('## Problems\n\n')
        for e in errors:
            w(f'- {e}\n')
        w('\n')
    w('## Items\n\n')
    w('| File | Line | Zig name | Kind | Rust path | Status |\n')
    w('|---|---|---|---|---|---|\n')
    for zf, line, path, kind, rust, status in rows:
        rust_cell = f'`{rust}`' if rust else ''
        w(f'| `{zf}` | {line} | `{path}` | {kind} | {rust_cell} | {status} |\n')
    sys.stdout.write(''.join(out))
    for e in errors:
        print(e, file=sys.stderr)
    sys.exit(1 if errors else 0)


if __name__ == '__main__':
    main()
