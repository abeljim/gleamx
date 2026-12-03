#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# SPDX-FileCopyrightText: 2026 The Gleam contributors

# Runs the effects example on both targets. The Erlang output must match
# expected_output.txt exactly; the JavaScript output is printed for review.
set -eu
GLEAM="${GLEAM:-gleamx}"
cd "$(dirname "$0")"
rm -rf build
"$GLEAM" run --target erlang --no-print-progress | tr -d '\r' | diff expected_output.txt -
echo "Erlang: ok"
"$GLEAM" run --target javascript --no-print-progress
