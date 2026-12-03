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
