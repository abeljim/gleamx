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
   applied in `init` (10418).
2. **`Options.data_layout`** (117): overrides the data layout derived from
   `target`; `init` parses it with `DataLayout.parseString` (10407).
3. **Comdats.**
   - `Builder.comdats` field (75), initialised in `init` (10376), freed in
     `deinit` (10541). `clearAndFree` also clears it (10488); Roc deleted
     `clearAndFree`, so this line is a merge-time addition.
   - `Builder.Comdat` with `SelectionKind` (`any`=1 ... `samesize`=5) and
     `Comdat.Index` (3806).
   - `Variable.comdat` (3721) and `Variable.Index.setComdat` (3798);
     `Function.comdat` (5422) and `Function.Index.setComdat` (5477).
   - `addComdat` (10878).
   - Printing: `$name = comdat <kind>` lines (11401); `printComdat` (12473),
     called for variables (11441) and functions (11542), printing `comdat` or
     `comdat($other)`.
   - Bitcode: `comdatId` (15092); one MODULE_CODE_COMDAT record per comdat
     (15596); the comdat id in GLOBALVAR (15660) and FUNCTION (15705) records.
   - `ir.zig`: `ModuleBlock.Comdat` abbreviation (314) registered in
     `ModuleBlock.abbrevs` (162); the comdat operand of `Variable` and
     `Function` changed from `literal 0` to `vbr 16` with a `comdat: u32` field
     (253/270, 291/309); COMDAT doc comment.
4. **`lifetime.start` / `lifetime.end` intrinsics** in LLVM 22's
   pointer-only shape (enum 3855, signatures 4226, 4233).
5. **Entry allocas**: `WipFunction.entry_allocas` (6587), `allocaInEntry`
   (7056), `flushEntryAllocas` (7075), flushed at the start of `finish` (7863),
   freed in `deinit` (8369).
6. **`shuffleVector` interns its result type** before `typeOfWip` needs it
   (6935).
7. **Open phis**: `WipFunction.openPhi` (7480), `WipPhi.finishOpen` (7447),
   `WipFunction.abandoned_extra_len` (6590) subtracted when `finish` sizes the
   final extra array (7950).
8. **Reverse-postorder block layout** in `finish`: `blockSuccessor` (7736),
   `layoutBlocksInReversePostorder` (7772), called from `finish` (7864). This
   changes output order whenever blocks are not created in reverse postorder.
9. **Phi self-reference fix** in the bitcode phi record: a zero relative
   offset is encoded as 0, not as "minus zero" (17031).
10. **Forced debug locations on debug intrinsics**: `callInner` takes
    `force_debug_location` (7527); `callIntrinsic` sets it for `dbg.declare` and
    `dbg.value` when a location is set (7603); `addInst` delegates to
    `addInstInner` (8542) which honours it (8564). `call` and
    `callIntrinsicAssumeCold` (an upstream function Roc deleted) pass `false`.
11. **`WipFunction.extraData` is `pub`** (8657).
12. **`finishModuleAsm` accumulates** successive contributions, inserting
    newlines between them (10569).
13. **Explicit `Allocator.Error || error{WriteFailed}` error sets** on
    `Metadata.Formatter` (10162, 10220, 10254, 10288). Type-level only.
14. **DWARF source language** (Roc hardcoded `0x49`, DW_LANG_Roc; upstream
    `std.dwarf.LANG.C99`), generalised as requested:
    `Options.dwarf_source_language: u16 = std.dwarf.LANG.C99` (120), stored in
    `Builder.dwarf_source_language` (43, set in `init` at 10335). Text: C99
    prints as upstream did (`DW_LANG_C99`), any other code as a decimal integer
    (12123), which LLVM accepts. Bitcode: the COMPILE_UNIT abbreviation's
    source-language operand changed from a literal to `fixed 16` with a
    `source_language` field (`ir.zig` 1688/1712; written at 16120). The
    compile-unit abbreviation definition therefore differs, byte for byte, from
    both upstream and Roc.
15. **`nanConst` compile fix** for `ppc_fp128`: `@splat(std.math.nan(f64))`
    (11040). Upstream 0.17.1 does not compile when `nanConst` is referenced; Roc
    fixed it (`6a4c57524a`) and later deleted the function, so the fix is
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
  (`nix shell nixpkgs#llvmPackages_22.llvm`); 138 of 148 cases pass, and the
  failures are the reference bugs below.

The bitcode itself carries no LLVM version: the IDENTIFICATION block holds the
caller's `Producer` string and epoch 0, and the module block is version 2.
A few encodings predate LLVM 22 (the `memory` attribute layout); the two
attributes that postdate it (`denormal_fpenv`, `nooutline`) are handled by
the gleamx fixes below.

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

## Known reference bugs

Found by `oracle/llvm_check.sh` against LLVM 22.1.8 and not fixed yet. The
goldens are generated and committed exactly as the reference produces them,
and the Rust port must reproduce them byte for byte. Each case is listed in
`oracle/known_failures.txt` and reported as XFAIL.

Bitcode (`toBitcode`) bugs:

| Case | Bug |
|---|---|
| `types_scalable_vector` | The TYPE_CODE_VECTOR record omits the scalable flag: `<vscale x 4 x i32>` reads back as `<4 x i32>`. |
| `attributes_captures` | `captures(...)` swaps the `other` and `ret` nibbles relative to LLVM's encoding. |
| `attributes_memory_other` | `memory(...)` uses the pre-LLVM-22 location layout: when `other` is not `none`, LLVM 22 reads `target_mem0: none, target_mem1: none` into it. |
| `constants_bfloat` | `bfloat` constants write the low 16 bits of the stored `f32`, which are always zero; every `bfloat` constant reads back as `0xR0000`. |
| `constants_binary_flags` | CE_BINOP records drop `nsw`/`nuw` on `add`/`sub` constant expressions. |
| `inst_phi_fast` | The phi record always carries empty fast-math flags, so `phi fast` loses `fast`. |

Rejected by LLVM 22 in both forms:

| Case | Bug |
|---|---|
| `types_x86_mmx` | `x86_mmx` was removed in LLVM 20; the text is rejected and the bitcode reads as `<1 x i64>`. |
| `constants_binary_shl` | `shl` constant expressions were removed in LLVM 19. |

Invalid IR by construction (not reference bugs; kept to pin printing and
encoding): `types_x86_amx` (only allowed in AMX intrinsics, which the builder
does not define) and `constants_none` (a token-typed global).

Reference bugs that panic, so no golden can exist:

- `Global.Index.delete` on a global owned by a variable, function or alias:
  every later access to it, including `print` and `toBitcode`, indexes out of
  bounds (`.replaced = .none`). `globals_manipulation` deletes only an unowned
  placeholder.
- Unnamed identified structs (`opaqueType(.empty)`) print as `%0` but
  `toBitcode` unwraps their missing name.
- Basic blocks with an empty name when not stripped print as numbered labels
  but `toBitcode` unwraps their missing name in the value symbol table.
- `initializes`, `dead_on_return` and `range` attributes `@panic("TODO")` in
  `attr`, `print` and `toBitcode`.

Limitations that are not LLVM-visible bugs:

- The bitcode value symbol tables only name basic blocks (an upstream TODO):
  instruction and argument names exist only in the text. `llvm_check.sh`
  compares with `opt -discard-value-names` on both sides because of this.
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
