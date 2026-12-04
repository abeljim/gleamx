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
line N - 24 up to the first Roc insertion (`Builder.zig:43 dwarf_source_language`);
later lines shift further. `PORTING.md` uses upstream line numbers.

## Roc additions and fixes merged into the reference

Line numbers are cited as `` `<File>.zig:<line> <anchor>` ``: line `<line>`
of `oracle/reference/<File>.zig`, which lies in (or declares) `<anchor>`.
`scripts/check_reference_citations.py` checks every citation in this file
against the current reference, and with `--old <dir>` moves them along after
an edit to the reference (see its docstring); run it whenever the reference
changes. 15 functional additions, all merged:

1. **`Options.triple`** (`Builder.zig:119 Options.triple`): overrides the
   triple derived from `target`; applied in `init` (`Builder.zig:10613 init`).
2. **`Options.data_layout`** (`Builder.zig:121 Options.data_layout`): overrides
   the data layout derived from `target`; `init` parses it with
   `DataLayout.parseString` (`Builder.zig:10606 init`).
3. **Comdats.**
   - `Builder.comdats` field (`Builder.zig:79 comdats`), initialised in `init`
     (`Builder.zig:10571 init`), freed in `deinit`
     (`Builder.zig:10736 deinit`). `clearAndFree` also clears it
     (`Builder.zig:10683 clearAndFree`); Roc deleted `clearAndFree`, so this
     line is a merge-time addition.
   - `Builder.Comdat` with `SelectionKind` (`any`=1 ... `samesize`=5) and
     `Comdat.Index` (`Builder.zig:3940 Comdat`).
   - `Variable.comdat` (`Builder.zig:3855 Variable.comdat`) and
     `Variable.Index.setComdat` (`Builder.zig:3932 Variable.Index.setComdat`);
     `Function.comdat` (`Builder.zig:5556 Function.comdat`) and
     `Function.Index.setComdat` (`Builder.zig:5611 Function.Index.setComdat`).
   - `addComdat` (`Builder.zig:11105 addComdat`).
   - Printing: `$name = comdat <kind>` lines (`Builder.zig:11639 print`);
     `printComdat` (`Builder.zig:12768 printComdat`), called for variables
     (`Builder.zig:11681 print`) and functions (`Builder.zig:11792 print`),
     printing `comdat` or `comdat($other)`.
   - Bitcode: `comdatId` (`Builder.zig:15406 comdatId`); one
     MODULE_CODE_COMDAT record per comdat (`Builder.zig:16212 toBitcode`); the
     comdat id in GLOBALVAR (`Builder.zig:16273 toBitcode`) and FUNCTION
     (`Builder.zig:16328 toBitcode`) records.
   - `ir.zig`: `ModuleBlock.Comdat` abbreviation
     (`ir.zig:314 ModuleBlock.Comdat`) registered in `ModuleBlock.abbrevs`
     (`ir.zig:162 ModuleBlock.abbrevs`); the comdat operand of `Variable` and
     `Function` changed from `literal 0` to `vbr 16` with a `comdat: u32` field
     (`ir.zig:253 ModuleBlock.Variable`, `ir.zig:270 ModuleBlock.Variable`,
     `ir.zig:291 ModuleBlock.Function`, `ir.zig:309 ModuleBlock.Function`);
     COMDAT doc comment.
4. **`lifetime.start` / `lifetime.end` intrinsics** in LLVM 22's
   pointer-only shape (enum `Builder.zig:3989 Intrinsic`, signatures
   `Builder.zig:4360 Intrinsic.signatures` and
   `Builder.zig:4367 Intrinsic.signatures`).
5. **Entry allocas**: `WipFunction.entry_allocas`
   (`Builder.zig:6725 WipFunction.entry_allocas`), `allocaInEntry`
   (`Builder.zig:7208 WipFunction.allocaInEntry`), `flushEntryAllocas`
   (`Builder.zig:7227 WipFunction.flushEntryAllocas`), flushed at the start of
   `finish` (`Builder.zig:8015 WipFunction.finish`), freed in `deinit`
   (`Builder.zig:8551 WipFunction.deinit`).
6. **`shuffleVector` interns its result type** before `typeOfWip` needs it
   (`Builder.zig:7095 WipFunction.shuffleVector`).
