# Upstream sources of `compiler-llvm-ir`

This crate is a Rust port of the Zig compiler's LLVM IR builder plus the
additions Roc made in its vendored copy. This file records where the code came
from, what was merged, which LLVM it targets, the bugs the differential oracle
found in the reference, and how to pull in future upstream changes.

## Sources

| Source | Version | Path |
|---|---|---|
| Zig (upstream) | 0.17.1 release, `zig-x86_64-linux-0.17.1.tar.xz`, sha256 `3581863e3cbcfd0fce0efc682ce7e9e93da96668a977791d356a26d2a7e9b17a` | `lib/std/zig/llvm/{Builder,ir,bitcode_writer}.zig` |
| Roc | roc-lang/roc @ `4962c6b3f15027bb55c52c438d46b2333b9cbcea` | `vendor/llvm_ir/{Builder,ir,bitcode_writer,upgrade_test}.zig` |

Both are MIT licensed (Copyright (c) Zig contributors). Local copies live in
`../tools/upstream/` and `../tools/roc-src/vendor/llvm_ir/`.

### History of Roc's copy

Roc's history (fetched from GitHub, since the local checkout is shallow)
explains which differences from Zig 0.17.1 are Roc's own:

- `23ebb131cd` (2026-06-01) "Update vendored LLVM IR builder to Zig 0.16.0":
  byte-identical to Zig 0.16.0's files apart from the attribution header and
  the `@import("std")` line.
- `50c2792fc8` (2026-10-05) "Migrate vendored LLVM IR builder ... to Zig 0.17":
  replaced the base with a Zig 0.17 *development* snapshot, then re-applied
  Roc's changes.
- Roc's own changes, in order: `0280b3b62d`/`1999c1777a` (doc comments, lint
  deletions), `ae7e248db3`/`73b46e785c` (`Options.data_layout`),
  `af4a30e279` (explicit error sets), `bdfa31d165` (debug intrinsic locations),
  `89f0d679b2`/`9520493685` (entry allocas, shuffle result type, module asm
  accumulation), `9520493685` (DW_LANG_Roc), `6a4c57518a` (`nanConst` compile
  fix), `0833d310c2`/`f7fc21a3b6` (deleting ~75 unused APIs),
  `b31a806fca`/`50159c1c68` (lifetime intrinsics), `ee941b6468` (comdats),
  `625863a4c1` (open phis, block layout, phi self-reference),
  `6ccfe57c33` (`extraData` public), `82f50adc98` (re-adds upstream's
  `debugLexicalBlock`, unchanged).

So a hunk where Roc's text differs from 0.17.1 is either a Roc change (listed
above) or older upstream code from the 0.17 development snapshot that Zig
changed again before 0.17.1. Only the former are Roc additions.

## Decision

Port **upstream Zig 0.17.1 as the base** and layer Roc's additions and fixes on
top. Nothing upstream has is removed. Where a Roc change touches code upstream
also has, Roc's behaviour is taken and any upstream functionality Roc dropped is
kept. The merged result is the reference used by the oracle:
`oracle/reference/{Builder,ir,bitcode_writer}.zig` (plus Roc's
`upgrade_test.zig` and a `mod.zig` test root). The Rust port follows the
reference.

The reference files start with a 24-line attribution header, so
`reference/Builder.zig` line N corresponds to `../tools/upstream/Builder.zig`
line N - 24 up to the first Roc insertion (line 43); later lines shift further.
`PORTING.md` uses upstream line numbers.

## Roc additions and fixes merged into the reference

Line numbers are in `oracle/reference/Builder.zig` unless another file is named.
15 functional additions, all merged:

1. **`Options.triple`** (115): overrides the triple derived from `target`;
   applied in `init` (10477).
2. **`Options.data_layout`** (117): overrides the data layout derived from
   `target`; `init` parses it with `DataLayout.parseString` (10466).
