#!/usr/bin/env python3
"""Check (or renumber) the reference line citations in UPSTREAM.md.

Usage (from compiler-llvm-ir/):

    python3 scripts/check_reference_citations.py [--old DIR] [FILE...]

FILE defaults to UPSTREAM.md. A citation is written

    `<File>.zig:<line> <anchor>`

(in backticks), for a line of `oracle/reference/<File>.zig`, like the
`// zig: reference/...` markers in the Rust sources. `<anchor>` names what the
line belongs to, and the script checks it against the current reference:

- the line lies inside the fn or declaration `<anchor>` (a dotted path such
  as `WipFunction.finish`, matched on its trailing components: `finish`,
  `WipFunction.finish` or `Builder.WipFunction.finish` all name it); or
- the line declares the field, enum tag or constant `<last>` of
  `<prefix>.<last>`, inside the declaration `<prefix>` (or at the top level
  of the file when there is no prefix), e.g. `Options.triple` or `comdats`.

Without `--old`, the script only checks and exits non-zero on a citation that
does not hold, printing, when the anchor is a fn or declaration, where it
starts now.

With `--old DIR` (a copy of the reference before an edit, as for
`scripts/renumber_reference_markers.py`), each citation is first moved along
with its line: the line is mapped from `DIR/<File>.zig` to the current file
through the unchanged lines between them (difflib), and FILE is rewritten. A
citation on a changed line is reported and left alone; fix it by hand. The
result is then checked as above.

    git show HEAD:compiler-llvm-ir/oracle/reference/Builder.zig > /tmp/old/Builder.zig
    python3 scripts/check_reference_citations.py --old /tmp/old
"""

import difflib
import os
import re
import sys

sys.path.insert(0, os.path.dirname(__file__))
from zig_outline import outline  # noqa: E402

CRATE = os.path.join(os.path.dirname(__file__), '..')
REFERENCE = os.path.join(CRATE, 'oracle', 'reference')
CITATION = re.compile(r'`((?:Builder|ir|bitcode_writer)\.zig):(\d+) ([^`\s]+)`')


def split_anchor(anchor):
    """Split a dotted anchor, keeping `@"..."` components whole."""
    return re.findall(r'@"[^"]*"|[^.]+', anchor)


def path_matches(path, parts):
    """Whether a Zig item path ends with the anchor components `parts`."""
    item = split_anchor(path)
    return len(parts) <= len(item) and item[len(item) - len(parts):] == parts


def declares(text, name):
    """Whether a source line declares the field, enum tag or constant `name`."""
    name = re.escape(name)
    return re.match(rf'\s*(?:pub\s+)?(?:const\s+|var\s+|fn\s+)?{name}\s*(?:[:,=(]|$)', text) is not None


class Reference:
    def __init__(self, directory):
        self.directory = directory
        self.files = {}

    def get(self, zig_file):
        if zig_file not in self.files:
            path = os.path.join(self.directory, zig_file)
            self.files[zig_file] = (outline(path), open(path).read().split('\n'))
        return self.files[zig_file]

    def check(self, zig_file, line, anchor):
        """None when the citation holds, else a message."""
        rows, lines = self.get(zig_file)
        if not 0 < line <= len(lines):
            return f'line {line} is past the end of {zig_file}'
        parts = split_anchor(anchor)
        inside = [r for r in rows if r['line'] <= line <= r['end']]
        if any(path_matches(r['path'], parts) for r in inside):
            return None
        prefix, last = parts[:-1], parts[-1]
        if declares(lines[line - 1], last) and (
            not prefix or any(path_matches(r['path'], prefix) for r in inside)
        ):
            return None
        starts = [r['line'] for r in rows if path_matches(r['path'], parts)]
        hint = f' (`{anchor}` starts at {", ".join(map(str, starts))})' if starts else ''
        return f'line {line} is not in or declaring `{anchor}`{hint}: {lines[line - 1].strip()}'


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
    args = sys.argv[1:]
    old_dir = None
    if args[:1] == ['--old']:
        old_dir, args = args[1], args[2:]
    files = args or [os.path.join(CRATE, 'UPSTREAM.md')]
    reference = Reference(REFERENCE)
    maps = {}
    failed = False
    count = 0
    for path in files:
        text = open(path).read()
        if old_dir:
            def renumber(m):
                nonlocal failed
                zig_file, line, anchor = m.group(1), int(m.group(2)), m.group(3)
                if zig_file not in maps:
                    maps[zig_file] = line_map(os.path.join(old_dir, zig_file),
                                              os.path.join(REFERENCE, zig_file))
                new_line = maps[zig_file].get(line)
                if new_line is None:
                    print(f'{path}: `{zig_file}:{line} {anchor}` is on a changed line', file=sys.stderr)
                    failed = True
                    return m.group(0)
                return f'`{zig_file}:{new_line} {anchor}`'
            new_text = CITATION.sub(renumber, text)
            if new_text != text:
                open(path, 'w').write(new_text)
                text = new_text
        for number, source_line in enumerate(text.split('\n'), 1):
            for m in CITATION.finditer(source_line):
                count += 1
                error = reference.check(m.group(1), int(m.group(2)), m.group(3))
                if error:
                    print(f'{path}:{number}: `{m.group(0)[1:-1]}`: {error}', file=sys.stderr)
                    failed = True
    if count == 0:
        print('no citations found', file=sys.stderr)
        failed = True
    print(f'{count} citations checked', file=sys.stderr)
    sys.exit(1 if failed else 0)


if __name__ == '__main__':
    main()
