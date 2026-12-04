# compiler-llvm-ir

An LLVM IR builder that writes textual IR (`Builder::print`) and LLVM bitcode
(`Builder::to_bitcode`) without linking LLVM. It is a Rust port of the Zig
compiler's `std.zig.llvm.Builder`, with the additions Roc made to its copy.
`UPSTREAM.md` records the sources and `PORTING.md` the porting conventions.
Tracking issue: https://github.com/abeljim/gleamx/issues/1

## Compiling

The bitcode targets LLVM 22. The `compile` module turns it into object files,
assembly, executables or shared libraries in one of two ways.

### `compile::driver` (default, no LLVM linked)

`Driver` writes the module to a work directory and runs an external `clang` or
`llc` on it:

```rust
use gleam_llvm_ir::compile::driver::{Driver, DriverOptions, Input, OutputKind};
use gleam_llvm_ir::compile::OptLevel;

let driver = Driver::new(DriverOptions {
    opt_level: OptLevel::O2,
    ..DriverOptions::default()
})?;
let words = builder.to_bitcode(producer);
driver.compile(Input::BitcodeWords(&words), OutputKind::Executable, "hello".as_ref())?;
```

- **Tool.** `DriverOptions::tool` picks `clang` (the default) or `llc`. The tool
  is found on `PATH` (`clang`/`clang-22`, `llc`/`llc-22`), or
  `DriverOptions::tool_path` gives it explicitly. `Driver::new` runs
  `<tool> --version` and fails with a clear error if the tool is missing, if its
  version can't be read, or if it is older than LLVM 22.
- **Inputs.** Bitcode bytes or words, textual IR, or a `.bc`/`.ll` file.
- **Outputs.** `Object`, `Assembly`, `Executable` and `SharedLibrary`. clang
  links by itself. With `llc`, the object is linked by `DriverOptions::linker`
  (`cc` on `PATH` by default). `llc` only generates code and doesn't run IR
  optimisation passes.
- **Options.** Target triple, CPU, feature string, optimisation level (`O0` to
  `O3`, `Os`, `Oz`), relocation model, code model, extra tool arguments, link
  arguments, and a work directory for keeping intermediate files.
- The driver has no `unsafe` and builds for `wasm32-unknown-unknown`. There,
  every call returns `DriverError::Unsupported`.

### `compile::llvm` (cargo feature `llvm-compile`, off by default)

This path compiles in process through the LLVM 22 C API. It ports Roc's
`vendor/llvm_compile_bindings.zig` and `src/llvm_compile/compile.zig`.

- `compile_to_object` and `compile_to_files` run the full pipeline: parse each
  bitcode module, link them, set the target triple and data layout, verify,
  run global dead code elimination (`GlobalDce`), create the target machine,
  and emit an object file to memory or to files, plus assembly, optimised IR
  and bitcode if requested. `compile_bitcode_to_object` is the Zig bindings'
  one-shot entry point.
- `compile::llvm::bindings` exposes the building blocks as safe RAII types:
  `Context`, `Module`, `MemoryBuffer`, `TargetMachine` and `ObjectBuffer`.
  `Module::link` consumes the module it links in. LLVM errors come back as
  `Error` values instead of exiting the process: verifier failures, bitcode
  that can't be read, symbol clashes and unknown triples. All `unsafe` is in
  that module.
