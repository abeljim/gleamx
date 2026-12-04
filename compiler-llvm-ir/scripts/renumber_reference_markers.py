#!/usr/bin/env python3
"""Renumber the `// zig: reference/<File>.zig:<line> ...` markers in src/
after `oracle/reference/<File>.zig` changed.

Usage (from compiler-llvm-ir/):

    git show HEAD:compiler-llvm-ir/oracle/reference/Builder.zig > /tmp/old/Builder.zig
    python3 scripts/renumber_reference_markers.py /tmp/old oracle/reference

Each marker's line is mapped from the old copy of the file to the new one
through the unchanged lines between them (difflib). A marker on a line that
changed is reported and left alone; fix it by hand. Files missing from the old
directory are skipped. Run `scripts/port_inventory.py` afterwards, and
`scripts/check_reference_citations.py --old /tmp/old` for the line citations
in UPSTREAM.md.
"""

import difflib
import os
import re
import sys

SRC = os.path.join(os.path.dirname(__file__), '..', 'src')
MARKER = re.compile(r'(// zig: reference/(\w+\.zig):)(\d+)( )')


def line_map(old_path, new_path):
    old = open(old_path).read().split('\n')
    new = open(new_path).read().split('\n')
    mapping = {}
    matcher = difflib.SequenceMatcher(None, old, new, autojunk=False)
    for tag, i1, i2, j1, _ in matcher.get_opcodes():
        if tag == 'equal':
            for k in range(i2 - i1):
                mapping[i1 + k + 1] = j1 + k + 1
    return mapping


def main():
    old_dir, new_dir = sys.argv[1], sys.argv[2]
    maps = {}
    failed = False
    for root, _, files in os.walk(SRC):
        for f in sorted(files):
            if not f.endswith('.rs'):
                continue
            path = os.path.join(root, f)
            text = open(path).read()

            def renumber(m):
                nonlocal failed
                zig_file, line = m.group(2), int(m.group(3))
                old_path = os.path.join(old_dir, zig_file)
                if not os.path.exists(old_path):
                    return m.group(0)
                if zig_file not in maps:
                    maps[zig_file] = line_map(old_path, os.path.join(new_dir, zig_file))
                new_line = maps[zig_file].get(line)
                if new_line is None:
                    print(f'{os.path.relpath(path)}: reference/{zig_file}:{line} is on a changed line',
                          file=sys.stderr)
                    failed = True
                    return m.group(0)
                return f'{m.group(1)}{new_line}{m.group(4)}'

            new_text = MARKER.sub(renumber, text)
            if new_text != text:
                open(path, 'w').write(new_text)
    sys.exit(1 if failed else 0)


if __name__ == '__main__':
    main()
