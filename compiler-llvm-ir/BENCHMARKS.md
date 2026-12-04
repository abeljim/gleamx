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
| output | 42,926,392 bytes of text (757,034 lines), 5,000,960 bytes of bitcode |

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
Linux 6.18, rustc 1.100.1 (bench profile: opt-level 3, no LTO), Zig 0.17.1
ReleaseFast with `-lc`. The machine was shared with other jobs (load average
about 21 on 32 threads), so the absolute times are noisy. The ratios held
across three runs of `run.sh`: build 1.79-1.97x, print 2.42-2.88x, to_bitcode
1.49-1.68x (medians). The table is the run with the lowest load.

| phase | Rust median | Rust min | Zig median | Zig min | Rust / Zig (median) |
|---|---:|---:|---:|---:|---:|
| build | 227.0 ms | 221.4 ms | 126.2 ms | 122.5 ms | **1.80x** |
| print | 583.9 ms | 561.2 ms | 225.9 ms | 212.1 ms | **2.59x** |
| to_bitcode | 94.5 ms | 93.5 ms | 63.0 ms | 58.8 ms | **1.50x** (min: 1.59x) |
| total | 909.2 ms | 878.5 ms | 415.4 ms | 396.1 ms | **2.19x** |

| memory | Rust | Zig | Rust / Zig |
|---|---:|---:|---:|
| peak live heap after build | 26.4 MiB | 22.8 MiB | 1.16x |
| peak live heap, whole iteration | 100.8 MiB | 82.6 MiB | 1.22x |
| max RSS | 102.5 MiB | 83.8 MiB | 1.22x |

Criterion's estimates for the Rust side, from the same session (`[lower mean
upper]`): build [266 275 288] ms, print [683 717 757] ms, to_bitcode
[104 109 114] ms, total [1.05 1.09 1.12] s. Criterion's `build` and `total`
also include dropping the module.

Most of the extra whole-iteration heap is probably the text buffer: Rust's
`String` doubles its capacity (64 MiB for 41 MiB of text), while Zig's
`Writer.Allocating` grows by 1.5x.

## Where the time goes

Every phase is more than 1.5x slower than Zig ReleaseFast, so all three were
profiled with `perf record -e task-clock:u --user-callchains -g` on the report
mode. The Rust build used `RUSTFLAGS="-C force-frame-pointers=yes"
CARGO_PROFILE_BENCH_DEBUG=true` and Zig used `-fno-omit-frame-pointer`. Samples
were then grouped by phase, meaning the innermost of `Builder::print`,
`Builder::to_bitcode` or the generator's `build` on each stack. Percentages are
inclusive shares of that phase. Nothing below has been optimised yet.

### print (2.6x)

- **Metadata node printing allocates per field: about 20% of print.**
  `MetadataFormatter::specialized` (`src/builder/metadata.rs`) collects the
  node's fields into a `Vec<(String, FormatDataNode)>` and builds every
  `"name: "` prefix with `format!`. This runs for each of the 216,000
  `DILocation`s and every other node, so a `DILocation` costs one `Vec` and 5
  `String` allocations. Upstream uses a comptime struct and `name ++ ": "`, with
  no allocation. In total, `print_metadata_map_entry` is 40% of Rust's print
  time. Zig spends about 14% in `Metadata.Formatter.format` plus 7% in
  `specialized`.
- **Metadata numbering map: 11% vs 18% in Zig, but more in absolute terms.**
  `MetadataFormatter.map` is an `IndexMap` with std's SipHash-1-3
  `RandomState`; upstream's `AutoArrayHashMap` uses a cheaper hash. Its
  `insert_full` is 10.9% of Rust print time, about 64 ms, against about 42 ms in
  Zig.
- **`core::fmt` overhead.** `core::fmt::write`, `String::write_str` and the
  `memmove`s from growing the `String` make up about 20% of self time.
  `Value::format` and `FunctionInstructionIndex::format` (operands) are 22% and
  13%. Zig spends 29% in `Value.format`, but in less absolute time: its
  `Writer` formats with comptime-specialised code into a buffer. Rust goes
  through `dyn fmt::Write` and `format_args!` at runtime.
  `String::from_utf8_lossy` appears at about 2%. It turns byte strings
  (metadata field prefixes, names) into `&str` because `fmt::Write` only
  takes `&str`. Zig writes the bytes directly.

### build (1.8x)

- **Integer constants go through heap `BigInt`s: 21% of build.** Every
  `int_const` and `int_value` converts its value to a `num_bigint::BigInt`
  (`big_int_const`), splits it into limbs with `constant_zig_big_int_parts`
  (another `Vec`), canonicalises it and checks that it fits. That is 2 to 3
  heap allocations per constant, even when the constant is already interned.
  Zig's `intConst` uses a stack-allocated `std.math.big.int.Mutable` and costs
  8% of its build.
- **SipHash in `WipFunction`.** `debug_locations`
  (`IndexMap<FunctionInstructionIndex, DebugLocation>`, inserted for every
  instruction) and the other index-keyed maps hash with SipHash-1-3, which is
  about 5% of build self time (`sip::Hasher::write/finish`, `rotate_left`).
- `WipFunction::finish` (24%), `add_inst_inner` (18%) and `type_of_wip` (11%)
  have about the same share as in Zig (23%, 22% and 20%). They are slower in
  absolute terms but have no single cause beyond the allocation and hashing
  above. malloc and free together are about 10% of build self time.

### to_bitcode (1.5x)

- **SipHash lookups of debug locations: 11%.** The bitcode writer looks up
  `Function::debug_locations`
  (`HashMap<FunctionInstructionIndex, DebugLocation>` with `RandomState`) for
  every instruction. Zig uses `AutoHashMap` (7%).
- **Operand lists are copied into a `Vec`: 9%.** `ExtraDataTrail::next`
  returns a fresh `Vec<Value>` for call arguments and other variable-length
  operands. Upstream returns a slice into `extra`.
- The bit-level writer (`write_bits`, `write_vbr`, `write_abbrev_adapted`) is
  about 45%, the same share as Zig's `BitcodeWriter`. That part is at parity.

The common causes are heap allocation where upstream uses the stack or
comptime (metadata field prefixes, big ints, operand `Vec`s) and SipHash where
upstream uses a faster hash. Changing either keeps the output byte for byte;
`run.sh` checks that.
