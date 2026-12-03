#!/usr/bin/env bash
# Run a Zig probe against the reference builder
# (oracle/reference/Builder.zig: Zig 0.17.1 plus Roc's additions), which the
# probe imports as the module `llvm_builder`. Probes print to stderr.
#
# Usage: scripts/zig-probes/run.sh <probe.zig> [args...]
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
crate="$(cd "$here/../.." && pwd)"
repo="$(dirname "$crate")"
zig="${ZIG:-$(dirname "$repo")/tools/zig/zig}"
cache="${ZIG_CACHE_DIR:-$crate/oracle/.zig-cache}"

probe="$1"
shift
"$zig" run --cache-dir "$cache" --global-cache-dir "$cache/global" \
    --dep llvm_builder -Mroot="$probe" \
    -Mllvm_builder="$crate/oracle/reference/Builder.zig" \
    -- "$@"
