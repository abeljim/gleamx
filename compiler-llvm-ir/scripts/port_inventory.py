#!/usr/bin/env python3
"""Generate PORT_INVENTORY.md: every Zig fn and decl of the upstream sources
and of the Roc additions in the oracle reference, its Rust path, and its port
status.

Usage (from compiler-llvm-ir/):

    python3 scripts/port_inventory.py ../../tools/upstream oracle/reference > PORT_INVENTORY.md

Status comes from the Rust sources:
- `// zig: <File>.zig:<line> <name>` before an item marks a fully ported fn or
  decl of upstream (line numbers in the upstream file);
- `// zig: reference/<File>.zig:<line> <name> (Roc addition...)` marks Roc's
  additions (line numbers in `oracle/reference/<File>.zig`). Before an item it
  marks the port of a fn or decl that only the reference has; anywhere else
  (a field, a match arm, a statement in a fn body) it marks a hunk Roc added
  to an upstream item, and `<name>` is that item or the added field or tag;
  `(gleamx fix)` in place of `(Roc addition...)` marks the same for a fix
  made in the reference (see "gleamx fixes" in `UPSTREAM.md`);
- `todo!("port: <File>.zig:<line> <name>")` marks a stub.

Declarations (types and consts) without a marker are matched by their
flattened Rust name. The script exits non-zero when a Zig fn has no marker or
stub, has more than one, a marker names a different fn than the Zig line, or
a reference marker does not point into the item it names.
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
REF_MARKER = re.compile(r'^\s*// zig: reference/(\w+\.zig):(\d+) (\S+) \((?:Roc addition|gleamx fix)[^)]*\)\s*$')
MACRO_LINE = re.compile(r'^\s*crate::\w+!\s*[{(]')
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
    """Return (ported, stubs, names, ref_items, ref_hunks): ported/stubs map
    (file, line) to a list of (rust_path, rust_file, rust_line, zig_name);
    names is the set of item names declared anywhere; ref_items maps
    (file, reference line) to the same tuples for reference markers before an
    item, and ref_hunks lists (file, reference line, zig_name, rust_file,
    rust_line) for the other reference markers."""
    ported = defaultdict(list)
    stubs = defaultdict(list)
    names = set()
    ref_items = defaultdict(list)
    ref_hunks = []
    for path in rust_sources():
        rel = os.path.relpath(path, os.path.join(SRC, '..'))
        lines = open(path).read().split('\n')
        impl_stack = []  # (indent, owner)
        pending = []
        ref_pending = []  # reference markers waiting for the next code line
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
            m = REF_MARKER.match(line)
            if m:
                ref_pending.append((m.group(1), int(m.group(2)), m.group(3), i))
                continue
            if ref_pending and stripped and not stripped.startswith(('#', '//')):
                if ITEM.match(line) or MACRO_LINE.match(line):
                    # Kept until the item itself (past a macro invocation line).
                    if ITEM.match(line):
                        fm_ = FN.match(line)
                        if fm_:
                            owner = impl_stack[-1][1] if impl_stack else None
                            rust_path = f'{owner}::{fm_.group(1)}' if owner else fm_.group(1)
                        else:
                            nm = NAMED_ITEM.match(line)
                            rust_path = nm.group(1) if nm else stripped.split('{')[0].strip()
                        for zf, zl, zn, _ in ref_pending:
                            ref_items[(zf, zl)].append((rust_path, rel, i, zn))
                        ref_pending = []
                else:
                    for zf, zl, zn, mi in ref_pending:
                        ref_hunks.append((zf, zl, zn, rel, mi))
                    ref_pending = []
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
    return ported, stubs, names, ref_items, ref_hunks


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


def names_match(marker_name, row):
    name = row['name'].strip('@"')
    path = '.'.join(p.strip('@"') for p in row['path'].split('.'))
    return marker_name in (name, path) or path.endswith('.' + marker_name)


def check_reference(reference, upstream, ref_items, ref_hunks, names, errors):
    """Rows for the reference-only fns and decls, and the hunk rows."""
    rows = []
    hunk_rows = []
    counts = defaultdict(int)
    for zf in FILES:
        ref_rows = outline(os.path.join(reference, zf))
        up_paths = {(r['kind'] == 'fn', r['path'], r['in_fn'])
                    for r in outline(os.path.join(upstream, zf))}
        by_line = {r['line']: r for r in ref_rows}
        ref_lines = open(os.path.join(reference, zf)).read().split('\n')
        new_rows = [r for r in ref_rows
                    if (r['kind'] == 'fn', r['path'], r['in_fn']) not in up_paths
                    and not (r['kind'] != 'fn' and r['in_fn'])]
        new_lines = {r['line'] for r in new_rows}
        for r in new_rows:
            key = (zf, r['line'])
            name = r['name'].strip('@"')
            entries = ref_items.get(key, [])
            for entry in entries:
                if not names_match(entry[3], r):
                    errors.append(f'reference/{zf}:{r["line"]} {name}: marker names {entry[3]} ({entry[1]}:{entry[2]})')
            if r['kind'] == 'fn':
                if r['in_fn'] and not entries:
                    status, rust = f'in body of `{r["in_fn"]}`', ''
                    counts['local'] += 1
                elif len(entries) == 1:
                    status, rust = 'ported', entries[0][0]
                    counts['ported'] += 1
                else:
                    status, rust = 'MISSING' if not entries else 'DUPLICATE', ''
                    counts[status] += 1
                    errors.append(f'reference/{zf}:{r["line"]} {r["path"]}: {len(entries)} reference markers')
            else:
                if entries:
                    status, rust = 'ported', entries[0][0]
                else:
                    rust, status = resolve_decl(r, names)
                counts['decl ' + status] += 1
            rows.append((zf, r['line'], r['path'], r['kind'], rust, status))
        for key, entries in ref_items.items():
            if key[0] != zf or key[1] in new_lines:
                continue
            row = by_line.get(key[1])
            for entry in entries:
                if row is None or not names_match(entry[3], row):
                    errors.append(f'reference/{zf}:{key[1]} {entry[3]}: item marker at {entry[1]}:{entry[2]} matches no reference fn or decl')
                else:
                    hunk_rows.append((zf, key[1], entry[3], f'{entry[1]}:{entry[2]}', f'`{entry[0]}`'))
        for hzf, line, name, rust_file, rust_line in ref_hunks:
            if hzf != zf:
                continue
            last = name.split('.')[-1].strip('@"')
            in_item = any(r['line'] <= line <= r['end'] and names_match(name, r) for r in ref_rows)
            on_line = 0 < line <= len(ref_lines) and last in ref_lines[line - 1]
            if not (in_item or on_line):
                errors.append(f'reference/{zf}:{line} {name}: hunk marker at {rust_file}:{rust_line} is neither in `{name}` nor on a line naming `{last}`')
            hunk_rows.append((zf, line, name, f'{rust_file}:{rust_line}', ''))
    counts['hunks'] = len(hunk_rows)
    return rows, sorted(hunk_rows), counts


def main():
    upstream = sys.argv[1]
    reference = sys.argv[2] if len(sys.argv) > 2 else None
    ported, stubs, names, ref_items, ref_hunks = scan_rust()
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

    ref_rows, hunk_rows, ref_counts = [], [], defaultdict(int)
    if reference:
        ref_rows, hunk_rows, ref_counts = check_reference(reference, upstream, ref_items, ref_hunks, names, errors)

    out = []
    w = out.append
    w('# Port inventory\n\n')
    w('Generated by `scripts/port_inventory.py` from the upstream Zig sources, the\n')
    w('Roc additions and gleamx fixes in `oracle/reference/`, and the Rust sources.\n')
    w('Do not edit by hand.\n\n')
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
    if reference:
        c = ref_counts
        w('Roc additions and gleamx fixes (`oracle/reference/`, see `UPSTREAM.md`): ')
        w(f'{c["ported"]} reference-only fns ported, {c["MISSING"] + c["DUPLICATE"]} missing, ')
        w(f'{c["local"]} local; {c["decl ported"]} reference-only decls ported, ')
        w(f'{c["decl CHECK"]} to check; {c["hunks"]} marked hunks in upstream items.\n\n')
    w('Cross-check: `fn` declarations found by `grep` in the Zig sources: ')
    w(', '.join(f'`{zf}` {grep_counts[zf]}' for zf in FILES))
    w(f' (total {sum(grep_counts.values())}); fns ported + stubbed + local: ')
    w(f'{tot["p"] + tot["s"] + tot["l"]}.\n\n')
    if errors:
        w('## Problems\n\n')
        for e in errors:
            w(f'- {e}\n')
        w('\n')
    if reference:
        w('## Roc additions and gleamx fixes\n\n')
        w('Fns and decls only the reference has (line numbers in `oracle/reference/`):\n\n')
        w('| File | Line | Zig name | Kind | Rust path | Status |\n')
        w('|---|---|---|---|---|---|\n')
        for zf, line, path, kind, rust, status in ref_rows:
            rust_cell = f'`{rust}`' if rust else ''
            w(f'| `reference/{zf}` | {line} | `{path}` | {kind} | {rust_cell} | {status} |\n')
        w('\nRoc and gleamx hunks in upstream items, by reference line:\n\n')
        w('| File | Line | Zig item | Rust marker | Rust item |\n')
        w('|---|---|---|---|---|\n')
        for zf, line, name, where, rust in hunk_rows:
            w(f'| `reference/{zf}` | {line} | `{name}` | `{where}` | {rust} |\n')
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
