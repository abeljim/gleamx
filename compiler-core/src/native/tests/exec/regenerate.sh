#!/usr/bin/env bash
# Regenerates the expected stdout (`expected.txt`) of the native execution
# test cases (see `../exec.rs`) by running each case on the Erlang target.
#
# Usage: regenerate.sh [case ...]   (default: every case)
#
# Each case becomes a temporary Gleam project with the case's modules,
# `support/exec_io.gleam` and `support/exec_ffi.erl`, run with
# `gleam run --target erlang -m main`. The Gleam binary is `$GLEAM`, or else
# the repository's `target/debug/gleam` (build it with
# `cargo build --bin gleam`); `erl` and `escript` must be on PATH.
#
# Cases with an `erlang_differs.txt` are skipped: their expected output is
# written by hand. A case with a `panic.txt` must fail on Erlang (only its
# stdout is recorded; `panic.txt` is written by hand), any other case must
# succeed.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo="$(cd "$here/../../../../.." && pwd)"
gleam="${GLEAM:-$repo/target/debug/gleam}"
if [[ ! -x "$gleam" ]]; then
  echo "no Gleam binary at $gleam: run cargo build --bin gleam, or set GLEAM" >&2
  exit 1
fi

if [[ $# -eq 0 ]]; then
  cases=()
  for dir in "$here"/cases/*/; do
    cases+=("$(basename "$dir")")
  done
else
  cases=("$@")
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

failed=0
for case in "${cases[@]}"; do
  dir="$here/cases/$case"
  if [[ ! -d "$dir" ]]; then
    echo "$case: no such case" >&2
    failed=1
    continue
  fi
  if [[ -f "$dir/erlang_differs.txt" ]]; then
    echo "$case: skipped (erlang_differs.txt)"
    continue
  fi

  project="$work/$case"
  mkdir -p "$project/src"
  cat > "$project/gleam.toml" <<'TOML'
name = "exec_case"
version = "0.1.0"
target = "erlang"

[dependencies]
TOML
  (cd "$dir" && find . -name '*.gleam' -print0 | while IFS= read -r -d '' file; do
    mkdir -p "$project/src/$(dirname "$file")"
    cp "$file" "$project/src/$file"
  done)
  cp "$here/support/exec_io.gleam" "$here/support/exec_ffi.erl" "$project/src/"

  # Build first: the build must succeed, and the Erlang compiler's warnings
  # (printed on stdout) must not end up in expected.txt.
  if ! (cd "$project" && "$gleam" build --target erlang) > "$work/$case.build" 2>&1; then
    echo "$case: does not build on Erlang:" >&2
    cat "$work/$case.build" >&2
    failed=1
    continue
  fi
  status=0
  (cd "$project" && "$gleam" run --target erlang -m main) \
    > "$work/$case.stdout" 2> "$work/$case.stderr" || status=$?

  if [[ -f "$dir/panic.txt" && $status -eq 0 ]]; then
    echo "$case: has a panic.txt but succeeded on Erlang" >&2
    failed=1
    continue
  fi
  if [[ ! -f "$dir/panic.txt" && $status -ne 0 ]]; then
    echo "$case: failed on Erlang (status $status):" >&2
    cat "$work/$case.stderr" >&2
    failed=1
    continue
  fi
  cp "$work/$case.stdout" "$dir/expected.txt"
  echo "$case: ok"
done
exit $failed