7. **Open phis**: `WipFunction.openPhi` (`Builder.zig:7632 WipFunction.openPhi`),
   `WipPhi.finishOpen` (`Builder.zig:7599 WipPhi.finishOpen`),
   `WipFunction.abandoned_extra_len`
   (`Builder.zig:6728 WipFunction.abandoned_extra_len`) subtracted when
   `finish` sizes the final extra array (`Builder.zig:8102 WipFunction.finish`).
8. **Reverse-postorder block layout** in `finish`: `blockSuccessor`
   (`Builder.zig:7888 WipFunction.blockSuccessor`),
   `layoutBlocksInReversePostorder`
   (`Builder.zig:7924 WipFunction.layoutBlocksInReversePostorder`), called from
   `finish` (`Builder.zig:8016 WipFunction.finish`). This changes output order
   whenever blocks are not created in reverse postorder.
9. **Phi self-reference fix** in the bitcode phi record: a zero relative
   offset is encoded as 0, not as "minus zero" (`Builder.zig:17779 toBitcode`).
10. **Forced debug locations on debug intrinsics**: `callInner` takes
    `force_debug_location` (`Builder.zig:7679 WipFunction.callInner`);
    `callIntrinsic` sets it for `dbg.declare` and `dbg.value` when a location
    is set (`Builder.zig:7755 WipFunction.callIntrinsic`); `addInst` delegates
    to `addInstInner` (`Builder.zig:8692 WipFunction.addInst`), which honours
    it (`Builder.zig:8717 WipFunction.addInstInner`). `call` and
    `callIntrinsicAssumeCold` (an upstream function Roc deleted) pass `false`.
11. **`WipFunction.extraData` is `pub`** (`Builder.zig:8810 WipFunction.extraData`).
12. **`finishModuleAsm` accumulates** successive contributions, inserting
    newlines between them (`Builder.zig:10764 finishModuleAsm`).
13. **Explicit `Allocator.Error || error{WriteFailed}` error sets** on
    `Metadata.Formatter` (`Builder.zig:10357 Metadata.Formatter.fmt`,
    `Builder.zig:10415 Metadata.Formatter.fmtLocal`,
    `Builder.zig:10449 Metadata.Formatter.refUnwrapped`,
    `Builder.zig:10483 Metadata.Formatter.specialized`). Type-level only.
14. **DWARF source language** (Roc hardcoded `0x49`, DW_LANG_Roc; upstream
    `std.dwarf.LANG.C99`), generalised as requested:
    `Options.dwarf_source_language: u16 = std.dwarf.LANG.C99`
    (`Builder.zig:124 Options.dwarf_source_language`), stored in
    `Builder.dwarf_source_language` (`Builder.zig:43 dwarf_source_language`,
    set in `init` at `Builder.zig:10530 init`). Text: C99 prints as upstream
    did (`DW_LANG_C99`), any other code as a decimal integer
    (`Builder.zig:12374 print`), which LLVM accepts. Bitcode: the COMPILE_UNIT
    abbreviation's source-language operand changed from a literal to
    `fixed 16` with a `source_language` field
    (`ir.zig:1702 ModuleBlock.MetadataBlock.CompileUnit`,
    `ir.zig:1725 ModuleBlock.MetadataBlock.CompileUnit`; written at
    `Builder.zig:16799 toBitcode`). The compile-unit abbreviation definition
    therefore differs, byte for byte, from both upstream and Roc.
