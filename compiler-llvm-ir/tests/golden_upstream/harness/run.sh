#!/usr/bin/env bash
# Zig 0.17.1 (upstream std.zig.llvm.Builder) harnesses for `Builder::to_bitcode`.
#
#   run.sh goldens          rewrite tests/golden_upstream/bc_*.{bc,ll}
#                           (used by the `bc_*` unit tests in builder/bitcode.rs)
#   run.sh diff <out dir>   build the oracle cases ($ORACLE_CASES, default
#                           oracle/cases), adapted to upstream by
#                           patch_cases.py, plus extra.zig, writing <case>.bc and
#                           <case>.dump; then run
#                           TOBITCODE_DIFF_DIR=<out dir> cargo test -p compiler-llvm-ir \
#                             upstream_dumps -- --ignored
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
crate="$(cd "$here/../../.." && pwd)"
repo="$(dirname "$crate")"
zig="${ZIG:-$(dirname "$repo")/tools/zig/zig}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

case "${1:-}" in
goldens)
    "$zig" build-exe "$here/goldens.zig" -O Debug --cache-dir "$work/cache" \
        --global-cache-dir "$work/cache" -femit-bin="$work/goldens"
    "$work/goldens" "$crate/tests/golden_upstream"
    ;;
diff)
    out="$(realpath -m "$2")"
    mkdir -p "$work/cases"
    cp "${ORACLE_CASES:-$crate/oracle/cases}"/*.zig "$work/cases/"
    cp "$here/common.zig" "$here/extra.zig" "$work/cases/"
    cp "$here/diff_main.zig" "$work/main.zig"
    # Cases using Roc-only APIs (comdats, allocaInEntry, openPhi, the
    # lifetime intrinsics) or `nanConst`/`nanValue`, which does not compile
    # upstream (`@splat` of an f64 for ppc_fp128).
    python3 "$here/patch_cases.py" "$work/cases" \
        module_comdat_any module_comdat_exactmatch module_comdat_largest \
        module_comdat_nodeduplicate module_comdat_samesize module_comdat_groups \
        combined_program combined_program_stripped \
        constants_bfloat constants_fp_generic constants_half constants_ppc_fp128 \
        constants_values inst_alloca inst_alloca_in_entry inst_open_phi \
        inst_phi_fast intrinsics_declare_all intrinsics_mem intrinsics_misc
    "$zig" build-exe "$work/main.zig" -O Debug --cache-dir "$work/cache" \
        --global-cache-dir "$work/cache" -femit-bin="$work/harness"
    rm -rf "$out"
    # Some upstream cases leak; the leak reports are noise.
    "$work/harness" "$out" 2>/dev/null || true
    test -f "$out/cases.txt"
    echo "wrote $(wc -l <"$out/cases.txt") cases to $out"
    ;;
*)
    echo "usage: $0 goldens | diff <out dir>" >&2
    exit 2
    ;;
esac
