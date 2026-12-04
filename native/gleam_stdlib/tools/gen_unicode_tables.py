#!/usr/bin/env python3
"""Generates src/gleam_stdlib_unicode_tables.h, the Unicode tables of the
native gleam_stdlib (grapheme cluster properties and case mappings).

Usage:
    gen_unicode_tables.py [UCD_DIR]

UCD_DIR holds the Unicode Character Database 16.0.0 files
GraphemeBreakProperty.txt, emoji-data.txt, IndicSyllabicCategory.txt,
UnicodeData.txt and SpecialCasing.txt. Without it they are downloaded from
unicode.org into a temporary directory. Unicode 16.0.0 is the version of
OTP 28's unicode_util, whose behaviour the native target follows.

Like unicode_util, the tables take the consonants and linkers of rule GB9c
(Indic conjuncts) from Indic_Syllabic_Category Consonant and Virama, in every
script, not from the Indic_Conjunct_Break property of UAX #29, which only
covers six scripts.
"""

import os
import re
import sys
import tempfile
import urllib.request

VERSION = "16.0.0"
FILES = {
    "GraphemeBreakProperty.txt": "auxiliary/GraphemeBreakProperty.txt",
    "emoji-data.txt": "emoji/emoji-data.txt",
    "IndicSyllabicCategory.txt": "IndicSyllabicCategory.txt",
    "UnicodeData.txt": "UnicodeData.txt",
    "SpecialCasing.txt": "SpecialCasing.txt",
}
MAX_CP = 0x110000

# Grapheme_Cluster_Break values, in the order of the C enum.
GCB = [
    "Other", "CR", "LF", "Control", "Extend", "ZWJ", "Regional_Indicator",
    "Prepend", "SpacingMark", "L", "V", "T", "LV", "LVT",
]
EXT_PICT = 0x10
INDIC_CONSONANT = 0x20
INDIC_LINKER = 0x40

OUTPUT = os.path.join(
    os.path.dirname(os.path.abspath(__file__)), "..", "src",
    "gleam_stdlib_unicode_tables.h")


def fetch(directory):
    for name, path in FILES.items():
        url = f"https://www.unicode.org/Public/{VERSION}/ucd/{path}"
        with urllib.request.urlopen(url) as response:
            data = response.read()
        with open(os.path.join(directory, name), "wb") as file:
            file.write(data)


def read_ranges(path):
    """Yields (first, last, fields) for each data line of a UCD property
    file."""
    with open(path, encoding="utf-8") as file:
        for line in file:
            line = line.split("#", 1)[0].strip()
            if not line:
                continue
            fields = [field.strip() for field in line.split(";")]
            if ".." in fields[0]:
                first, last = fields[0].split("..")
            else:
                first = last = fields[0]
            yield int(first, 16), int(last, 16), fields[1:]


def check_version(ucd):
    """The files whose first line names their version must be VERSION's."""
    for name in ("GraphemeBreakProperty.txt", "IndicSyllabicCategory.txt",
                 "SpecialCasing.txt"):
        with open(os.path.join(ucd, name), encoding="utf-8") as file:
            first = file.readline()
        if f"-{VERSION}.txt" not in first:
            sys.exit(f"{name} is not from Unicode {VERSION}: {first.strip()}")


def grapheme_properties(ucd):
    props = [0] * MAX_CP
    for first, last, fields in read_ranges(os.path.join(ucd, "GraphemeBreakProperty.txt")):
        value = GCB.index(fields[0])
        for cp in range(first, last + 1):
            props[cp] = value
    for first, last, fields in read_ranges(os.path.join(ucd, "emoji-data.txt")):
        if fields[0] == "Extended_Pictographic":
            for cp in range(first, last + 1):
                props[cp] |= EXT_PICT
    for first, last, fields in read_ranges(os.path.join(ucd, "IndicSyllabicCategory.txt")):
        if fields[0] in ("Consonant", "Virama"):
            flag = INDIC_CONSONANT if fields[0] == "Consonant" else INDIC_LINKER
            for cp in range(first, last + 1):
                props[cp] |= flag
    return props