15. **`nanConst` compile fix** for `ppc_fp128`: `@splat(std.math.nan(f64))`
    (`Builder.zig:11267 nanConst`). Upstream 0.17.1 does not compile when
    `nanConst` is referenced; Roc fixed it (`6a4c57518a`) and later deleted the
    function, so the fix is carried over without the deletion.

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
  (`nix shell nixpkgs#llvmPackages_22.llvm`), comparing value names too; 168
  of 170 cases pass, and the other two are invalid IR by construction (see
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
fns and declarations only the fixed reference has are marked
`// zig: reference/Builder.zig:<line> <name> (gleamx fix)` in Rust, which
`scripts/port_inventory.py` checks like a Roc addition. When merging a new
upstream release (below), keep these fixes unless upstream fixed the same bug.

### Text (`print`) fixes

Each was found by `oracle/llvm_check.sh` (LLVM 22.1.8); the case now passes
it. "Rule" is the LLVM 22 behaviour the old output violated.

| Case | Bug | LLVM 22 rule | Fix |
|---|---|---|---|
| `module_named_metadata_escaped` | A named-metadata name that is not a valid identifier was printed as a quoted string (`!"needs\\escape" = ...`). | Named metadata is a `!name` token (`[-a-zA-Z$._][-a-zA-Z$._0-9]*`, with `\XX` escapes the lexer decodes); there is no quoted form, so `llvm-as` failed with "expected integer". | New `printMetadataIdentifier` (Rust `Builder::print_metadata_identifier`), the equivalent of LLVM's `printMetadataIdentifier`: `!needs\5Cescape`. |
| `globals_take_name` | `Global.Index.takeName` renamed the donor to the empty string, printed as `@ = ...`. | `@` alone is not a global name ("expected top-level entity"). LLVM's `Value::takeName` leaves the donor *unnamed*, which LLVM numbers (`@0`), and if the donor has no name the receiver ends up unnamed too. | `takeNameAssumeCapacity` gives the donor the next unnamed id with the new `makeAnonAssumeCapacity` (the same id assignment `addGlobal` does for `.empty`; unnamed globals keep theirs) and makes the receiver unnamed when the donor was unnamed (or named ""). Bitcode unchanged (both forms have no name). Renaming an unnamed receiver exposed a second bug, fixed in `renameAssumeCapacity`: releasing an unnamed id moved the last unnamed global into it with a recursive rename, which released that id again and cascaded until `next_unnamed_global` underflowed (a panic whenever an unnamed global other than the last was renamed). It now moves the last global with one `setKey`. `reference/gleamx_test.zig` and the Rust test `take_name_leaves_donor_unnamed` pin the ids; `globals_take_name_unnamed` shows the unnamed-receiver case as valid IR now that unnamed globals are numbered in print order (see `globals_unnamed_out_of_order` below). |
| `attributes_nofpclass_multiple` | `nofpclass( infzero)`: a space before the first class name and none between names. | `nofpclass(...)` takes space-separated class names (LLVM prints `nofpclass(inf zero)`); "expected nofpclass test mask". | Write the space between names, not before the first. |
| `attributes_allockind` | `allockind(",allocuninitialized")`: a comma before the first kind and none between kinds. | The string is a comma-separated kind list (`allockind("alloc,uninitialized")`); "unknown allockind". | Write the comma between kinds, not before the first. |
| `attributes_call_conv_not_in_llvm22` | `webkit_jscc`, `avr_builtincc`, `msp430_builtincc`, `m68k_intrcc`, `riscv_vectorcallcc` were printed by Zig tag name. | LLVM 22 has no such keywords (`WebKit_JS` is obsolete, `AVR_BUILTIN`/`MSP430_BUILTIN`/`M68k_INTR` never had one, `RISCV_VectorCall` is `riscv_vector_cc`); "expected type". Any convention can be written as `cc<N>`. | Print these five as `cc12`, `cc86`, `cc94`, `cc101`, `cc110`. The numbers are the enum values, which match LLVM 22's `CallingConv::ID`s (`IR/CallingConv.h`: `WebKit_JS = 12` (commented out, obsolete), `AVR_BUILTIN = 86`, `MSP430_BUILTIN = 94`, `M68k_INTR = 101`, `RISCV_VectorCall = 110`) and are what the bitcode already writes; `llvm_check.sh` confirms text and bitcode agree. |
| `inst_br_weights` | `br ..., , !prof !0`: a doubled comma. | A metadata attachment follows one comma ("expected metadata after comma"). | The prefix was `", !prof "` while the metadata formatter already writes `", "` (`need_comma`); use `"!prof "` as `switch` does. |
| `inst_switch_unpredictable` | `]!unpredictable !{}`: no comma. | Attachments are `, !kind !node` ("expected instruction opcode"). | Write `", !unpredictable !{}"`, as `br` does. |
| `debug_file_no_directory` | `DIFile` without a directory left out `directory:`. | `filename:` and `directory:` are `REQUIRED` in `LLParser` ("missing required field"); `""` parses as null. | `Metadata.Formatter.specialized` prints a required field whose value is none as LLVM prints null: `directory: ""` (also `filename: ""`). |
| `debug_subroutine_type_null` | `DISubroutineType` without a types tuple printed `!DISubroutineType()`. | `types:` is required; `null` is allowed. | Same mechanism: `types: null`. |
| `debug_types_file_line` | `DICompositeType`/`DIDerivedType` printed no `file:`/`line:`, and vector types no `flags: DIFlagVector`, while the bitcode records all three, so text and bitcode described different nodes. | Text and bitcode must describe the same module (`llvm_check.sh` compares their disassemblies). | Print `file:` and `line:` from the node (line 0 is left out, as LLVM does) and `flags: DIFlagVector` for `composite_vector_type`, matching the bitcode record. |
| `debug_lexical_block` | `DILexicalBlock` was printed `distinct` while the bitcode records it uniqued. | `DILexicalBlock` may be uniqued or distinct (`GET_OR_DISTINCT`); the two forms are different nodes, so text and bitcode disagreed. | A first fix made `debugLexicalBlock` intern the node and print it uniqued. That merged two blocks with the same scope, file, line and column into one scope, so it was replaced: lexical blocks are now distinct in the builder, the text and the bitcode (see `debug_lexical_block_same_position` below). |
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
| `inst_forward_ref_arith`, `inst_forward_ref_aggregate`, `inst_forward_ref_memory`, `inst_forward_ref_control` (new) | Apart from phis and `freeze`, an operand laid out after its use (a forward reference) was written as its relative id alone, so LLVM could not read the record ("Invalid record", "Load operand is not a pointer type", "Callee is not a pointer type", ...). Valid IR has such a use only where its definition need not dominate it: in an unreachable block. The reverse-postorder layout puts every dominator first, so reachable code has none; it places the unreachable blocks last, each unvisited one (in creation order) followed by the blocks only it reaches, so a use can precede its definition in a later unreachable block, or in the same unreachable block when the cursor inserts it before the definition. | `BitcodeWriter.cpp` `pushValueAndType` appends the operand's type after its relative id when `ValID >= InstID` (a void instruction's `InstID` is the next value's id, so the value defined right after it counts), and `BitcodeReader.cpp` `getValueTypePair` reads the type exactly then. `writeInstruction` uses it for the cast, `fneg` and `freeze` operand, the first binary and compare operand, every `getelementptr` operand, the `extractvalue` aggregate, both `insertvalue` values, the `select` true value and condition, both `extractelement` operands, the `insertelement` vector and index, the first `shufflevector` operand, the `ret` value, the `load` pointer, the `store` and `atomicrmw` pointer and value, the `cmpxchg` pointer and compare value, and a call's callee and variadic arguments. The other operands use `pushValue` (the relative id, wrapping, never a type): a binary's or compare's second operand, the `select` false value, the `insertelement` element, the second `shufflevector` operand and mask, fixed call arguments (metadata ones included), the `br` and `switch` conditions, the `indirectbr` address and the `va_arg` list. `alloca` sizes and the function-level metadata block's `LOCAL_AS_VALUE` `[ty, val]` use absolute ids (with the type), phis signed ids, and the builder writes no debug records (debug intrinsics are calls), so none of these change. | `pushValueAndType` (`Builder.zig:15530 pushValueAndType`) and the function adapter's `isForwardReference` (`Builder.zig:17187 toBitcode`). `writeFunctionRecord` (`Builder.zig:15550 writeFunctionRecord`) writes a record with its abbreviation as before unless one of its `pushValueAndType` operands is a forward reference, and otherwise unabbreviated with the types inserted (LLVM also drops the abbreviation then); `writeCallRecord` (`Builder.zig:15577 writeCallRecord`) does the same for calls, and `getelementptr`, `extractvalue`, `insertvalue` and `freeze` build their records with `pushValueAndType`. Records without a forward reference are unchanged, so no golden changed; the forward `getelementptr` record keeps the abbreviation's flags operand (1 for `inbounds`, which LLVM reads like the 3 it writes). `pushValue` operands already wrapped like LLVM's. The cases' records have LLVM's shape (`llvm-bcanalyzer -dump` against `llvm-as` of the text: same operands, the types in the same places). |

| `types_named_struct_later_fields`, `types_named_struct_self_referential`, `types_named_struct_mutually_recursive` (new) | The TYPE block was written in interning order. A named struct is interned (`opaqueType`) before its body (`namedTypeSetBody`), so when its field types were interned after it, which is how a recursive type is built, its STRUCT_NAMED record referred to later records of other kinds and LLVM rejected the bitcode ("Invalid TYPE table: Only named structs can be forward referenced"); the text was fine. Found by `tests/proptest_builder.rs`. | `BitcodeReader::parseTypeTableBody` creates a placeholder identified struct for a reference to a record not read yet and fails if that record defines anything else. LLVM's `ValueEnumerator::EnumerateType` therefore numbers every type after the types it refers to, except named structs, which it may leave as forward references. LLVM 22 rejects a struct that contains itself by value ("identified structure type is recursive"), so with opaque pointers a recursive type refers to itself through `ptr` fields. | `typeBitcodeIds` (`Builder.zig:15612 typeBitcodeIds`) numbers the types for the bitcode: in interning order, except that a type is preceded by the types it refers to that have no id yet, recursively, other than named structs. Interning creates every type after the types it refers to except a named struct's body, so only the types interned between a named struct and its last field type move, and no existing golden changed. The TYPE block is written in that order (`Builder.zig:15749 toBitcode`), and every record writes the new ids: the bitcode writer renumbers the types of abbreviated records through its new `ids` (`bitcode_writer.zig:55 BitcodeWriter.ids`, `bitcode_writer.zig:59 id`, set at `Builder.zig:15679 toBitcode`), and the records written unabbreviated call `id` (the scalable vector element type, type attributes, constant `getelementptr` and inline assembly types, the `getelementptr`, `switch` and `phi` types, the forward-reference types of `pushValueAndType`, `writeFunctionRecord` and `writeCallRecord`, and `abbrevOperands`, used for globals with a partition). `types_named_struct_later_fields` makes every kind of record refer to a renumbered type. |
| `inst_phi_repeated_struct` (new) | `Type.isSized` never removed a struct from its `visited` set, so a struct that contains the same struct type twice (`{ {i8}, {i8} }`) was reported unsized, and `phi`/`openPhi` asserted on that valid type. Found by `tests/proptest_builder.rs`. | `StructType::isSized` returns false for a struct already in `Visited` (a struct that contains itself), but it caches a sized struct, which answers before the check, so a struct that occurs twice is sized. | `isSizedVisited` removes a struct from `visited` once its fields are checked (`Builder.zig:1740 isSizedVisited`), so `visited` holds the structs on the current path: only a struct that contains itself is unsized. `reference/gleamx_test.zig` and the Rust test `is_sized_visited_only_reports_recursion_as_unsized` pin both. |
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

### Gaps closed in the reference

API gaps and stored-but-unemitted data, closed the same way. The evidence is
LLVM `release/22.x` (`include/llvm/Bitcode/LLVMBitCodes.h`,
`lib/Bitcode/Writer/BitcodeWriter.cpp`, `lib/Bitcode/Reader/BitcodeReader.cpp`,
`lib/Bitcode/Reader/MetadataLoader.cpp`, `lib/IR/AsmWriter.cpp`,
`lib/AsmParser/LLParser.cpp`, `lib/IR/DIBuilder.cpp`), and every case passes
`llvm_check.sh` with LLVM 22.1.8 (the text parses and verifies, the bitcode
reads and verifies, and both disassemble identically).

| Case | Bug | LLVM 22 rule | Fix |
|---|---|---|---|
| `globals_unnamed_out_of_order`, `globals_take_name_unnamed` (new) | Unnamed globals printed with the id `addGlobal` assigned on creation, in print order (variables, aliases, functions), so the text was invalid unless they were created in that order: a function before a variable, an alias, a deleted global or a `takeName` receiver gave "global expected to be numbered '@5' or greater". | `LLParser::checkValueID`: numbered globals must appear in increasing order. LLVM's printer numbers unnamed globals in module order (`SlotTracker::processModule`: variables, aliases, ifuncs, functions). | `print` first numbers the unnamed globals it will print, in print order (`numberUnnamedGlobals`), into `Builder.print_global_slots` (empty outside `print`), and `Global.Index` formatting uses those numbers. The ids `addGlobal` assigns are unchanged. Bitcode is unaffected: unnamed globals have no strtab name and the reader numbers them itself. |
| `debug_lexical_block_same_position` (new) | `debugLexicalBlock` interned its node (an earlier gleamx fix), so two blocks with the same scope, file, line and column were one scope. | `DIBuilder::createLexicalBlock` makes them distinct ("to avoid merging two lexical blocks on the same file/line/column"). METADATA_LEXICAL_BLOCK is `[distinct, scope, file, line, column]` (`writeDILexicalBlock` pushes `N->isDistinct()`; `MetadataLoader` reads `IsDistinct = Record[0]`). | `debugLexicalBlock` creates distinct nodes (`metadataDistinct`), printed `distinct !DILexicalBlock(...)`, and the `LexicalBlock` abbreviation's distinct literal is 1. Every golden's metadata abbreviation definitions changed by that one literal (one byte, no record changes). |
| `constants_gep_inrange` (new), `constants_gep` | `gepConst` stored an `inrange` operand index (the pre-LLVM 19 form) and emitted nothing. | Since LLVM 19 `inrange` is a range of byte offsets relative to the result. Text: `getelementptr inbounds inrange(-16, 16) (...)`, after the flags (`WriteOptimizationInfo`; `LLParser` requires `start < end` in the index width of the base's address space). Bitcode: CST_CODE_CE_GEP_WITH_INRANGE (31), `[ty, flags, bitwidth, lower, upper, n x (ty, val)]`, with `getOptimizationFlags` (GEP_INBOUNDS and GEP_NUSW, which `inbounds` implies: 3) and `emitConstantRange` with the bit width. LLVM 22 drops an index-form `inrange` (code 24) when it reads one. | `gepConst`'s `inrange` parameter is a `Constant.GetElementPtr.InRange` (`start`, `end`: `i64`), stored after the indices behind `Info.has_inrange` (which replaces `InRangeIndex`). It is printed and written as above (`appendInRange`, sharing `appendConstantRangeWords` with the `range` attribute); GEP constants without `inrange` keep their records. `constants_gep`'s index-form `inrange` became `inrange(0, 32)`, the same constraint. |
| `globals_partition` | `Global.partition` was stored but never emitted. | Text: `, partition "name"` after a variable's section and after an alias's aliasee, ` partition "name"` after a function's section (`AsmWriter`). Bitcode: the name goes into the string table (`addToStrtab(GV.getPartition())`); its offset and size follow DSO_Local in GLOBALVAR and ALIAS, and the address space in FUNCTION (the reader takes them from fields 14/15, 17/18 and the two after DSO_Local). | Printed as above. A global with a partition gets a record with the two operands, unabbreviated because the abbreviations have none (`abbrevOperands` gives the abbreviated operands), with the name interned in the strtab by `partitionStrtab`. Globals without a partition keep their abbreviated records. |
| `inst_binary_nuw_nsw` (new) | `WipFunction.bin` rejected the `add/sub/mul/shl nuw nsw` tags. | INST_BINOP's flags operand holds OBO_NO_UNSIGNED_WRAP (bit 0) and OBO_NO_SIGNED_WRAP (bit 1) together; the text is `add nuw nsw`. | `bin` accepts them; `print` and `toBitcode` (the `BinaryNoWrap` abbreviation, flags 3) already handled them. |
| `inst_fcmp_false_true` (new) | No `FloatCondition` reached `fcmp false` or `fcmp true`. | `FCMP_FALSE` = 0 and `FCMP_TRUE` = 15 in INST_CMP2's predicate operand (and in `CmpPredicate`). | `FloatCondition.false = 0` and `.true = 15`, so `fcmp` builds `fcmp [fast] false/true`, which `print` and `toBitcode` already handled. |
| `inst_freeze` (new) | No `freeze` instruction. | Text `%r = freeze <ty> <val>`, any type; the result has the operand's type. Bitcode FUNC_CODE_INST_FREEZE (58), `[opty, opval]` via `pushValueAndType`: the relative operand id, plus the type only for a forward reference (`InstID - ValID` wraps). | A `freeze` tag (after `fptrunc`, so the later tags are renumbered), `WipFunction.freeze`, its type in `typeOf`/`typeOfWip`, its operand remapped in `finish`, printed like `fneg`, written unabbreviated as above. The case includes a forward reference (an unreachable block using a value laid out after it). |

## Known reference bugs

Every bug `oracle/llvm_check.sh` (LLVM 22.1.8) and `tests/proptest_builder.rs`
found is fixed in the reference and the Rust port (see "gleamx fixes").
`oracle/known_failures.txt` lists only the two cases that are invalid IR by
construction, kept to pin printing and encoding: `types_x86_amx` (only allowed
in AMX intrinsics, which the builder does not define) and `constants_none` (a
token-typed global).

Remaining limitations:

- There is no `invoke`, `landingpad` or target-extension-type constructor.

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
   fixed the same bug). Then move the line citations in this file along with
   `scripts/check_reference_citations.py --old <copy of the old reference>`
   and fix by hand any it reports.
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
   line numbers with `scripts/renumber_reference_markers.py`;
   `scripts/port_inventory.py` checks them). Regenerate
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