3. **Comdats.**
   - `Builder.comdats` field (75), initialised in `init` (10435), freed in
     `deinit` (10600). `clearAndFree` also clears it (10547); Roc deleted
     `clearAndFree`, so this line is a merge-time addition.
   - `Builder.Comdat` with `SelectionKind` (`any`=1 ... `samesize`=5) and
     `Comdat.Index` (3890).
   - `Variable.comdat` (3805) and `Variable.Index.setComdat` (3882);
     `Function.comdat` (5506) and `Function.Index.setComdat` (5561).
   - `addComdat` (10962).
   - Printing: `$name = comdat <kind>` lines (11485); `printComdat` (12535),
     called for variables (11525) and functions (11626), printing `comdat` or
     `comdat($other)`.
   - Bitcode: `comdatId` (15142); one MODULE_CODE_COMDAT record per comdat
     (15714); the comdat id in GLOBALVAR (15778) and FUNCTION (15823) records.
   - `ir.zig`: `ModuleBlock.Comdat` abbreviation (314) registered in
     `ModuleBlock.abbrevs` (162); the comdat operand of `Variable` and
     `Function` changed from `literal 0` to `vbr 16` with a `comdat: u32` field
     (253/270, 291/309); COMDAT doc comment.
4. **`lifetime.start` / `lifetime.end` intrinsics** in LLVM 22's
   pointer-only shape (enum 3939, signatures 4310, 4317).
5. **Entry allocas**: `WipFunction.entry_allocas` (6671), `allocaInEntry`
   (7140), `flushEntryAllocas` (7159), flushed at the start of `finish` (7947),
   freed in `deinit` (8482).
6. **`shuffleVector` interns its result type** before `typeOfWip` needs it
   (7019).
7. **Open phis**: `WipFunction.openPhi` (7564), `WipPhi.finishOpen` (7531),
   `WipFunction.abandoned_extra_len` (6674) subtracted when `finish` sizes the
   final extra array (8034).
8. **Reverse-postorder block layout** in `finish`: `blockSuccessor` (7820),
   `layoutBlocksInReversePostorder` (7856), called from `finish` (7948). This
   changes output order whenever blocks are not created in reverse postorder.
9. **Phi self-reference fix** in the bitcode phi record: a zero relative
   offset is encoded as 0, not as "minus zero" (17167).
10. **Forced debug locations on debug intrinsics**: `callInner` takes
    `force_debug_location` (7611); `callIntrinsic` sets it for `dbg.declare` and
    `dbg.value` when a location is set (7687); `addInst` delegates to
    `addInstInner` (8626) which honours it (8648). `call` and
    `callIntrinsicAssumeCold` (an upstream function Roc deleted) pass `false`.
11. **`WipFunction.extraData` is `pub`** (8741).
12. **`finishModuleAsm` accumulates** successive contributions, inserting
    newlines between them (10628).
13. **Explicit `Allocator.Error || error{WriteFailed}` error sets** on
    `Metadata.Formatter` (10243, 10301, 10331, 10365). Type-level only.
14. **DWARF source language** (Roc hardcoded `0x49`, DW_LANG_Roc; upstream
    `std.dwarf.LANG.C99`), generalised as requested:
    `Options.dwarf_source_language: u16 = std.dwarf.LANG.C99` (120), stored in
    `Builder.dwarf_source_language` (43, set in `init` at 10394). Text: C99
    prints as upstream did (`DW_LANG_C99`), any other code as a decimal integer
    (12201), which LLVM accepts. Bitcode: the COMPILE_UNIT abbreviation's
    source-language operand changed from a literal to `fixed 16` with a
    `source_language` field (`ir.zig` 1701/1725; written at 16256). The
    compile-unit abbreviation definition therefore differs, byte for byte, from
    both upstream and Roc.
15. **`nanConst` compile fix** for `ppc_fp128`: `@splat(std.math.nan(f64))`
    (11124). Upstream 0.17.1 does not compile when `nanConst` is referenced; Roc
    fixed it (`6a4c57518a`) and later deleted the function, so the fix is
    carried over without the deletion.

Also brought over: Roc's MIT attribution header (one per file, rewritten to
name both sources) and `upgrade_test.zig` (both tests pass). Upstream has no
test blocks in these three files; its only test is the reference block in
`lib/std/zig/llvm.zig`, mirrored in `reference/mod.zig`, which also references
every public declaration so the compiler analyses all of them (this is how
item 15 was found).