# The Hangul syllables U+AC00..U+D7A3 are LV when (cp - 0xAC00) % 28 == 0,
# else LVT: the C code computes that, so the table need not hold them.
HANGUL_FIRST = 0xAC00
HANGUL_LAST = 0xD7A3
# Above plane 1, only U+E0000..U+E0FFF (tags, variation selectors, controls)
# have properties: the table holds planes 0 and 1, then that range.
PLANE_14_FIRST = 0xE0000
PLANE_14_LAST = 0xE0FFF
PROPS_FOLDED_LIMIT = 0x20000 + (PLANE_14_LAST - PLANE_14_FIRST + 1)


def fold_props(props):
    for cp in range(HANGUL_FIRST, HANGUL_LAST + 1):
        expected = GCB.index("LV" if (cp - HANGUL_FIRST) % 28 == 0 else "LVT")
        assert props[cp] == expected, hex(cp)
    for cp in range(0x20000, MAX_CP):
        assert props[cp] == 0 or PLANE_14_FIRST <= cp <= PLANE_14_LAST, hex(cp)
    folded = props[:0x20000] + props[PLANE_14_FIRST:PLANE_14_LAST + 1]
    for cp in range(HANGUL_FIRST, HANGUL_LAST + 1):
        folded[cp] = 0
    return folded


def case_mappings(ucd):
    """The full uppercase and lowercase mappings (lists of code points) of
    every code point that has one: UnicodeData's simple mappings, replaced by
    SpecialCasing's unconditional ones. Conditional (language or context
    dependent) mappings are not used, like in OTP's unicode_util."""
    upper = {}
    lower = {}
    with open(os.path.join(ucd, "UnicodeData.txt"), encoding="utf-8") as file:
        for line in file:
            fields = line.rstrip("\n").split(";")
            cp = int(fields[0], 16)
            if fields[12]:
                upper[cp] = [int(fields[12], 16)]
            if fields[13]:
                lower[cp] = [int(fields[13], 16)]
    with open(os.path.join(ucd, "SpecialCasing.txt"), encoding="utf-8") as file:
        for line in file:
            line = line.split("#", 1)[0].strip()
            if not line:
                continue
            fields = [field.strip() for field in line.split(";")]
            if len(fields) > 4 and fields[4]:
                continue  # conditional
            cp = int(fields[0], 16)
            lower[cp] = [int(x, 16) for x in fields[1].split()]
            upper[cp] = [int(x, 16) for x in fields[3].split()]
    for mapping in (upper, lower):
        for cp in [cp for cp, to in mapping.items() if to == [cp]]:
            del mapping[cp]
    return upper, lower


def two_stage(values, limit):
    """Splits values[0:limit] into blocks, sharing equal ones, choosing the
    block size giving the smallest tables. Returns (shift, index, blocks)."""
    best = None
    for shift in range(4, 11):
        size = 1 << shift
        padded = values[:limit] + [0] * (-limit % size)
        seen = {}
        index = []
        blocks = []
        for start in range(0, len(padded), size):
            block = tuple(padded[start:start + size])
            if block not in seen:
                seen[block] = len(blocks)
                blocks.append(block)
            index.append(seen[block])
        index_bytes = 1 if len(blocks) <= 256 else 2
        total = len(index) * index_bytes + len(blocks) * size
        if best is None or total < best[0]:
            best = (total, shift, index, blocks)
    return best[1:]


def c_array(ctype, name, values, per_line=16):
    lines = [f"static const {ctype} {name}[{len(values)}] = {{"]
    for start in range(0, len(values), per_line):
        chunk = values[start:start + per_line]
        lines.append("  " + ", ".join(str(v) for v in chunk) + ",")
    lines.append("};")
    return "\n".join(lines)


def emit_two_stage(out, prefix, values, limit):
    shift, index, blocks = two_stage(values, limit)
    index_type = "uint8_t" if len(blocks) <= 256 else "uint16_t"
    out.append(f"#define {prefix.upper()}_SHIFT {shift}")
    out.append(f"#define {prefix.upper()}_LIMIT 0x{len(index) << shift:X}")
    out.append(c_array(index_type, f"{prefix}_index", index))
    out.append(c_array("uint8_t", f"{prefix}_blocks", [v for b in blocks for v in b]))


