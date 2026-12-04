# Benchmarks

Build, `print` and `to_bitcode` throughput and peak memory of this crate
against the Zig reference builder (`oracle/reference/Builder.zig`, Zig 0.17.1
plus Roc's additions) on one large generated module.

- `benches/large_module.rs` generates the module with this crate. Under
  `cargo bench` it runs criterion; with `-- --report` it prints a table.
- `oracle/bench/large_module.zig` generates the same module with the reference
  builder and prints the same table.
- `oracle/bench/run.sh` builds the Zig program with `-O ReleaseFast`, runs both,
  and fails unless the two `.ll` files and the two `.bc` files are
  byte-identical. They are, so both sides do the same work.

## The module

Both generators draw from the same seeded splitmix64 PRNG and make the same
builder calls in the same order.

| | |
|---|---|
| functions | 3,000 defined `i64 (i64, i64)` functions (a third `internal`), plus 3 intrinsic declarations (`llvm.dbg.value`, `llvm.dbg.declare`, `llvm.ctpop.i64`) |
| globals | 4,000: 2,000 `i64` scalars and 2,000 internal `[4 x i64]` arrays, every fifth `align 16` |
| instructions | 488,943 in the builder (including 2 arguments and 7 block markers per function); 461,943 instruction lines in the text |
| body | per function: entry (alloca, store, `dbg.value` x2, `dbg.declare`); a loop with 2 phis and 64 random operations (add, sub, mul, xor, and, or, shl, lshr, ashr, icmp+select, `ctpop`, loads from globals through `getelementptr inbounds`, loads and stores of a stack slot, `dbg.value` every 16th); a 3-case `switch` to a block with a call to a random function, a select, or a reload; a latch with a 4-way phi, and the loop exit |
| debug info | 1 compile unit, 16 `DIFile`s, 3,000 `DISubprogram`s, 12,000 `DILocalVariable`s (6,000 parameters), a `!dbg` location on every instruction (216,000 distinct `DILocation`s), 231,072 metadata nodes in the text |
| named metadata | `llvm.dbg.cu`, `llvm.module.flags` and `bench.functions` (47 tuples) |
| output | 42,926,392 bytes of text (757,034 lines), 5,216,984 bytes of bitcode |

LLVM 22.1.8 accepts it: `llvm-as`, `llvm-dis` and `opt -passes=verify` succeed,
and the disassembled bitcode equals the assembled text after
`opt -discard-value-names`.

## How to run

```sh
# Both sides, plus the byte-identity check (Zig at ../tools/zig/zig, or set ZIG):
compiler-llvm-ir/oracle/bench/run.sh --iterations 15

# Rust only:
cargo bench -p compiler-llvm-ir --bench large_module                  # criterion
cargo bench -p compiler-llvm-ir --bench large_module -- --report --iterations 15
```

`--small` makes a tiny module (`cargo test --benches` also uses it).

Method: each iteration builds a fresh module, then prints it to a `String`
(Zig: `std.Io.Writer.Allocating`), then writes its bitcode. Each phase is timed
separately. The table shows the median and the minimum over 15 iterations,
after one untimed warm-up iteration. Peak live heap comes from one extra
iteration in which an allocator wrapper counts requested bytes: Rust's
`System` allocator in Rust, `std.heap.c_allocator` in Zig, so glibc malloc on
both sides. The counter is off during the timed iterations. Max RSS is
`VmHWM` in Rust and `getrusage().maxrss` in Zig.

## Results

Measured on an AMD Ryzen Threadripper 1950X (16 cores, 32 threads), NixOS,
Linux 6.18, rustc 1.95.0 from nixpkgs (bench profile: opt-level 3, no LTO),
Zig 0.17.1 ReleaseFast with `-lc`. The machine is shared; the load average
was about 2 to 3 on 32 threads during the final measurement.

Method for the before/after table: the Zig program, the Rust bench at
`1597903fd` (before) and the Rust bench at the end of the performance pass
(after) ran back to back, in rotating order, 6 rounds of 5 timed iterations
each. Each cell is the median of the 6 per-run medians. Outputs were
byte-identical in every run (same FNV-1a digests); `run.sh` also checks
this.

| phase | Zig | Rust before | Rust after | before / Zig | after / Zig |
|---|---:|---:|---:|---:|---:|
| build | 116.1 ms | 213.1 ms | 128.5 ms | 1.84x | **1.11x** |
| print | 197.5 ms | 533.7 ms | 202.9 ms | 2.70x | **1.03x** |
| to_bitcode | 61.0 ms | 125.9 ms | 70.4 ms | 2.06x | **1.15x** |
| total | 374.4 ms | 875.6 ms | 400.5 ms | 2.34x | **1.07x** |

The ratios of the minimums (best of 30 iterations) are the same within
0.01x. A separate `run.sh --iterations 15` gave build 128.9 / 116.2 ms
(1.11x), print 205.3 / 197.6 ms (1.04x), to_bitcode 70.8 / 60.5 ms (1.17x),
total 405.5 / 374.1 ms (1.08x).

| memory | Zig | Rust before | Rust after | before / Zig | after / Zig |
|---|---:|---:|---:|---:|---:|
| peak live heap after build | 22.8 MiB | 26.4 MiB | 26.3 MiB | 1.16x | 1.15x |
| peak live heap, whole iteration | 82.6 MiB | 100.8 MiB | 89.8 MiB | 1.22x | **1.09x** |
| max RSS | 81.1 MiB | 101.5 MiB | 85.5 MiB | 1.25x | 1.05x |

Peak live heap counts requested bytes, so it is the same in every run.

Criterion's estimates for the Rust side after the pass (`[lower mean upper]`):
build [130.0 133.4 135.8] ms, print [202.3 204.5 207.5] ms, to_bitcode
[69.1 69.2 69.4] ms, total [402.9 404.2 407.0] ms. Criterion's `build` and
`total` also include dropping the module.

### What changed

Each step was profiled first (`perf record -e cpu-clock:u --user-callchains
-g` on the report mode; Rust built with `-C force-frame-pointers=yes` and
debug info, Zig with `-fno-omit-frame-pointer`; samples grouped by the
innermost of `Builder::print`, `Builder::to_bitcode` or the generator's
`build` on each stack) and measured against Zig right after. Ratios are
Rust / Zig medians from those measurements.

| change | effect |
|---|---|
| Every hash map and `intern::hash_of` use foldhash with its fixed seed (`intern::{HashMap, IndexMap, IndexSet, FastHashBuilder}`) instead of SipHash-1-3 | build 1.82x → 1.45x, print 2.62x → 2.57x, to_bitcode 2.06x → 1.87x |
| `int_const`/`int_value` take `impl Into<IntConstValue>`: a Rust integer is canonicalized in `u128` arithmetic and interned without any `BigInt` or `Vec` | build 1.45x → 1.11x |
| `Metadata.Formatter.specialized` resolves its fields into a stack array and writes `name` and `": "` instead of a `Vec` of `format!`ed prefixes; integers written with `itoa` | print 2.53x → 1.76x |
| `put!(w; "lit", a, "lit", b)` with the `FormatTo` trait replaces `write!` in `print` and the formatters (no `core::fmt` argument handling); escaped strings written in runs; named types looked up by index; one-limb integer constants printed without a `BigInt` | print 1.76x → 1.31x |
| `writeAbbrevAdapted` generic over the adapter and the record's fields (no `&dyn` per field, no per-field array); the function block loop reuses its operand buffers (`next_into`) | to_bitcode 1.91x → 1.42x (118 → 105 ms, then → 86 ms) |
| `print` and every formatter take `W: fmt::Write + ?Sized` instead of `&mut dyn fmt::Write` | print 1.31x → 1.23x |
| `write_bits` handles writes that do not complete a word inline; the forward-reference pre-pass skips constants | to_bitcode 1.45x → 1.29x |
| The record field visitor is inlined into each abbreviation; `Type::function_parameters_len` instead of copying the parameter list to count it | to_bitcode 1.29x → 1.18x (the visitor alone: -5% A/B) |
| `Metadata.Formatter.map` is an `intern::ArraySet` (keys plus a `u32` index table, Zig's array hash map layout) instead of an `IndexMap` | print 1.20x → 1.05x; peak heap 100.8 → 90.8 MiB |
| The bitcode buffer grows like `std.ArrayList` (+50%) instead of doubling; formatter map keys hold packed `u32` words (20 bytes instead of 28) | peak heap 90.8 → 89.8 MiB |
| `specialized` generic over its field count (an exact-size array instead of a 24-entry one) | no measurable change |

Tried and not kept: reading `self.functions[i]` at each use instead of
cloning the function being written made `to_bitcode` 6% slower (A/B, 81.4
vs 86.4 ms) and `print` no faster (243.0 vs 241.8 ms); 8-byte `InternMap`
entries (a `u32` hash, as Zig stores) saved only 0.3 MiB.

## Where the time goes

Every phase is now within 1.25x of Zig ReleaseFast and the peak live heap
within 1.1x.

### to_bitcode (1.15x)

The bit-level writer (`write_bits`, `write_bits_slow`, `write_vbr` and the
inlined field visitor) is about a third of Rust's `to_bitcode`, the same
share as Zig's `BitcodeWriter` (37%). Most of the remaining 9 ms are:

- the Rust-only forward-reference pre-pass (`value_and_type_operands` and the
  `retain` over its operands, about 6%). `typeOf` takes `&mut Builder`, so
  the types of forward-referenced operands must be computed before the
  adapter borrows the builder; upstream computes them inline. Removing it
  would need `typeOf` to take `&Builder`, which it cannot (it may intern a
  type).
- the copy of each `Function` before its block is written (about 2%;
  `memmove` and `malloc`). Not copying measured slower (above).
- bounds-checked slice indexing into `extra` and the instruction arrays
  (`extra_data_trail` and the slice `Index` impls, about 6%). Zig's
  ReleaseFast checks nothing.

### build (1.11x)

The profile is now shaped like Zig's: `WipFunction::finish` (27%),
`add_inst_inner` (20%) and `type_of_wip` (18%). `type_of_wip` walks the
operand chain the same way upstream's `typeOfWip` does. The remaining gap is
spread over bounds-checked slicing (about 6%), `malloc`/`free` (about 7%)
and interning (`InternMap` lookups and `Builder::string`).

### print (1.03x)

Writing to the `String` (`memmove`, `copy_nonoverlapping`, `push`) is about
17%, less than Zig's `Writer.write`, `writeAll` and `memcpy` (about 24%). `type_of` (6%) and the metadata nodes
(`specialized`, `format_node`) follow upstream's work item by item.
`from_utf8` (3%) is the cost of handing name bytes to `fmt::Write`, which
only takes `&str`.

### Memory (1.09x)

Peak live heap is reached at the end of `print`: the module (26.3 MiB after
build), the text (56.0 MiB of `String` capacity for 41 MiB of text) and
about 7.5 MiB of `print` temporaries, mostly the formatter's map. During
`to_bitcode` it reaches 89.4 MiB (the module, the text and the 6.9 MiB word
buffer). Two differences from Zig remain:

- the text buffer belongs to the caller. `String` grows by doubling and
  ends at 56.0 MiB here; `Writer.Allocating` grows by 1.5x, which by its
  growth formula ends at about 52.7 MiB. The builder cannot choose the
  caller's growth policy.
- the module's peak during build is 3.5 MiB above Zig's. The largest table
  is `Function.debug_locations` (234,000 entries, about 9.3 MiB): a
  `DebugLocation` is 24 bytes where Zig's is 16, because
  `Metadata.Optional` is a struct with ordinary fields (8 bytes, per
  PORTING.md's packed-struct rule) where Zig's packed struct is 4.