- **Building.** The feature needs LLVM 22's `llvm-config` on `PATH`, or its
  path in `LLVM_CONFIG`, and a C++ compiler. `build.rs` compiles the vendored
  C++ shim in `llvm-shim/` (from Zig's `zig_llvm.cpp`, MIT) with the `cc`
  crate. It then links the libraries `llvm-config` reports: the shared
  `libLLVM` when LLVM was built that way, or the static libraries otherwise or
  when `LLVM_LINK_STATIC=1` is set. Without the feature, the crate has no C or
  C++ dependency and `build.rs` does nothing.

With Nix:

```sh
nix shell nixpkgs#cargo nixpkgs#rustc nixpkgs#llvmPackages_22.llvm \
  nixpkgs#llvmPackages_22.llvm.dev nixpkgs#llvmPackages_22.clang \
  -c cargo build -p compiler-llvm-ir --features llvm-compile
```

(`llvmPackages_22.llvm.dev` provides `llvm-config` and the headers.)

### Tests and external tools

`tests/compile_driver.rs` and `tests/compile_llvm.rs` (the second only runs with
`--features llvm-compile`) build modules with `Builder`, compile them, link and
run the executables, and inspect the objects. Some steps need external tools:

- `clang` and `llc` (LLVM 22 or newer) for the driver tests
- `cc` (or `clang`) to link objects
- `llvm-objdump` and `file` to check cross-compiled objects

When a tool is missing, the test prints `skipped: <reason>` and passes. Set
`GLEAM_LLVM_IR_REQUIRE_TOOLS=1` to make a missing tool fail the test instead;
CI and release checks should set it. To run everything with the tools
available:

```sh
nix shell nixpkgs#cargo nixpkgs#rustc nixpkgs#llvmPackages_22.llvm \
  nixpkgs#llvmPackages_22.llvm.dev nixpkgs#llvmPackages_22.clang nixpkgs#file \
  -c env GLEAM_LLVM_IR_REQUIRE_TOOLS=1 cargo test -p compiler-llvm-ir --features llvm-compile
```

Execution tests only run on Linux and macOS hosts.

Other test suites:

- `tests/execution.rs` compiles and runs modules covering integer and float
  arithmetic, aggregates, atomics, intrinsics, `printf` varargs and TLS. On a
  Linux x86_64 host it also cross-compiles them for aarch64 and runs them under
  `qemu-aarch64`. That needs an aarch64 cross `gcc` (`aarch64-linux-gnu-gcc`,
  or `$GLEAM_LLVM_IR_AARCH64_CC`) and `qemu-aarch64`. qemu gets `-L` with
  `$GLEAM_LLVM_IR_AARCH64_SYSROOT`, or Debian's `/usr/aarch64-linux-gnu` if it
  exists; nix's cross toolchain needs neither, since it links an absolute
  loader path.
- `tests/debug_info.rs` builds a program with debug info, compiles it with
  clang `-O0 -g`, and checks a `file:line` breakpoint, the function name, the
  line and local variables under `gdb` (Linux) and `lldb`
  (`$GLEAM_LLVM_IR_LLDB` overrides which one).
- `tests/proptest_builder.rs` generates random, valid builder call sequences
  (`tests/support/random_module.rs`) and checks that `print` and `to_bitcode`
  don't panic and are repeatable, that interning is idempotent, and, with
  LLVM 22's `llvm-as`, `llvm-dis` and `opt` on `PATH`, that LLVM verifies both
  forms and they describe the same module. `GLEAM_LLVM_IR_PROPTEST_CASES` sets
  the number of cases (256 without LLVM, 64 with).
- `fuzz/` is a `cargo fuzz` target (outside the workspace) that decodes
  arbitrary bytes with the same generator. With a nightly toolchain and
  `cargo install cargo-fuzz`, run it from this directory:
  `cargo +nightly fuzz run builder -- -max_total_time=60`.
- The crate builds for `wasm32-unknown-unknown`, and every test passes on
  `wasm32-wasip1` under wasmtime:

  ```sh
  CARGO_TARGET_WASM32_WASIP1_RUNNER="wasmtime run --dir=$PWD/compiler-llvm-ir::$PWD/compiler-llvm-ir" \
    cargo test -p compiler-llvm-ir --target wasm32-wasip1
  ```

- `BENCHMARKS.md` compares throughput and memory with the Zig reference
  builder.

CI (`.github/workflows/llvm-ir.yaml`) runs the tests, clippy and rustfmt on
Linux and macOS, the wasm32 build and tests, the `llvm-compile` feature with
`GLEAM_LLVM_IR_REQUIRE_TOOLS=1`, and the oracle checks: it regenerates the
goldens with Zig 0.17.1 and fails on any change, runs the `to_bitcode` dump
harness and `oracle/llvm_check.sh`, and checks that the benchmark module is
byte-identical between Rust and Zig.
