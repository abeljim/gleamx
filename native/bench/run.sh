#!/usr/bin/env bash
# Times each benchmark (src/bench/*.gleam) natively and on Erlang, checking
# that both print the same. Usage: run.sh [benchmark ...]
#
# The Gleam binary is $GLEAM, else the repository's target/debug/gleam; clang
# 22 and erl must be on PATH. Each program runs 3 times; the best wall time
# is reported (it includes process start-up: ~0.25 s for Erlang).
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
gleam="${GLEAM:-$here/../../target/debug/gleam}"
cd "$here"
"$gleam" build --target native >/dev/null
"$gleam" build --target erlang >/dev/null

if [[ $# -eq 0 ]]; then
  set -- $(cd src/bench && ls *.gleam | sed 's/\.gleam$//')
fi

best() {
  local best_ms=999999999 output start end ms
  for _ in 1 2 3; do
    start=$(date +%s%N)
    output="$("$@")"
    end=$(date +%s%N)
    ms=$(((end - start) / 1000000))
    ((ms < best_ms)) && best_ms=$ms
  done
  echo "$best_ms $output"
}

printf '%-12s %10s %10s\n' benchmark native_ms erlang_ms
for name in "$@"; do
  # Link once (gleam run), then time the executable itself.
  "$gleam" run --target native -m "bench/$name" >/dev/null 2>&1
  exe="build/dev/native/bench/_exe/bench@$name"
  read -r native_ms native_out < <(best "$exe")
  read -r erlang_ms erlang_out < <(best erl -noshell -pa build/dev/erlang/*/ebin \
    -eval "'bench@$name':main(), halt().")
  if [[ "$native_out" != "$erlang_out" ]]; then
    echo "$name: native printed '$native_out', erlang '$erlang_out'" >&2
    exit 1
  fi
  printf '%-12s %10s %10s\n' "$name" "$native_ms" "$erlang_ms"
done
