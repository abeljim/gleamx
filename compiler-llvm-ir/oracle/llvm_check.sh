#!/usr/bin/env bash
# Validate the golden files in compiler-llvm-ir/tests/golden/ with LLVM 22.
#
# For every <case>.ll / <case>.bc pair:
#   1. llvm-as  <case>.ll                      (the text parses)
#   2. llvm-dis <case>.bc                      (the bitcode reads)
#   3. opt -passes=verify on both              (the module verifies)
#   4. llvm-bcanalyzer -dump <case>.bc         (the bitstream is well formed)
#   5. disassembly of <case>.bc == disassembly of llvm-as(<case>.ll)
#      (text and bitcode agree), after normalising what legitimately differs:
#      the `; ModuleID` line, the source_filename LLVM invents from the input
#      path when the module sets none, and local value names (discarded on
#      both sides with `opt -discard-value-names`, because the reference
#      bitcode writer only emits basic-block names; see UPSTREAM.md)
#
# Cases listed in oracle/known_failures.txt are reference-builder bugs
# documented in UPSTREAM.md; they are reported as XFAIL (or XPASS if they
# start passing) and do not fail the run. Anything else that fails does.
#
# Usage: oracle/llvm_check.sh [case...]
# Runs inside `nix shell nixpkgs#llvmPackages_22.llvm` unless llvm-as is
# already on PATH and reports version 22.
set -uo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
golden="$(dirname "$here")/tests/golden"

if ! llvm-as --version 2>/dev/null | grep -q 'LLVM version 22\.'; then
    exec nix shell nixpkgs#llvmPackages_22.llvm -c "$0" "$@"
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

declare -A known
if [ -f "$here/known_failures.txt" ]; then
    while read -r name _; do
        case "$name" in ''|'#'*) continue ;; esac
        known[$name]=1
    done < "$here/known_failures.txt"
fi

if [ "$#" -gt 0 ]; then
    names=("$@")
else
    names=()
    while read -r name; do
        case "$name" in ''|'#'*) continue ;; esac
        names+=("$name")
    done < "$here/cases.txt"
fi

# Re-print a module with local value names discarded: the reference bitcode
# writer only records basic-block names in function value symbol tables (an
# upstream TODO), so instruction and argument names exist only in the text.
# Then drop the ModuleID line and the source_filename LLVM invents from the
# input path when the module has none.
normalise() {
    opt -S -discard-value-names -passes=verify "$1" -o - |
        grep -v '^; ModuleID = ' |
        sed -E 's#^source_filename = ".*/[^/"]+\.(ll|bc)"$#source_filename = <input path>#'
}

pass=0 fail=0 xfail=0 xpass=0
failed=()
for name in "${names[@]}"; do
    ll="$golden/$name.ll"
    bc="$golden/$name.bc"
    w="$work/$name"
    mkdir -p "$w"
    err=""
    if [ ! -f "$ll" ] || [ ! -f "$bc" ]; then
        err="missing golden files"
    elif ! llvm-as "$ll" -o "$w/from_ll.bc" 2>"$w/err"; then
        err="llvm-as: $(head -c 2000 "$w/err")"
    elif ! llvm-dis "$bc" -o "$w/from_bc.ll" 2>"$w/err"; then
        err="llvm-dis: $(head -c 2000 "$w/err")"
    elif ! opt -passes=verify -disable-output "$ll" 2>"$w/err"; then
        err="opt verify (.ll): $(head -c 2000 "$w/err")"
    elif ! opt -passes=verify -disable-output "$bc" 2>"$w/err"; then
        err="opt verify (.bc): $(head -c 2000 "$w/err")"
    elif ! llvm-bcanalyzer -dump "$bc" >"$w/bcanalyzer.txt" 2>"$w/err"; then
        err="llvm-bcanalyzer: $(head -c 2000 "$w/err")"
    elif ! cp "$bc" "$w/from_bc.bc" ||
        ! diff -u <(normalise "$w/from_ll.bc") <(normalise "$w/from_bc.bc") >"$w/diff"; then
        err="text and bitcode disagree:
$(head -c 4000 "$w/diff")"
    fi

    if [ -z "$err" ]; then
        if [ -n "${known[$name]:-}" ]; then
            echo "XPASS $name (listed in known_failures.txt)"
            xpass=$((xpass + 1))
        else
            pass=$((pass + 1))
        fi
    elif [ -n "${known[$name]:-}" ]; then
        echo "XFAIL $name: $err"
        xfail=$((xfail + 1))
    else
        echo "FAIL  $name: $err"
        fail=$((fail + 1))
        failed+=("$name")
    fi
done

echo
echo "llvm_check ($(llvm-as --version | grep -o 'LLVM version [0-9.]*')): $pass passed, $fail failed, $xfail known failures, $xpass unexpectedly passing"
[ "$fail" -eq 0 ] && [ "$xpass" -eq 0 ]
