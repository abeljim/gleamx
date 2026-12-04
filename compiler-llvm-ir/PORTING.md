# Porting conventions for `compiler-llvm-ir`

This crate is a full, faithful Rust port of the Zig compiler's LLVM IR builder
(`std.zig.llvm.Builder` from Zig 0.17.1, plus the additions Roc made in its
vendored copy). Tracking issue: https://github.com/abeljim/gleamx/issues/1

Everyone working on the port follows these rules so the pieces fit together
without negotiation.

## Sources

| Role | Path (outside the repo, read-only) |
|---|---|
| Upstream Zig 0.17.1 (primary port source) | `../tools/upstream/{Builder,ir,bitcode_writer}.zig` |
| Roc's vendored copy (source of Roc additions) | `../tools/roc-src/vendor/llvm_ir/` |
| Merged reference (upstream + Roc additions), used by the oracle | `oracle/reference/` (in this crate) |
| Zig 0.17.1 toolchain | `../tools/zig/zig` |

Paths are relative to the repository root
(`/home/abeljim/.t3/scratch/2026-12-03-https-github-com-abeljim-gleamx-ee82e43b/gleamx`).

Port from **upstream** first; Roc additions are layered on afterwards
(see `UPSTREAM.md`). Do not port from Roc's copy for anything upstream has:
Roc deleted ~75 APIs that we keep. The port matches the merged reference
(`oracle/reference/`, upstream plus the 15 Roc additions), not upstream
alone: its text and bitcode are compared with the reference's goldens.

## Toolchain

No global Rust toolchain is configured. Run cargo through nix:

```sh
nix shell nixpkgs#cargo nixpkgs#rustc nixpkgs#clippy -c cargo check -p compiler-llvm-ir
```

LLVM 22 tools (llvm-as, llvm-dis, llvm-bcanalyzer, opt, llc, clang):
`nix shell nixpkgs#llvmPackages_22.llvm nixpkgs#llvmPackages_22.clang`.

## Module layout

`Builder.zig` is one file; in Rust it is split into modules under
`src/builder/`, each holding the declarations (and `impl` blocks) for one region
of the Zig file. Multiple `impl Builder { ... }` blocks across modules are fine.
`src/builder/mod.rs` declares the `Builder` struct and re-exports every public
item of every submodule flat (`pub use self::types::*;` etc.), so all code can
refer to any item as `crate::builder::Name` or, inside `builder`, via
`use super::*;`. This mirrors Zig's `Builder.Name` namespace.

| Rust module | Upstream `Builder.zig` region |
|---|---|
| `builder/mod.rs` | file header fields (`gpa`…`metadata_string_bytes`), constants, `init`, `clearAndFree`, `deinit`, `finishModuleAsm` (9949-10180) |
| `builder/target.rs` | `Options`, `subArchName`, `tripleForTarget`, and the Rust model of the `std.Target` subset they need (82-383) |
| `builder/data_layout.rs` | `DataLayout` (383-863) |
| `builder/string.rs` | `String`, string interning fns (`string`, `stringNull`, `stringIfExists`, `fmt`, `trailingString`, 863-937 + 10180-10233), `StrtabString` and its fns (3272-3381) |
| `builder/opcodes.rs` | `BinaryOpcode`, `CastOpcode`, `CmpPredicate` (937-998), `FloatCondition` … `FastMathKind` (8306-8468) |
| `builder/types.rs` | `Type` (998-1843), type constructor fns (10233-10307), private type helpers (12036-12380) |
| `builder/attribute.rs` | `Attribute`, `Attributes`, `FunctionAttributes` (1843-2822), `attr`/`attrs`/`fnAttrs` (10307-10340), `attrGeneric` (12380-12404) |
| `builder/global.rs` | `Linkage` … `CallConv` (2822-3272), `Global`, `Alias`, `Variable` (3381-3730), `addGlobal` … `addFunction` (10340-10465), `ensureUnusedGlobalCapacity` (12025), Roc `Comdat` |
| `builder/intrinsic.rs` | `Intrinsic` (3730-5303), `getIntrinsic` (10465-10560) |
| `builder/function.rs` | `Function` incl. `Instruction` (5303-6428), `DebugLocation` |
| `builder/wip.rs` | `WipFunction` (6452-8306) |
| `builder/constant.rs` | `Constant`, `Value` (8468-9197), const/value constructor fns and alignment forward references (10560-10918), private constant helpers incl. `convTag` (12404-13323) |
| `builder/metadata.rs` | `Metadata` (9197-9949), metadata/debug fns (13323-14602) |
| `builder/print.rs` | `dump`, `printToFile*`, `print`, `isValidIdentifier`, `printEscapedString`, `FormatFlags` (10918-12025, 16674-end) |
| `builder/bitcode.rs` | `Producer`, `toBitcode` (14602-16674) |
| `builder/comptime_float.rs` | Rust-only: `ComptimeFloat`, the `f128` model of `comptime_float` behind `fp_const_f128` |
| `ir.rs` (+ `ir/` submodules if large) | `ir.zig` |
| `bitcode_writer.rs` | `bitcode_writer.zig` |
| `intern.rs` | shared interning helper (Rust-only, see below) |

