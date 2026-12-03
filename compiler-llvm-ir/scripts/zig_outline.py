#!/usr/bin/env python3
"""Outline a zig-fmt formatted Zig source file.

Prints one tab-separated row per container declaration (struct/enum/union),
function, and other `const` declaration:

    kind  line  end_line  zig_path  rust_name  in_fn

`zig_path` is the dotted container path (`Function.Instruction.Tag`),
`rust_name` is the flattened Rust name per PORTING.md (`FunctionInstructionTag`
for types, `snake_case` for functions), and `in_fn` is the enclosing function
path when the declaration is local to a function body (empty otherwise).

Nesting is recovered from zig fmt's 4-space indentation: a declaration at
indent N ends at the next line at indent N that is just `}` (or `};`/`},`),
so braces of multi-line parameter or return types (`}) T {`, `} {`) do not
end it.
"""

import re
import sys

DECL = re.compile(
    r'^(?P<ind>\s*)(?:pub\s+)?(?:(?P<inline>inline)\s+)?'
    r'(?:(?P<fn>fn)\s+(?P<fname>@"[^"]+"|\w+)\s*\('
    r'|(?P<const>const|var)\s+(?P<cname>@"[^"]+"|\w+)\s*(?::[^=]*)?=\s*(?P<rhs>.*))'
)
CONTAINER = re.compile(r'^(?:packed\s+|extern\s+)?(?:struct|enum|union|opaque)\b')
FIELD_TYPE = re.compile(r'^(?P<ind>\s*)(?P<name>@"[^"]+"|\w+):\s')


def snake(name: str) -> str:
    name = name.strip('@"')
    s = re.sub(r'([a-z0-9])([A-Z])', r'\1_\2', name)
    s = re.sub(r'([A-Z]+)([A-Z][a-z])', r'\1_\2', s)
    return re.sub(r'[^A-Za-z0-9]+', '_', s).lower()


def camel_part(name: str) -> str:
    name = name.strip('@"')
    parts = re.split(r'[^A-Za-z0-9]+', name)
    return ''.join(p[:1].upper() + p[1:] for p in parts if p)


def code_part(line: str) -> str:
    """Strip string/char literals and comments."""
    line = re.sub(r'"(?:\\.|[^"\\])*"', '""', line)
    line = re.sub(r"'(?:\\.|[^'\\])*'", "''", line)
    return line.split('//')[0]


def opens_scope(line: str) -> bool:
    """True when the declaration starting on this line continues past it."""
    code = code_part(line).rstrip()
    if code.endswith(';'):
        return False
    depth = code.count('{') - code.count('}')
    return depth > 0 or '{' not in code


def outline(path):
    lines = open(path).read().split('\n')
    # stack of (indent, kind, name, start_line)
    stack = []
    rows = []
    for i, line in enumerate(lines, 1):
        stripped = line.lstrip(' ')
        ind = len(line) - len(stripped)
        # close scopes
        closing = code_part(stripped).rstrip() in ('}', '};', '},', ');')
        while stack and closing and ind <= stack[-1][0]:
            top = stack.pop()
            top[4]['end'] = i
            if ind == top[0]:
                break
        m = DECL.match(line)
        if not m:
            continue
        if any(s[1] == 'other' for s in stack):
            continue
        fn_path = '.'.join(s[2] for s in stack if s[1] == 'fn')
        container_path = [s[2] for s in stack if s[1] == 'container']
        if m.group('fn'):
            name = m.group('fname')
            row = {'kind': 'fn', 'line': i, 'end': i, 'name': name,
                   'path': '.'.join(container_path + [name]), 'in_fn': fn_path,
                   'container': '.'.join(container_path), 'rhs': ''}
            rows.append(row)
            # body opens on this line or a later one; ends at matching '}' at same indent
            if opens_scope(line):
                # A comptime fn returning `type` (`fn BlockWriter(comptime T: type) type`)
                # is a generic container: its fns are methods, not locals.
                kind = 'container' if re.search(r'\)\s*type\s*\{$', code_part(line).rstrip()) else 'fn'
                stack.append((ind, kind, name, i, row))
            continue
        name = m.group('cname')
        rhs = m.group('rhs')
        is_container = bool(CONTAINER.match(rhs))
        kind = 'type' if is_container else 'const'
        row = {'kind': kind, 'line': i, 'end': i, 'name': name,
               'path': '.'.join(container_path + [name]), 'in_fn': fn_path,
               'container': '.'.join(container_path), 'rhs': rhs}
        rows.append(row)
        if is_container:
            if opens_scope(line):
                stack.append((ind, 'container', name, i, row))
        elif opens_scope(line):
            # multi-line initializer: skip its contents
            stack.append((ind, 'other', name, i, row))
    return rows


def main():
    path = sys.argv[1]
    for r in outline(path):
        parts = r['path'].split('.')
        if r['kind'] == 'fn':
            rust = snake(r['name'])
            owner = ''.join(camel_part(p) for p in parts[:-1])
            rust = (owner + '::' if owner else 'Builder::') + rust
        else:
            rust = ''.join(camel_part(p) for p in parts)
        print('\t'.join([r['kind'], str(r['line']), str(r['end']), r['path'], rust, r['in_fn']]))


if __name__ == '__main__':
    main()