### Roc hunks judged not to be additions, or unsafe

- **Data-layout parsing** (Roc's `.fromByteUnits(parseInt(...))` without
  `@divExact(..., 8)`, no `a:` aggregate spec, `specs.put` instead of
  `getOrPut` + key update, `getIntegerSpec`/`getVectorSpec` signatures). This is
  the 0.17 development snapshot's code, not a Roc change; 0.17.1 fixed it.
  Taking Roc's text would make every parsed alignment 8x too large (LLVM data
  layout alignments are in bits), drop `a:` and ignore user overrides of
  default specs. Upstream kept.
- **`convTag` / `WipFunction.conv` signedness**. Roc's single `signedness`
  parameter is also the development snapshot's code. 0.17.1 takes
  `val_signedness` and `ty_signedness`; with both equal it produces exactly
  Roc's result (`trunc nuw` / `trunc nsw` / `trunc`), so it is a strict
  superset. Upstream kept.
- **Deletions** (~1,700 lines, ~75 APIs, `ConstantArrayAbbrev`,
  `FunctionAttributes.Wip.ensureTotalLength`, `phiFast`,
  `callIntrinsicAssumeCold`, `printToFile*`, `dump`, ...): not taken.
- **Lint doc comments** on upstream declarations: not taken (no behaviour).

## LLVM version

The bitcode targets **LLVM 22**. Verified three ways:

- Roc builds Zig 0.17.1 against `llvmPackages_22` (`roc-src/src/zig-0.17.nix`).
- The Zig 0.17.1 binary embeds Clang/LLVM **22.1.8** (`zig cc --version`).
- `oracle/llvm_check.sh` runs every golden through LLVM **22.1.8**
  (`nix shell nixpkgs#llvmPackages_22.llvm`), comparing value names too; 153
  of 155 cases pass, and the other two are invalid IR by construction (see
  "Known reference bugs").

The bitcode itself carries no LLVM version: the IDENTIFICATION block holds the
caller's `Producer` string and epoch 0, and the module block is version 2.
A few encodings postdate LLVM 22 (`denormal_fpenv`, `nooutline`); see below.
The `memory` attribute layout predated it until the gleamx fixes.

## gleamx fixes

Bugs in the reference that gleamx fixes **in the reference itself**
(`oracle/reference/Builder.zig`) and, the same way, in the Rust port, so the
reference stays the specification and the goldens it writes are valid LLVM 22
IR. Every changed spot carries a `gleamx fix:` comment in both languages; the
two new reference fns are marked `// zig: reference/Builder.zig:<line> <name>
(gleamx fix)` in Rust, which `scripts/port_inventory.py` checks like a Roc
addition. When merging a new upstream release (below), keep these fixes unless
upstream fixed the same bug.

### Text (`print`) fixes

Each was found by `oracle/llvm_check.sh` (LLVM 22.1.8); the case now passes
it. "Rule" is the LLVM 22 behaviour the old output violated.