Line numbers refer to `../tools/upstream/Builder.zig`. Roc's additions live in
the modules that hold the upstream code they extend (`Comdat` in `global.rs`,
entry allocas and open phis in `wip.rs`, ...).

## Naming

- Zig `camelCase` functions → Rust `snake_case` (`fnType` → `fn_type`,
  `getOrPutTypeNoExtraAssumeCapacity` → `get_or_put_type_no_extra_assume_capacity`).
- Zig type names keep their names. **Nested Zig declarations are flattened by
  concatenating the container path**: `Type.Item` → `TypeItem`,
  `Function.Instruction.Tag` → `FunctionInstructionTag`,
  `Metadata.Item.ExtraIndex` → `MetadataItemExtraIndex`,
  `Function.Instruction.Cast.Signedness` → `FunctionInstructionCastSignedness`.
  `ir.ModuleBlock.Variable` → `ir::ModuleBlockVariable`. Methods declared inside
  a Zig container become inherent methods on the flattened Rust type.
- Zig enum tags become `UpperCamelCase` variants. Tags that are not plain
  identifiers (`@"llvm.memcpy"`, `@"call fast"`, `@"tail call"`, `@"fcmp oeq"`)
  are converted by replacing every non-alphanumeric run with a word break
  (`LlvmMemcpy`, `CallFast`, `TailCall`, `FcmpOeq`). Where Zig code relies on
  `@tagName`, the Rust enum has `pub fn name(self) -> &'static str` returning the
  exact Zig tag text. Where Zig iterates tags (`std.enums.values`,
  `inline for (@typeInfo(T).@"enum".fields)`) provide `pub const ALL: &[Self]` in
  declaration order.
- Rust keywords as identifiers use a trailing underscore (`type_`, `fn_`,
  `struct_`), not raw identifiers.

## Representations

- `enum(uN) { named..., _ }` (non-exhaustive index enums such as `Type`,
  `String`, `Constant`, `Value`, `Global.Index`, `Function.Index`,
  `Function.Instruction.Index`, `Block.Index`): a newtype
  `#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
  #[repr(transparent)] pub struct Type(pub u32);` with associated consts for
  each named tag (`Type::VOID`, `Type::I8`, `String::NONE`, `Constant::FALSE`),
  using SCREAMING_SNAKE of the Zig tag. `@intFromEnum(x)` → `x.0`,
  `@enumFromInt(n)` → `Type(n)`.
- Exhaustive `enum(uN)` with explicit values (`Linkage`, `CallConv`, opcodes):
  a Rust `#[repr(uN)]` fieldless enum (round width up to u8/u16/u32) with
  `pub fn from_raw(u) -> Self` and `as` casts for the value. Keep the Zig bit
  width as `pub const BITS: u32` when it feeds bitcode (`@bitSizeOf`).
- `packed struct(uN)`: a Rust struct with ordinary fields **plus**
  `pub fn to_bits(self) -> uN` and `pub fn from_bits(uN) -> Self` implementing
  Zig's packed layout exactly (first field = least significant bits). Every
  packed type gets a unit test pinning its layout. `@bitCast` between a packed
  struct and an int goes through these.
- `union(enum)` → Rust enum with data.
- Odd-width ints (`u29`, `u5`) → the next Rust width; assert range where Zig
  would `@intCast`.
- `std.MultiArrayList(T)` → `Vec<T>` (same semantics, different memory layout).
- `std.ArrayList(T)` → `Vec<T>`.
- `std.array_hash_map.Auto(K, V)` with real keys → `crate::intern::IndexMap<K, V>`
  (`indexmap::IndexMap` with the crate's fixed-seed hasher; insertion order,
  index access, `swap_remove`/`shift_remove` match Zig's
  `swapRemove`/`orderedRemove`). Construct with `default()`, not `new()`.
