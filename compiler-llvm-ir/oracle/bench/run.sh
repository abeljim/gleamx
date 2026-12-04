#!/usr/bin/env bash
# Benchmark `compiler-llvm-ir` against the Zig reference builder on the large
# generated module (see BENCHMARKS.md).
#
# Builds oracle/bench/large_module.zig with Zig 0.17.1 -O ReleaseFast, runs it
# and the Rust bench's report mode (`cargo bench --bench large_module --
# --report`), prints both tables, and checks that the two wrote
# byte-identical text and bitcode.
#
# Usage: oracle/bench/run.sh [--iterations N] [--small]
# Environment: ZIG (default ../tools/zig/zig next to the repo), CARGO
# (default cargo), CARGO_TARGET_DIR (passed through).
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
crate="$(cd "$here/../.." && pwd)"
repo="$(dirname "$crate")"
zig="${ZIG:-$(dirname "$repo")/tools/zig/zig}"
cargo="${CARGO:-cargo}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# Zig imports must stay inside the root module's directory, so the generator
# and the reference builder are copied side by side.
mkdir -p "$work/src/reference"
cp "$crate"/oracle/reference/{Builder,ir,bitcode_writer}.zig "$work/src/reference/"
cp "$here/large_module.zig" "$work/src/"
"$zig" build-exe "$work/src/large_module.zig" -O ReleaseFast -lc \
    --cache-dir "$work/cache" --global-cache-dir "$work/cache" \
    -femit-bin="$work/large_module"

echo "== Zig reference (ReleaseFast)"
"$work/large_module" --write "$work/out" "$@"
echo
echo "== Rust (cargo bench profile)"
(cd "$crate" && $cargo bench -q -p compiler-llvm-ir --bench large_module -- \
    --report --write "$work/out" "$@")
echo

for ext in ll bc; do
    if cmp -s "$work/out/zig.$ext" "$work/out/rust.$ext"; then
        echo "identical .$ext output ($(wc -c <"$work/out/rust.$ext") bytes)"
    else
        echo "DIFFERENT .$ext output:"
        cmp "$work/out/zig.$ext" "$work/out/rust.$ext" || true
        exit 1
    fi
done
