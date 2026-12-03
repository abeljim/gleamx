#!/usr/bin/env bash
# Harnesses for `Builder::to_bitcode` and `Builder::print` built on the
# reference builder (oracle/reference/Builder.zig: Zig 0.17.1 plus Roc's
# additions).
#
#   run.sh goldens          rewrite tests/golden_bitcode/bc_*.{bc,ll}
#                           (used by the `bc_*` unit tests in builder/bitcode.rs)
#   run.sh diff <out dir>   build the oracle cases ($ORACLE_CASES, default
#                           oracle/cases) plus extra.zig, writing <case>.dump
#                           (the builder state print and toBitcode read),
#                           <case>.ll and <case>.bc; then run
#                           TOBITCODE_DIFF_DIR=<out dir> cargo test -p compiler-llvm-ir \
#                             reference_dumps -- --ignored
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
crate="$(cd "$here/../../.." && pwd)"
repo="$(dirname "$crate")"
zig="${ZIG:-$(dirname "$repo")/tools/zig/zig}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# Zig imports must stay inside the root module's directory, so the harness,
# the reference builder and the cases are copied side by side.
mkdir -p "$work/reference"
cp "$crate"/oracle/reference/{Builder,ir,bitcode_writer}.zig "$work/reference/"

case "${1:-}" in
goldens)
    cp "$here/goldens.zig" "$work/goldens.zig"
    "$zig" build-exe "$work/goldens.zig" -O Debug --cache-dir "$work/cache" \
        --global-cache-dir "$work/cache" -femit-bin="$work/goldens"
    "$work/goldens" "$crate/tests/golden_bitcode"
    ;;
diff)
    out="$(realpath -m "$2")"
    mkdir -p "$work/cases"
    cp "${ORACLE_CASES:-$crate/oracle/cases}"/*.zig "$work/cases/"
    cp "$here/extra.zig" "$work/cases/"
    cp "$here/diff_main.zig" "$work/main.zig"
    "$zig" build-exe "$work/main.zig" -O Debug --cache-dir "$work/cache" \
        --global-cache-dir "$work/cache" -femit-bin="$work/harness"
    rm -rf "$out"
    "$work/harness" "$out"
    test -f "$out/cases.txt"
    echo "wrote $(wc -l <"$out/cases.txt") cases to $out"
    ;;
*)
    echo "usage: $0 goldens | diff <out dir>" >&2
    exit 2
    ;;
esac