- `std.array_hash_map.Auto(void, void)` used with `getOrPutAdapted` (interning
  where the key lives in side tables) → `crate::intern::InternMap`, a thin
  wrapper over `hashbrown::HashTable<u32>` whose callers pass a hash and an
  equality closure over the index. Its index order is insertion order, exactly
  like the Zig map. Hash values never affect output; any deterministic hasher is
  fine.
- `std.AutoHashMapUnmanaged` → `crate::intern::HashMap` (`std`'s `HashMap`
  with the same hasher; only where its iteration order is never observed;
  otherwise `IndexMap`).
- `std.math.big.Limb` storage → `Vec<u64>` (always 64-bit limbs, independent of
  host pointer width). Big-int formatting and arithmetic via `num-bigint`.
- `Allocator.Error!T` → `T`. The port is infallible on allocation, like the rest
  of the Gleam compiler. `ensureUnused*Capacity` calls become `reserve` calls
  (keep them: they preserve the structure of the code). Keep the
  `*_assume_capacity` functions as the holders of the logic, mirroring Zig, so
  upstream diffs port mechanically; the public API is the non-`AssumeCapacity`
  name.
- `*Builder` / `*const Builder` parameters → `&mut Builder` / `&Builder`.
  `WipFunction` holds `builder: &'a mut Builder`.
- `std.Io.Writer` → a generic `w: &mut W` with `W: std::fmt::Write + ?Sized`
  (so `print` and every `format` fn are compiled for the caller's writer, and
  still accept a `&mut dyn std::fmt::Write`); `Writer.Error` →
  `std::fmt::Error`. Zig custom formatters (`fmt(...)` returning
  a `std.fmt.Alt`/formatter struct) → small structs implementing
  `std::fmt::Display`. Text output must be byte-identical to Zig's.
- `assert(...)` → `assert!(...)` (always checked). `unreachable` →
  `unreachable!()`. `@panic` → `panic!`.
- `anytype` parameters → generics or an enum/trait chosen per call site; keep
  behaviour identical.
- No `unsafe`.

## What "done" means for any piece

1. Every declaration and every function in the assigned region is ported,
   including ones nothing currently calls. Nothing is skipped, stubbed, or
   simplified. If something truly cannot be expressed, stop and report it.
2. Behaviour, iteration order, and output are identical to the Zig source.
3. Each ported Zig `test` block becomes a Rust `#[test]`.
4. Doc comments (`///`, `//!`) are carried over. Every ported file starts with:

   ```rust
   //! <one line about the module>
   //!
   //! Ported from the Zig compiler's `lib/std/zig/llvm/<File>.zig` (Zig 0.17.1),
   //! https://codeberg.org/ziglang/zig, MIT licensed. See `UPSTREAM.md`.
   ```
5. `cargo check -p compiler-llvm-ir` and
   `cargo clippy -p compiler-llvm-ir -- -D warnings` pass, and
   `cargo test -p compiler-llvm-ir` passes.

## Conventions

- Every Zig fn has exactly one Rust counterpart, marked either
  `// zig: <File>.zig:<line> <zigName>` (fully ported) or with the body
  `todo!("port: <File>.zig:<line> <zigName>")` (stub; none remain).
- Roc's additions are marked
  `// zig: reference/<File>.zig:<line> <zigName> (Roc addition)`, with line
  numbers in `oracle/reference/<File>.zig`: before the item for a fn or decl
  only the reference has, and on the field, tag, match arm or statement for a
  hunk Roc added to an upstream item (then `<zigName>` is that item, or the
  added field or tag).
- Fixes gleamx made to the reference (`UPSTREAM.md`, "gleamx fixes") carry a
  `gleamx fix:` comment at every changed spot in both languages; a fn only the
  fixed reference has is marked
  `// zig: reference/<File>.zig:<line> <zigName> (gleamx fix)`.
- Line citations in `UPSTREAM.md` (`` `<File>.zig:<line> <anchor>` ``) are
  checked against the reference by `scripts/check_reference_citations.py`,
  which also moves them along after a reference edit (`--old <dir>`).
- `PORT_INVENTORY.md` is generated from these by
  `scripts/port_inventory.py ../../tools/upstream oracle/reference > PORT_INVENTORY.md`
  (it fails on a missing, duplicated or misnamed marker, and on a reference
  marker that does not point into the item it names).
- `src/ir.rs` is generated by `scripts/gen_ir.py oracle/reference/ir.zig`.
- Zig probes (`scripts/zig-probes/*.zig`) import the reference builder as the
  module `llvm_builder`; run them with `scripts/zig-probes/run.sh <probe>`
  (set `ZIG` when the toolchain is not at `../tools/zig/zig`, e.g. in a
  worktree).
