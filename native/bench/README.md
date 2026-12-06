# Native benchmarks

Small programs (`src/bench/*.gleam`) exercising one thing each: calls and
fixnums (`fib`, `int_loop`), Float arithmetic (`float_loop`), records of
Floats rebuilt at every step (`nbody`, the Benchmarks Game's n-body), list
pipelines (`lists`), read-only traversals (`traverse`), records read through
accessor functions (`records`), a loop rebuilding a record state at every
step (`state`), a persistent tree of records (`tree`),
strings and string trees (`strings`), dicts (`dicts`), and processes:
messages back and forth between two (`ping_pong`) and many short-lived ones
(`spawn`), using `native/gleam_erlang`.

`./run.sh [benchmark ...]` times each natively (the linked executable) and on
Erlang (`erl` directly), best of 3 wall-clock runs, and checks they print the
same. Erlang's times include its start-up, about 0.25 s. It needs the
compiler built (`cargo build --bin gleam`, or `$GLEAM`), clang 22 and `erl`;
with lld 22 the programs are linked with link-time optimisation, which
the numbers in `docs/native-backend.md` use (`GLEAM_NATIVE_LTO=0` turns it
off).