| Case | Bug | LLVM 22 rule | Fix |
|---|---|---|---|
| `module_named_metadata_escaped` | A named-metadata name that is not a valid identifier was printed as a quoted string (`!"needs\\escape" = ...`). | Named metadata is a `!name` token (`[-a-zA-Z$._][-a-zA-Z$._0-9]*`, with `\XX` escapes the lexer decodes); there is no quoted form, so `llvm-as` failed with "expected integer". | New `printMetadataIdentifier` (Rust `Builder::print_metadata_identifier`), the equivalent of LLVM's `printMetadataIdentifier`: `!needs\5Cescape`. |
| `globals_take_name` | `Global.Index.takeName` renamed the donor to the empty string, printed as `@ = ...`. | `@` alone is not a global name ("expected top-level entity"). LLVM's `Value::takeName` leaves the donor *unnamed*, which LLVM numbers (`@0`), and if the donor has no name the receiver ends up unnamed too. | `takeNameAssumeCapacity` gives the donor the next unnamed id with the new `makeAnonAssumeCapacity` (the same id assignment `addGlobal` does for `.empty`; unnamed globals keep theirs) and makes the receiver unnamed when the donor was unnamed (or named ""). Bitcode unchanged (both forms have no name). Renaming an unnamed receiver exposed a second bug, fixed in `renameAssumeCapacity`: releasing an unnamed id moved the last unnamed global into it with a recursive rename, which released that id again and cascaded until `next_unnamed_global` underflowed (a panic whenever an unnamed global other than the last was renamed). It now moves the last global with one `setKey`. No golden can show the unnamed-receiver case as valid IR (see the numbering limitation below), so `reference/gleamx_test.zig` and the Rust test `take_name_leaves_donor_unnamed` pin it. |
| `attributes_nofpclass_multiple` | `nofpclass( infzero)`: a space before the first class name and none between names. | `nofpclass(...)` takes space-separated class names (LLVM prints `nofpclass(inf zero)`); "expected nofpclass test mask". | Write the space between names, not before the first. |
| `attributes_allockind` | `allockind(",allocuninitialized")`: a comma before the first kind and none between kinds. | The string is a comma-separated kind list (`allockind("alloc,uninitialized")`); "unknown allockind". | Write the comma between kinds, not before the first. |
| `attributes_call_conv_not_in_llvm22` | `webkit_jscc`, `avr_builtincc`, `msp430_builtincc`, `m68k_intrcc`, `riscv_vectorcallcc` were printed by Zig tag name. | LLVM 22 has no such keywords (`WebKit_JS` is obsolete, `AVR_BUILTIN`/`MSP430_BUILTIN`/`M68k_INTR` never had one, `RISCV_VectorCall` is `riscv_vector_cc`); "expected type". Any convention can be written as `cc<N>`. | Print these five as `cc12`, `cc86`, `cc94`, `cc101`, `cc110`. The numbers are the enum values, which match LLVM 22's `CallingConv::ID`s (`IR/CallingConv.h`: `WebKit_JS = 12` (commented out, obsolete), `AVR_BUILTIN = 86`, `MSP430_BUILTIN = 94`, `M68k_INTR = 101`, `RISCV_VectorCall = 110`) and are what the bitcode already writes; `llvm_check.sh` confirms text and bitcode agree. |
| `inst_br_weights` | `br ..., , !prof !0`: a doubled comma. | A metadata attachment follows one comma ("expected metadata after comma"). | The prefix was `", !prof "` while the metadata formatter already writes `", "` (`need_comma`); use `"!prof "` as `switch` does. |
| `inst_switch_unpredictable` | `]!unpredictable !{}`: no comma. | Attachments are `, !kind !node` ("expected instruction opcode"). | Write `", !unpredictable !{}"`, as `br` does. |
| `debug_file_no_directory` | `DIFile` without a directory left out `directory:`. | `filename:` and `directory:` are `REQUIRED` in `LLParser` ("missing required field"); `""` parses as null. | `Metadata.Formatter.specialized` prints a required field whose value is none as LLVM prints null: `directory: ""` (also `filename: ""`). |
| `debug_subroutine_type_null` | `DISubroutineType` without a types tuple printed `!DISubroutineType()`. | `types:` is required; `null` is allowed. | Same mechanism: `types: null`. |
| `debug_types_file_line` | `DICompositeType`/`DIDerivedType` printed no `file:`/`line:`, and vector types no `flags: DIFlagVector`, while the bitcode records all three, so text and bitcode described different nodes. | Text and bitcode must describe the same module (`llvm_check.sh` compares their disassemblies). | Print `file:` and `line:` from the node (line 0 is left out, as LLVM does) and `flags: DIFlagVector` for `composite_vector_type`, matching the bitcode record. |
| `debug_lexical_block` | `DILexicalBlock` was printed `distinct` while the bitcode records it uniqued. | `DILexicalBlock` may be uniqued or distinct (`GET_OR_DISTINCT`); the two forms are different nodes, so text and bitcode disagreed. | `debugLexicalBlock` creates the node uniqued (`metadataSimple`: equal arguments return the same node), so the text now prints it uniqued, `!DILexicalBlock(...)`, which LLVM 22 accepts and verifies; the bitcode (distinct bit 0) is unchanged. (LLVM's own `DIBuilder` makes lexical blocks distinct; a caller that needs two blocks at the same scope, line and column must currently vary one of them.) |
| `debug_tuple_none_entries` | A `none` entry of `metadataTupleOptionals` printed as some other element (`!{!"a", !"a", ...}`). | A missing tuple operand is `null`, as the bitcode records. | `print` read the tuple elements as `Metadata`, dropping the `is_none` bit of `Metadata.Optional`; read them as `Metadata.Optional` and print `null` for none. |
| `debug_required_fields_none` (new) | Same class as `debug_file_no_directory`: `DIFile` without a filename, `DIDerivedType` without a base type (`void *`) and `DIEnumerator` without a name left out their fields. | `filename:`, `baseType:` and `DIEnumerator`'s `name:` are `REQUIRED` (checked with `llvm-as`: "missing required field"). | Printed as `filename: ""`, `baseType: null`, `name: ""` by the same `specialized` table. |
| `intrinsics_metadata_string_operand` (new) | A bare metadata string as a call operand (`metadataString(...).toMetadata().toValue()`, the usual form of a `llvm.type.test` type id) made `print` assert: `fmtLocal` passed it to `refUnwrapped`, whose `Metadata.tag` only accepts nodes. No golden could exist. | `call i1 @llvm.type.test(ptr %0, metadata !"_ZTS1A")` is valid IR. | `fmtLocal` maps a string to the new node kind `local_string`, printed like the other local metadata operands: `metadata !"_ZTS1A"`. The bitcode already handled it. |

### LLVM 23 attributes (`attributes_function_not_in_llvm22`)

The reference (like upstream Zig 0.17.1) has two attribute kinds LLVM 22 does
not know: `denormal_fpenv` (`ATTR_KIND_DENORMAL_FPENV = 106`) and `nooutline`
(`ATTR_KIND_NOOUTLINE = 107`). LLVM 22.1.8's `LLVMBitCodes.h` ends at
`ATTR_KIND_NO_CREATE_UNDEF_OR_POISON = 105`; both kinds were added on LLVM's
main branch after `release/22.x` branched, so they are LLVM 23 features, not
attributes that never existed:

- `denormal_fpenv`: llvm/llvm-project#174293 "IR: Promote "denormal-fp-math"
  to a first class attribute" (commit `2502e3b`, February 2026). In LLVM 23 it
  is an **int** attribute carrying the denormal modes
  (`denormal_fpenv(preservesign,preservesign)`,
  `denormal_fpenv(float: ...)`); LLVM 22 expresses the same thing with the
  string attributes `"denormal-fp-math"` and `"denormal-fp-math-f32"`.
- `nooutline`: llvm/llvm-project#163665 "[outliners] Turn nooutline into an
  Enum Attribute". LLVM 22 (since 2022, D140438) uses the string attribute
  `"nooutline"` with the same meaning, and LLVM 23 auto-upgrades that string
  to the enum attribute.

LLVM 22 rejected both in the text (parse error) and the bitcode ("Unknown
attribute kind (106)"). Decision, the most faithful fix per attribute:

- `nooutline` keeps its kind (so the API, `getKind` and attribute sets are
  unchanged) and is **emitted in its LLVM 22 spelling**, the string attribute
  `"nooutline"`: printed like a string attribute (only in attribute groups,
  `{ "nooutline" }`) and written as a kind-3 string record. This preserves the
  meaning on LLVM 22 and upgrades to the enum on LLVM 23.
- `denormal_fpenv` is **refused**: `Builder.attr` panics on it. The tag has no
  payload, so it cannot express the modes LLVM 23's int attribute carries
  (the reference would need a new payload to target LLVM 23 too), and LLVM 22
  has no mode-less equivalent. Removing the kind was rejected because it changes the
  upstream enum and its numbering for no gain; refusing keeps upstream's
  declarations intact and fails loudly. Use the `"denormal-fp-math"` string
  attributes instead.

`attributes_function_not_in_llvm22` now declares only `f_nooutline` and
passes `llvm_check.sh`; a Rust test checks that `attr(DenormalFpenv)` panics.

### Bitcode (`toBitcode`) and crash fixes

| Case | Bug | LLVM 22 rule | Fix |
|---|---|---|---|
| `types_scalable_vector` | TYPE_CODE_VECTOR omitted the scalable flag, so `<vscale x 4 x i32>` read back as `<4 x i32>`. | VECTOR is `[numelts, eltty, scalable]`; the reader takes a missing third operand as fixed. | Scalable vectors are written unabbreviated with the third operand 1 (the `Vector` abbreviation, used for fixed vectors, is unchanged). |
| `attributes_captures` | The `captures` value had `other` in the low nibble and `ret` in the high one, and `address`/`provenance` without the components they imply. | `CaptureInfo::toIntValue` is `other << 4 \| ret`, and `CaptureComponents::Address`/`Provenance` include `AddressIsNull`/`ReadProvenance`. | `Captures.toLlvm`. The text also changed: it omitted `ret: none` (`captures(address)` with no `ret` means `ret` equals the other components to LLVM's parser), so it now prints like LLVM's `operator<<(CaptureInfo)`: `ret:` whenever it differs, the other components when they are not none or equal `ret`. |
| `attributes_memory_other` | `memory` was written in the pre-errnomem layout with version 0, which LLVM 22 reads with `target_mem0`/`target_mem1` at none, while the text gives them the default access kind. | `MemoryEffects` has six 2-bit locations (argmem, inaccessiblemem, errnomem, other, target_mem0, target_mem1); the writer stores `1 << 56 \| value`, and version 0 is read as `argmem, inaccessiblemem, other` with errnomem = other. | `Memory.toLlvm` writes version 1 with `other` in errnomem, other, target_mem0 and target_mem1, as LLVM 22's writer does for every `memory` attribute (so every golden with one changed). |
| `constants_bfloat` | The record held the low 16 bits of the stored `f32`, which are zero. | A bfloat CST_CODE_FLOAT holds the 16 bfloat bits. | The high half of the `f32` bits. |
| `constants_binary_flags` | CE_BINOP dropped `nsw`/`nuw`. | CE_BINOP is `[opcode, lhs, rhs, flags]`, flags `OBO_NO_UNSIGNED_WRAP` (bit 0), `OBO_NO_SIGNED_WRAP` (bit 1). | Flagged `add`/`sub` are written unabbreviated with the flags (the `Binary` abbreviation has no flags operand). |
| `inst_phi_fast` | `phi fast` wrote empty fast-math flags. | INST_PHI's trailing operand is the fast-math flags. | `FastMath.fast`. |
| `inst_unnamed_blocks` (new) | A non-stripped function with an unnamed block panicked: the value symbol table unwrapped the block's missing name. | Unnamed values have no VST entry. | Blocks with numbered names are skipped. |
| `types_unnamed_struct` (new) | An unnamed identified struct (`opaqueType(.empty)`, printed `%0`) panicked: STRUCT_NAME unwrapped its missing name. | The writer emits STRUCT_NAME only for a non-empty name; the reader then makes an unnamed identified struct. | STRUCT_NAME is omitted for numbered ids. |
| `inst_value_names` (new) | Function value symbol tables named only blocks (an upstream TODO), so LLVM read every argument and instruction as unnamed and `llvm_check.sh` had to compare with `opt -discard-value-names`. | `writeFunctionLevelValueSymbolTable`: VST_CODE_ENTRY `[valueid, namechar x N]` with the absolute value ID (module-level values, then arguments, then instructions), VST_CODE_BBENTRY `[bbid, namechar x N]` for blocks. | A VST_ENTRY record for every named argument and instruction, after the block entries, through a new `Entry` abbreviation (like LLVM's `VST_ENTRY_8_ABBREV`) defined in BLOCKINFO, so every golden's BLOCKINFO changed. `llvm_check.sh` no longer discards value names. Arguments have no naming API (an upstream TODO); the case sets `WipFunction.names`. |

Removed from LLVM:

| Case | Bug | LLVM 22 rule | Fix |
|---|---|---|---|
| `types_x86_mmx` | `x86_mmx` was printed as such; LLVM 20 removed the type, so the text did not parse. | The reader still accepts TYPE_CODE_X86_MMX and reads it as `<1 x i64>` (the upgrader's lowering). | Lowered like the upgrader: printed as `<1 x i64>` (mangled `v1i64` in intrinsic names), while the predefined type keeps its X86_MMX record. Removing the type was the alternative, but `Type.x86_mmx` is a predefined type with a fixed index that every module writes, so removal would renumber every type in every module and break the API, for a type LLVM 22 still reads. The builder still treats it as a distinct non-vector type. |
| `constants_binary_shl` | `binConst(.shl, ...)` built an `shl` constant expression; LLVM 19 removed them, so LLVM 22 rejected both forms. | No `shl` constant expressions. | The `shl` tag is gone from `Constant.Tag` (the later tags are renumbered), so the builder cannot represent one: `binConst(.shl, ...)` no longer compiles. The case now builds an `shl` instruction on a constant operand. |

Panics and unimplemented attributes:

| Case | Bug | LLVM 22 rule | Fix |
|---|---|---|---|
| `globals_delete` (new) | `Global.Index.delete` on a global owned by a variable, function or alias made `print` and `toBitcode` index `globals` with `.none`: `unwrap` followed `.replaced = .none`. | A deleted global is not in the module. | `unwrap` stops at a global replaced by `.none`, whose kind then makes the loops over variables, functions and aliases skip it. |
| `attributes_initializes` (new) | `@panic("TODO")` in `attr`, `print` and `toBitcode`. | Text `initializes((lo, hi), ...)`, signed 64-bit offsets, each range non-empty, sorted and separated by a gap. Bitcode: a constant range list attribute `[8, kind, count, 64, (lower, upper) x count]`, bounds sign-rotated. | The payload is now `Attribute.Initializes`, ranges interned in `attributes_extra` by `Builder.initializesRanges(&.{.{ lo, hi }})` (asserting LLVM's ordering rules), because a slice cannot be read back from the attribute's one-word storage (and the Rust port's `&'static` slice could not be returned at all). |
| `attributes_dead_on_return` (new) | `@panic("TODO")`. | An enum attribute in LLVM 22 (`dead_on_return`, no argument). | Printed and written as an enum attribute; the `?u32` payload is kept for upstream's API but must be null. |
| `attributes_range` (new) | `@panic("TODO")`. | Text `range(<ty> <lower>, <upper>)`. Bitcode: a constant range attribute `[7, kind, bitwidth, lower, upper]`: up to 64 bits the bounds are sign-extended and sign-rotated; wider, a word `lowerwords \| upperwords << 32` and then each bound's active words, sign-rotated. | The two bound constants are interned in `attributes_extra` by `Builder.attr` (they do not fit the storage word); `appendConstantRange` mirrors `emitConstantRange`. Both bounds must be integer constants of one integer type. |

## Known reference bugs

None open: every bug `oracle/llvm_check.sh` (LLVM 22.1.8) found is fixed in
the reference and the Rust port (see "gleamx fixes"). `oracle/known_failures.txt`
lists only the two cases that are invalid IR by construction, kept to pin
printing and encoding: `types_x86_amx` (only allowed in AMX intrinsics, which
the builder does not define) and `constants_none` (a token-typed global).

Limitations that are not LLVM-visible bugs:

- `WipFunction.bin` rejects the `add/sub/mul/shl nuw nsw` tags, and no
  `FloatCondition` reaches `fcmp false`/`fcmp true`, so those tags cannot be
  produced.
- `gepConst`'s `inrange` and `Global.partition` are stored but never emitted.
- Unnamed globals print with the id the builder assigned (`@N`), in print
  order (variables, then aliases, then functions), but LLVM requires numbered
  globals to appear in increasing order ("global expected to be numbered '@2'
  or greater"). Ids are assigned on creation, so the text is only valid when
  unnamed globals are created in print order; a `takeName` donor gets the next
  id, which is in order when it is the last unnamed global printed (as in
  LLVM's usual `takeName` then `replace` sequence, where `replace` releases
  the id again). LLVM's own printer renumbers in module order instead.
- There is no `freeze`, `invoke`, `landingpad` or target-extension-type
  constructor.

## Pulling future upstream changes

When a new Zig release (or a new Roc commit) changes the builder:

1. **Fetch.** Download the release tarball, check its sha256 against the
   release page, and extract `lib/std/zig/llvm/{Builder,ir,bitcode_writer}.zig`
   next to the current copies (`../tools/upstream/`). For Roc, fetch
   `vendor/llvm_ir/` at the new commit.
2. **Upstream into the reference.** Prepare the old and new upstream files the
   way the reference was prepared (prepend the same 24-line header, replace
   `@import("../../std.zig")` with `@import("std")`), then three-way merge:
   `git merge-file oracle/reference/Builder.zig old/Builder.zig new/Builder.zig`
   (same for `ir.zig` and `bitcode_writer.zig`). Conflicts can only touch the
   Roc additions listed above or the gleamx fixes (`gleamx fix:` comments);
   resolve them keeping both behaviours (drop a gleamx fix only if upstream
   fixed the same bug), and update the line numbers in this file.
3. **Roc into the reference.** Diff Roc's previous and new `vendor/llvm_ir/`
   commit by commit (`gh api repos/roc-lang/roc/commits?path=vendor/llvm_ir/Builder.zig`).
   Classify every hunk: Roc addition or fix (merge it, add it to the list
   above), deletion (ignore), or upstream drift (ignore; upstream is merged in
   step 2). Do not diff Roc against the new upstream release alone: drift and
   deletions look like additions.
4. **Validate the reference.** `cd compiler-llvm-ir/oracle && ../../../tools/zig/zig
   test reference/mod.zig` (or `zig build test`) must pass; it also forces
   analysis of every public declaration.
5. **Regenerate and check.** Run `oracle/regenerate.sh`, then
   `oracle/llvm_check.sh` with the LLVM version the new Zig release links
   (`zig cc --version`; update the `nix shell` attribute in `llvm_check.sh` and
   the version above). Review `git diff tests/golden/` and `cases.txt`: every
   changed golden must be explained by the upstream or Roc change. Update
   `known_failures.txt` and "Known reference bugs" (an XPASS means a bug was
   fixed upstream). Add cases for any new API.
6. **Rust port.** Port the same upstream diff hunk by hunk into the modules
   `PORTING.md` maps each region of `Builder.zig` to (it uses upstream line
   numbers; update its table), then the Roc hunks, marked
   `// zig: reference/<File>.zig:<line> <name> (Roc addition)` (update those
   line numbers too; `scripts/port_inventory.py` checks them). Regenerate
   `src/ir.rs` with `scripts/gen_ir.py oracle/reference/ir.zig`. Transcribe any
   new oracle cases into `tests/golden_inst.rs` (instruction, intrinsic and
   combined cases) or `tests/golden_misc.rs` / `tests/golden_print.rs` (the
   rest), which compare `.ll` and `.bc`, and run `tests/golden_bitcode/harness/run.sh diff <dir>` with
   `TOBITCODE_DIFF_DIR=<dir> cargo test -p compiler-llvm-ir reference_dumps -- --ignored`,
   which checks `print` (against `tests/golden/<case>.ll`) and `to_bitcode`
   on every case. `cargo test -p compiler-llvm-ir`
   must reproduce every golden byte for byte.

## Compile step (`src/compile/`, `llvm-shim/`)

The opt-in in-process compile step (feature `llvm-compile`) is ported from
Roc at the same commit (`4962c6b3f15027bb55c52c438d46b2333b9cbcea`). Roc's
files are adapted from the Zig compiler (MIT).

| Roc source | Port |
|---|---|
| `vendor/llvm_compile_bindings.zig` | `src/compile/llvm/bindings.rs`: `extern "C"` declarations written by hand against the LLVM 22 C API, plus safe RAII types |
| `src/llvm_compile/compile.zig` | `src/compile/llvm/mod.rs`: the generic pipeline, without Roc's builtin merging or its in-process loader specifics |
| `src/build/zig_llvm.cpp`, `zig_llvm.h` | `llvm-shim/`: only the functions the bindings call; the `.cpp` header lists every change |
| `build.zig` (`zigLlvmLibrary`, `exe_cflags`) | `build.rs` |

The module docs of `bindings.rs` and `llvm/mod.rs` list how the port differs
from Roc's code. To pull in a newer Roc or Zig version, diff those source files
between the two commits and port each hunk.