- Helper macros: `crate::zig_enum!` (exhaustive enums: `BITS`, `ALL`,
  `from_raw`, `name`), `crate::packed_struct!` (`to_bits`/`from_bits`,
  `BITS`), `crate::extra_data!` (structs stored in extra arrays, field by
  field in Zig order), `impl_extra_word_*!`, `impl_packed_newtype!`,
  `crate::abbrev!` and `crate::block!` (bitcode records and blocks).
- Anonymous Zig types are named by their container path plus the field name
  (`Global.kind` → `GlobalKind`) or, for fn return types, plus the fn name and
  `Result` (`Constant.unwrap` → `ConstantUnwrapResult`,
  `getOrPutTypeNoExtraAssumeCapacity` → `GetOrPutTypeNoExtraAssumeCapacityResult`).
- Zig file-private declarations are `pub(crate)` (raised to `pub` where
  Rust's private-interface lint requires it). Zig top-level fns without a
  Builder receiver are associated fns on `Builder`.
- Zig field defaults are recorded as `/// Zig default: ...` doc comments (or a
  `Default` impl when every field has one); call sites spell out all fields.

## Deviations

General:

- `Builder.gpa`, `Options.allocator` and every `Allocator`/`Io` parameter are
  dropped. `Options.target` has no default (`&builtin.target` has no Rust
  equivalent); `Options::new(&target)` is `.{ .target = target }` with every
  other field at its Zig default, for struct update syntax. `deinit` consumes
  the builder; `clearAndFree` replaces each collection with an empty one.
- Declarations upstream never uses (Zig only compiles what is referenced) are
  ported like the rest and carry `#[allow(dead_code)]` with a comment saying
  so: the `nextMut` of `Type`/`Constant`/`Metadata`/`Function`'s
  `ExtraDataTrail`, `FunctionAttributes.Wip.ensureTotalLength`,
  `Metadata.Formatter.FormatData.Node.u32` and `ir.zig`'s
  `ConstantArrayAbbrev`. So does `DataLayout.PrimitiveSpec.Context`, whose
  role the `bit_width` key of `DataLayoutPrimitiveSpecMap` plays. The helpers
  `zig_enum!` generates for every enum (`BITS`, `ALL`, `from_raw`, `name`)
  are allowed to go unused, like a derive.
- `Metadata.String.Adapter` (`MetadataStringAdapter`) holds the two string
  tables instead of the builder, so `metadataString` and
  `trailingMetadataStringAssumeCapacity` can use it while
  `metadata_string_map` is borrowed mutably.
- Rust-only modules not in the layout table: `src/packed.rs` (the
  `PackedField` trait, `packed_struct!`, `zig_enum!`) and `scripts/`.
- Zig models of `std` types the builder reads live next to their users:
  `Target`, `TargetCpu`, `TargetCpuArch`, `TargetOsTag`, `TargetAbi`, ...,
  `SemanticVersion`, `Endian` (target.rs), `SymbolVisibility` (global.rs),
  `StdLangSignedness` (constant.rs). CPU features are a set of feature names
  checked per arch family (`target.cpu.has(family, feature)`).
- Digit tags `Constant.@"0"`/`@"1"` (and `Value`'s) are `ZERO`/`ONE`.
- `Metadata.unused` (`enum(u1) { unused }`) is not a field; bit 31 of
  `Metadata::to_bits` is always zero. Zig padding fields (`_: uN`) are named
  `unused`/`_padding`.
- Extra-array trails: `trail.next(len, T, ...)` returns `Vec<T>` (a copy) and
  `nextMut` returns the raw `&mut [u32]` words, since `[u32]` cannot be viewed
  as `[T]` without `unsafe`. Likewise fns that return `[]const T` views of an
  extra array (`Type.functionParameters`, `Type.structFields`,
  `Attributes.slice`, ...) return `Vec<T>`. Hot loops use the Rust-only
  `next_into(len, ..., &mut buffer)` instead, which refills a buffer the loop
  reuses (`toBitcode`'s function block loop).
- Every hash map hashes with `crate::intern::FastHashBuilder` (foldhash with
  its fixed seed) instead of Zig's Wyhash/`AutoContext` hashes, and interning
  hashes use `crate::intern::hash_of` (64-bit foldhash) instead of truncated
  Wyhash. Hash values never reach the output. Distinct metadata nodes added with
  `metadata_map.entries.addOneAssumeCapacity()` are never findable by lookup
  (in Zig their stored hash is undefined).
- Formatters: Zig format data holding a mutable `*Builder` (constants,
  values, instruction indices) hold `RefCell<&mut Builder>`, and their `fmt`
  takes `&mut Builder`; `Metadata.Formatter` keeps its mutable state in
  `Cell`/`RefCell`. Fns taking a comptime format string plus arguments
  (`fmt`, `strtabStringFmt`, `metadataStringFmt`) take `std::fmt::Arguments`.
  Unquoted raw string output goes through `String::from_utf8_lossy` because
  `fmt::Write` is UTF-8 only (escaped output is ASCII and unaffected).
- Floating-point constants: f16 as `u16` bits, f80 and f128 as `u128` bit
  patterns. A `comptime_float` parameter is either an `f64` (the convenient
  entry point) or a `ComptimeFloat` (see `constant.rs` below).
- `dump`/`printToFile`/`printToFilePath` take `std::io::Write`/`Path` instead
  of `Io.File`/`Io.Dir` and a buffer.

Per region:

- `bitcode_writer.rs`: the word buffer grows with `std.ArrayList`'s policy
  (`growCapacity`: +50% plus a cache line of words, through the private
  `append`/`ensure_unused_capacity`) instead of `Vec`'s doubling, so its
  capacity and the peak memory of `toBitcode` follow upstream's. `writeBits`
  handles a write that does not complete a word inline and leaves the rest
  of upstream's body to `write_bits_slow`.
- `bitcode_writer.rs`: `writeBits`/`writeVbr` take `u64` (all callers pass at
  most 64 bits; zero-extension is Zig's widening to `BufType`), and
  `BufType`/`bufValue` are `PackedField::to_packed`. `fixed_runtime: type` is
  `WidthType` (`Type`, `FunctionAttributes`). `Error` is uninhabited.
  `BlockWriter` holds `&mut BitcodeWriter`, so upstream's direct
  `bitcode.writeBits` calls while a block is open become
  `block.bitcode.write_bits`. `abbrevId` is the compile-time
  `BlockAbbrev::ABBREV_ID`. The `get(param: anytype)` adapters are the
  `Adapter` trait (one method per adapted type, identity defaults), and each
  record field type knows its adapter method via `AbbrevValue`.
  `writeAbbrevAdapted` is generic over the adapter (`anytype` upstream), and
  its `inline for` over the record's fields is `Abbrev::visit_fields`, which
  calls an `AbbrevFieldVisitor` with each field, statically typed, in
  declaration order; each field takes the next non-literal op, exactly as
  upstream's loop over `ops` assigns them. The writer's `ids` (a gleamx fix)
  renumber the values of a runtime width type; Zig's `id(value: anytype)` is
  `id<T: WidthValue>`, and `writeAbbrevAdapted`'s
  `self.bitcode.id(adapter.get(param))` wraps the caller's adapter in
  `WriterIdAdapter`, which renumbers `Type`s through the new
  `Adapter::type_` (identity by default, so `Type` is adapted rather than in
  `ir.rs`'s identity list).
- `ir.rs`: `@Int(.unsigned, @bitSizeOf(Builder.Alignment))` fields are `u8`,
  `u28` is `u32`; `std.dwarf` literals are inlined (`LANG.C99` = 0x0c,
  `TAG.base_type` = 0x24).
- `data_layout.rs`: `PrimitiveSpec.Map` (keys compared by bit width) is
  `IndexMap<u32, DataLayoutPrimitiveSpec>`; `default_*_specs` are associated
  consts built from `Alignment` log2 literals (checked by a test).
- `string.rs`: `stringNull` takes `&CStr`.
- `attribute.rs`: the non-exhaustive `Attribute.Kind` is the newtype
  `AttributeKind` with a `NAMED` table and `name()`; `ATTR_KIND` is
  `AttributeKindAttrKind` (camel-case lint); `Attribute.none: noreturn` is
  `None(Infallible)`; the `initializes` payload is the index newtype
  `AttributeInitializes` (a gleamx fix, see `UPSTREAM.md`; upstream's
  `[]const [2]u64` would have been `&'static [[u64; 2]]`), whose `len`/`get`
  read the interned ranges; `Attribute.RangeBound` is `AttributeRangeBound`,
  holding the bound's limbs and sign instead of a `big.int.Const`;
  `FunctionAttributes.Wip.finish` takes `&mut self` to reproduce upstream's
  in-place sort of each map's values.
- `global.rs`: `CallConv` (non-exhaustive `enum(u10)`) is a `u16` newtype with
  a `NAMED` table and `name() -> Option<&str>`. The per-target `AddrSpace`
  namespaces are unit structs with associated consts (`AddrSpaceX86::GS`;
  `AddrSpace.x86_64` is the alias `AddrSpaceX8664`).
- `intrinsic.rs`: `Intrinsic::name()` is the bare tag text (`"memcpy"`);
  `getIntrinsic` adds the `llvm.` prefix. The `signatures` table is exposed as
  the stub `Intrinsic::signature(self)`.
- `function.rs`: `Function::new(global, strip)` fills in Zig's field defaults.
- `types.rs`: the anonymous `kind: enum { abi, pref }` parameter of
  `Type.alignment` is `TypeAlignmentKind`.
- `metadata.rs`: `DIFlags`/`DISPFlags` fields are snake_case (`virtual_`);
  their `format` prints the Zig names. `Formatter.fmt(node: anytype)` takes a
  `MetadataFormatterFmtNode` enum.
- `constant.rs`: `Value.typeOfWip` stays a stub; it needs `&mut Builder`
  through a `&WipFunction`, which phase 2 must resolve (e.g. by taking
  `&mut WipFunction`).
- `global.rs`: Zig's `globals.setKey` (in `Global.Index.renameAssumeCapacity`) is
  `IndexMap::replace_index`, which panics instead of corrupting the map if the
  new name is already taken.
- `global.rs` (phase 2): `addFunctionAssumeCapacity` and
  `Global.Index.toNewFunction` leave `Function.strip` `undefined` upstream;
  the port passes `true` (it is only read after `WipFunction.finish` sets it).
- `global.rs`/`types.rs` (phase 2): the uniquified names of
  `addGlobalAssumeCapacity` and `opaqueTypeAssumeCapacity`
  (`"{s}.{d}"` via `strtabStringFmtAssumeCapacity`/`fmtAssumeCapacity`) are
  built by appending the name's raw bytes and `.{d}` and then interning the
  trailing string, so non-UTF-8 names stay byte-exact.
- `constant.rs`: `fpConst(ty, comptime val: comptime_float)` has three Rust
  entry points. `fp_const(ty, f64)` is `fpConst` for a `comptime_float` that
  is exactly an `f64`. `fp_const_f128(ty, ComptimeFloat)` keeps Zig's full
  `f128` precision: `ComptimeFloat` (`builder/comptime_float.rs`, a Rust-only
  model of `comptime_float`) is an `f128` built from a Zig float literal
  (`ComptimeFloat::parse`, decimal or hex, rounded like
  `std.fmt.parseFloat(f128, ...)`), from a `(negative, exponent, mantissa)`
  triple, from `f128` bits or from an `f64`, and its `to_f16_bits`/`to_f32`/
  `to_f64`/`to_f80_bits` are `@floatCast` from `f128` (to nearest, ties to
  even, computed exactly with big integers); `fp_const` goes through it.
  `fp_const_bits(ty, u128)` takes the target format's raw bits for every
  float type (exact), next to the per-kind constructors (`half_const` ...
  `ppc_fp128_const`, also exact). As in Zig, `ppc_fp128` gets
  `.{ @as(f64, val), -0.0 }` and `bfloat` goes through `f32`. Reference bits
  for literals that need `f128` precision (double rounding through `f64`
  would differ), ties, overflow and subnormals of every format come from
  `scripts/zig-probes/fp_const_f128.zig`, checked in as
  `fp_const_f128.expected`.
- `constant.rs`: `intConst`/`intValue`'s `value: anytype` is
  `impl Into<IntConstValue>`: a Rust integer becomes `IntConstValue::Small`
  (sign and `u128` magnitude, the stack-allocated `big.int.Mutable` of
  upstream), a `BigInt`/`BigUint` becomes `IntConstValue::Big`. Small values
  are canonicalized in `u128` arithmetic by the Rust-only
  `small_int_const_assume_capacity` (no heap allocation); big ones by
  `bigIntConstAssumeCapacity` with `num-bigint`. Both then intern the
  canonical limbs through the Rust-only `int_limbs_const_assume_capacity`, the
  lookup-and-append half of `bigIntConstAssumeCapacity`, so both paths store
  and find the same constants. A test checks the two canonicalizations agree.
- Reference values for the phase 2 type/constant/global tests come from
  `scripts/zig-probes/types_constants_globals.zig`; its output is checked in as
  `types_constants_globals.expected` and compared section by section.
- `wip.rs` (phase 2): `Value.typeOfWip`, `Function.Instruction.Index.typeOfWip`
  and `hasResultWip` take `&mut WipFunction` (upstream: `*const WipFunction`),
  because computing a result type may intern it in `wip.builder`
  (`ptrTypeAssumeCapacity`, `structTypeAssumeCapacity`, ...). This resolves the
  `constant.rs` note above.
- `wip.rs` (phase 2): `WipFunction.init` starts `cursor` at the beginning of
  the entry block (upstream: `undefined`). Words upstream leaves `undefined`
  are `0`: the `data` of `ret void`/`unreachable`, the case and incoming words
  reserved by `switch`/`phiTag` until `addCase`/`WipPhi.finish` fill them, and
  the padding fields of `MemoryAccessInfo`, `Alloca.Info` and `Call.Info`.
- `wip.rs` (phase 2): `WipFunction.finish` moves `function.instructions` out of
  the builder, fills it, and stores it back with the other fields at the end
  (upstream appends through a `*Function` while also calling into the
  builder). Its local `wip_name.map` takes the builder as a parameter, and
  interns `name ++ sep ++ counter` with `string` instead of
  `fmt("{f}{s}{f}", ...)`, which leaves the builder in the same state and
  avoids the lossy UTF-8 formatting of raw names.

Roc additions:

- `Comdat.SelectionKind` is `ComdatSelectionKind` (`zig_enum!`) and
  `Comdat.Index` the newtype `ComdatIndex` (`NONE` = `maxInt(u32)`);
  `comdatId` is `Builder::comdat_id`.
- `WipFunction.layoutBlocksInReversePostorder` rebuilds `blocks` from the new
  order (upstream copies through a scratch slice) and its local `Frame` is a
  fn-local struct; `flushEntryAllocas` inserts the reversed entry allocas
  with `Vec::splice` (upstream: `copyBackwards` and a fill).
- Debug dumps for the `toBitcode` differential harness
  (`tests/golden_bitcode/harness/`) record `dwarf_source_language`, the
  comdats, and each variable's and function's comdat.

Phase 2, `intrinsic.rs`:

- `Intrinsic.signatures` (an `EnumArray`) is `Intrinsic::signature`, an
  exhaustive `match` whose arms are promoted `&'static IntrinsicSignature`
  constants (marked `#[rustfmt::skip]` to keep upstream's one-param-per-line
  layout). The `memory` and `align` payloads are the private consts
  `MEMORY_ALL_NONE`, `MEMORY_ARGMEM_READWRITE`, ..., `ALIGN_4` because
  `AttributeMemory::all` and `Alignment::fromByteUnits` are not `const fn`;
  a test pins each against the Zig expression. `scripts/check_intrinsics.py`
  cross-checks the enum and the table against `Builder.zig`.
- `getIntrinsic`: the `BufferFirstAllocator` stack buffer is dropped; unset
  `param_types` start as `Type::NONE` instead of `undefined`; the anonymous
  `attributes` struct is the fn-local `GetIntrinsicAttributes` (its `deinit` is
  `Drop`).
Phase 2, textual IR output (`print.rs` and the `format` fns):

- `Metadata.Formatter` does not store its `builder`: `print` keeps using the
  builder mutably while the formatter is alive. `MetadataFormatter` holds only
  `need_comma` and `map`; `fmt`, `fmt_local`, `ref_unwrapped` and
  `specialized` take the builder as a parameter, and
  `MetadataFormatterFormatData` carries it as `builder: RefCell<&mut Builder>`
  (so it is no longer `Copy`). `specialized` resolves every field's node
  first, in field order, then prints, as upstream does.
- `print` splits upstream's multi-argument `w.print` calls into consecutive
  writes, since each value/constant formatter borrows the builder mutably.
  Metadata nodes are still numbered (`refUnwrapped`) in upstream's order, so
  the text is identical. The body of the loop over the formatter's map is the
  private helper `print_metadata_map_entry`.
- `w.print("lit{f}lit{d}", .{ a, b })` in `print` and the `format` fns is
  `put!(w; "lit", a, "lit", b)` (`print.rs`): the format string split at its
  placeholders, each piece written in order through the crate-private
  `FormatTo` trait, which every formatter implements with the body of its
  `Display` impl and integers implement with `itoa` (`write_int`). This skips
  `core::fmt`'s runtime argument handling (Zig's format strings are comptime).
  `write!` remains where a placeholder has a format spec (`{x:02X}`) and in
  cold code. A formatter argument is now built just before it is written
  instead of before the whole call; building one never writes, and the
  metadata formatters still number nodes in upstream's order.
- `Metadata.Formatter.map` is a `crate::intern::ArraySet` (keys in
  insertion order plus a table of `u32` indices, the layout of Zig's array
  hash map) instead of an `IndexMap`, which stores a 64-bit hash per entry
  and a `usize` per slot. It holds every numbered node (231,000 in the
  benchmark module), so this cuts `print`'s peak memory and cache misses.
  Its key (`MetadataFormatterMapKey`) holds `Metadata` and the
  `Metadata.Optional` fields of a location as their packed 32-bit words, as
  Zig stores them (20 bytes instead of 28).
- `Metadata.Formatter.specialized` takes its fields as an array (generic over
  its length, like upstream's comptime argument struct), resolves them into a
  stack array of that length, and writes each `name ++ ": "` prefix as the
  name and `": "` (`MetadataFormatterPrefix`).
- `printEscapedString` writes each run of bytes it prints as is with one
  `write_str`; `Type.format` finds the names of the predefined types by index
  (`Type::NAMED` is in index order, checked by a test); integer constants
  whose magnitude fits in one limb print without a `BigInt`.
- `print` clones each `Function` before printing it (upstream copies the
  struct, whose slices still point into the builder); value formatting needs
  `&mut Builder` while the instructions are read. Printing never changes a
  function, so the snapshot is exact.
- `printToFile` renders the whole module into a `String`, then writes and
  flushes it (upstream streams through a 4000-byte buffer). `dump` writes to
  the locked stderr and ignores errors.
- `print` sets `print_global_slots` (a gleamx fix: the numbers of unnamed
  globals), calls the private `print_module`, which holds the rest of
  upstream's `print`, and then resets the field: the `defer` of the reference,
  which the `?` returns of a single fn could skip.
Phase 2, `bitcode.rs` (`toBitcode`):

- The local `ConstantAdapter`, `MetadataAdapter` and `FunctionAdapter` are
  private structs implementing `bitcode_writer::Adapter`. Upstream's
  `FunctionAdapter.getOffsetConstantIndex` reads a nonexistent
  `adapter.constant_adapter` field (Zig never compiles it: no function block
  record has a `Constant` field); the port uses
  `metadata_adapter.constant_adapter`.
- `typeOf` takes `&mut Builder`, so the operand types of `alloca`,
  `indirectbr`, `switch` and `va_arg`, the debug value types, and the
  metadata `constant` type are computed just before the adapter borrows the
  builder, and each defined function is cloned before its block is written
  (upstream iterates over copies of the `Function` structs). Output is
  unchanged.
- The forward-reference helpers of the reference (a gleamx fix:
  `pushValueAndType`, `writeFunctionRecord`, `writeCallRecord`) are
  `Builder` methods there, for `typeOf`; in Rust they are free fns that take
  `forward_types` instead: the types of the instruction's forward-referenced
  `pushValueAndType` operands, which the function block loop computes, in
  record order, before its adapter borrows the builder. The operands come
  from the Rust-only `value_and_type_operands`, which lists the operands
  LLVM writes with `pushValueAndType` for each instruction tag. Zig's
  `[Abbrev.ops.len - 1]?Value` is a slice whose length is asserted, and
  `writeCallRecord`'s duck-typed `params` is the private trait `CallAbbrev`
  (implemented by `ModuleBlockFunctionBlockCall` and
  `ModuleBlockFunctionBlockCallFast`).
- The bitcode type ids (a gleamx fix, `typeBitcodeIds`) are read through the
  open block's writer (`block.bitcode.id(ty)`), as in the reference; so
  `push_value_and_type` takes the function block, and `abbrev_operands` the
  writer, which it applies through the Rust-only `TypeIdAdapter`.
- The loops over variables and functions that write GLOBALVAR and FUNCTION
  records iterate by index: a global's partition (a gleamx fix) interns a
  strtab string, which needs `&mut Builder` inside the loop.
- `value_and_type_operands` fills a buffer the function block loop reuses,
  and the loop keeps `forward_types` and the call argument, GEP index and phi
  incoming buffers across instructions. Its forward-reference filter skips
  constant operands, whose ids are below `firstInstr`, without computing
  their id. `writeCallRecord` and `value_and_type_operands` count the fixed
  call parameters with the Rust-only `Type::function_parameters_len`
  (upstream's `functionParameters(...).len`, without copying them).
- `std.math.big.int.Const.toInt` and `writeTwosComplement` (with its
  `fitsInTwosComp` assertion) are reimplemented over the `u64` limbs; the
  `std.dwarf.ATE`/`TAG` values are inlined.
