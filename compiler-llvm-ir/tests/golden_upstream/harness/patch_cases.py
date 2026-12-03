"""Adapts copies of the oracle cases (written for the Roc-merged reference
Builder) to Zig 0.17.1's own std.zig.llvm.Builder: drops the Roc-only init
options and removes the named cases, which use Roc-only APIs or upstream APIs
that do not compile.

Usage: patch_cases.py <cases dir> <case to drop>...
"""
import os
import re
import sys

cases_dir = sys.argv[1]
drop = set(sys.argv[2:])

for name in os.listdir(cases_dir):
    if name in ("common.zig", "extra.zig"):
        continue
    path = os.path.join(cases_dir, name)
    s = open(path).read()
    s = s.replace('@import("../reference/Builder.zig")', '@import("std").zig.llvm.Builder')
    s = re.sub(r'^(\s*)\.triple = [^\n]*,\n', r'\1.target = &common.the_target,\n', s, flags=re.M)
    s = re.sub(r'^\s*\.data_layout = [^\n]*,\n', '', s, flags=re.M)
    s = re.sub(r'^\s*\.dwarf_source_language = [^\n]*,\n', '', s, flags=re.M)
    # Remove the dropped cases, with their doc comments.
    out = []
    lines = s.split('\n')
    i = 0
    while i < len(lines):
        m = re.match(r'pub fn (\w+)\(', lines[i])
        if m and m.group(1) in drop:
            while out and out[-1].startswith('///'):
                out.pop()
            while lines[i] != '}':
                i += 1
            i += 1
            continue
        out.append(lines[i])
        i += 1
    open(path, 'w').write('\n'.join(out))