def emit_case(out, name, mapping):
    """A mapping is stored as a kind per code point (0: unchanged), a kind
    being a delta (one code point) or a sequence of 2 or 3 code points."""
    kinds = [(0, (0, 0, 0))]
    kind_of = {}
    values = [0] * MAX_CP
    for cp, to in sorted(mapping.items()):
        if len(to) == 1:
            key = (1, (to[0] - cp, 0, 0))
        else:
            assert 2 <= len(to) <= 3
            key = (len(to), tuple(to + [0] * (3 - len(to))))
        if key not in kind_of:
            kind_of[key] = len(kinds)
            kinds.append(key)
        values[cp] = kind_of[key]
    assert len(kinds) <= 256, f"{name}: {len(kinds)} kinds"
    limit = max(mapping) + 1
    emit_two_stage(out, f"gleam_unicode_{name}", values, limit)
    out.append(f"static const gleam_unicode_case_kind gleam_unicode_{name}_kinds[{len(kinds)}] = {{")
    for length, cps in kinds:
        out.append(f"  {{{length}, {{{cps[0]}, {cps[1]}, {cps[2]}}}}},")
    out.append("};")


def main():
    if len(sys.argv) > 1:
        ucd = sys.argv[1]
        generate(ucd)
    else:
        with tempfile.TemporaryDirectory() as ucd:
            fetch(ucd)
            generate(ucd)


def generate(ucd):
    check_version(ucd)
    props = grapheme_properties(ucd)
    upper, lower = case_mappings(ucd)

    out = [
        "/* Generated by tools/gen_unicode_tables.py from the Unicode Character",
        f" * Database {VERSION}. Do not edit. Included by gleam_stdlib_unicode.c only.",
        " *",
        " * gleam_unicode_props: per code point, the Grapheme_Cluster_Break value",
        " * (GLEAM_GCB_*) in the low 4 bits, GLEAM_UNICODE_EXT_PICT for",
        " * Extended_Pictographic, GLEAM_UNICODE_INDIC_CONSONANT and",
        " * GLEAM_UNICODE_INDIC_LINKER for Indic_Syllabic_Category Consonant and",
        " * Virama (the consonants and linkers of GB9c in OTP's unicode_util).",
        " * gleam_unicode_upper/lower: per code point, an index into the _kinds",
        " * array (0: unchanged).",
        " *",
        " * Each table is in two stages: value(cp) =",
        " *   blocks[(index[cp >> SHIFT] << SHIFT) + (cp & ((1 << SHIFT) - 1))]",
        " * for cp below LIMIT, 0 above. The props table is indexed by cp for planes",
        f" * 0 and 1 and by cp - 0x{PLANE_14_FIRST:X} + 0x20000 for U+{PLANE_14_FIRST:X}..U+{PLANE_14_LAST:X}",
        " * (no other code point above plane 1 has properties), and holds 0 for the",
        f" * Hangul syllables U+{HANGUL_FIRST:X}..U+{HANGUL_LAST:X}, which are LV when",
        " * (cp - 0xAC00) % 28 == 0 and LVT otherwise. */",
        "",
        "#define GLEAM_UNICODE_EXT_PICT 0x%X" % EXT_PICT,
        "#define GLEAM_UNICODE_INDIC_CONSONANT 0x%X" % INDIC_CONSONANT,
        "#define GLEAM_UNICODE_INDIC_LINKER 0x%X" % INDIC_LINKER,
        "enum {",
    ]
    for i, value in enumerate(GCB):
        c_name = re.sub(r"[^A-Z]", "_", value.upper())
        out.append(f"  GLEAM_GCB_{c_name} = {i},")
    out.append("};")
    out.append("")
    out.append("typedef struct {")
    out.append("  uint8_t length;    /* 0: unchanged, 1: delta, 2 or 3: code points */")
    out.append("  int32_t cps[3];    /* the delta, or the code points */")
    out.append("} gleam_unicode_case_kind;")
    out.append("")
    emit_two_stage(out, "gleam_unicode_props", fold_props(props), PROPS_FOLDED_LIMIT)
    out.append("")
    emit_case(out, "upper", upper)
    out.append("")
    emit_case(out, "lower", lower)
    out.append("")
    with open(OUTPUT, "w", encoding="utf-8") as file:
        file.write("\n".join(out))


if __name__ == "__main__":
    main()
