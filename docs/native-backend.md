# Native backend

`--target native` compiles Gleam to machine code through LLVM. The compiler
stays pure Rust: it writes LLVM bitcode with `compiler-llvm-ir` (the port of
Zig's LLVM builder) and hands it to `clang` (LLVM 22 or newer) to optimise and
link. Tracking issue: https://github.com/abeljim/gleamx/issues/3.

The design follows Roc 0.1.0's: a first-order intermediate representation
after closure conversion, reference counting inserted as explicit IR
statements, and a small C runtime. Gleam data is immutable, so reference
counting reclaims everything: a value can never refer to a value created after
it, so there are no cycles.

## Pipeline

```text
TypedModule (with CompiledCase decision trees)
  native::lower   -> nir::Module   ANF, closure converted, patterns as switches
  native::rc      -> nir::Module   explicit Dup / Drop, owned calling convention
  native::llvm    -> bitcode       one .bc per Gleam module
link (compiler-cli): clang -O2 *.bc runtime/gleam_rt.c <ffi .c files> -o <exe>
```

Each stage is in `compiler-core/src/native/`. `nir.rs` defines the IR and its
printer (snapshot tests print NIR before and after `rc`).

Modules carry no target triple or data layout: clang compiles them for its own
target. Only 64-bit little-endian targets are supported for now (x86_64,
aarch64, riscv64).

## Values

Every Gleam value is one 64-bit word (`i64` in LLVM).

| Gleam value | Word |
| --- | --- |
| `Int` | fixnum `(n << 1) \| 1`, n in [-2^62, 2^62) |
| `UtfCodepoint` | fixnum of the code point |
| constructor without fields (incl. `Nil`, `True`, `False`, `[]`, `#()`) | immediate `(tag << 1) \| 1` |
| constructor with fields, tuple, `[x, ..y]` | pointer to a `FIELDS` object |
| `Float` | pointer to a `FLOAT` object |
| `String` | pointer to a `STRING` object (UTF-8) |
| `BitArray` | pointer to a `BITS` object |
| function value | pointer to a `CLOSURE` object |

A word is a pointer exactly when its low bit is 0. No word is 0.

Tags: a custom type's constructors are numbered in declaration order
(`constructor_index`), except `Bool`: `False` is 0 and `True` is 1, so a Bool
word is 1 or 3. `Nil` is 0. `[]` is tag 0 (word 1) and `[x, ..y]` is a
`FIELDS` object with tag 1 and fields `[x, y]`. Tuples are `FIELDS` objects with
tag 0, except the empty tuple `#()`, which is the immediate of tag 0.

`Int` overflow panics ("Int overflow: arbitrary precision integers are not yet
supported on the native target"); promotion to heap bignums is planned. `/`
and `%` truncate like Erlang's `div`/`rem`, and divide by zero gives 0. `/.` by
zero gives 0.0.

### Objects

Every heap object starts with an 8-byte header:

```c
typedef struct {
  uint32_t rc;      // reference count; 0 = immortal (static data)
  uint16_t tag;     // constructor tag (FIELDS), bit offset (BITS), 0 otherwise
  uint8_t kind;     // GLEAM_KIND_*
  uint8_t count;    // number of value fields (FIELDS, CLOSURE, BITS), 0 otherwise
} gleam_header;
```

| kind | layout after the header |
| --- | --- |
| `FIELDS` = 0 | `count` value words |
| `CLOSURE` = 1 | code pointer, then `count` captured value words |
| `FLOAT` = 2 | `double` |
| `STRING` = 3 | `uint64_t byte_length`, the bytes, a NUL byte (not counted) |
| `BITS` = 4 | `uint64_t bit_length`, `const uint8_t *data`, then the bytes, or for a slice (`count` 1) the `BITS` object holding them; see [Bit arrays](#bit-arrays) |

Fields start at offset 8: field `i` of a `FIELDS` object is at `8 + 8 * i`,
and capture `i` of a closure at `16 + 8 * i`. An object has at most 255 value
fields; a constructor, tuple or closure needing more is a compile error
(`native::Error::Unsupported`) for now.

Static data (string literals, constants, closures of top-level functions) is
emitted as constant globals with `rc` 0. `Dup` and `Drop` leave rc 0 objects
alone.

## Reference counting

Non-atomic counts (no threads yet). The calling convention is *owned*: a Gleam
function consumes its arguments and returns an owned result, so tail calls stay
tail calls. A closure call also consumes the closure. The `rc` pass makes every
variable used exactly once by inserting `Dup` (rc + 1) and `Drop` (rc - 1,
freeing at 0), placing a `Drop` as early as possible (right after the last use,
or at the start of each branch the variable is not used in).

Borrowing operations (`Prim`, `CallExternal`, `Field`, `BitArray`, `Switch`,
`If`, `Panic`) read their operands without consuming them. A `Field` result is borrowed from
its object, so `rc` dups it.

A variable's `Repr` comes from its type and lets `rc` and codegen skip work:

- `Immediate`: never a pointer (`Int`, `Bool`, `Nil`, `UtfCodepoint`, custom
  types whose constructors have no fields). No reference counting.
- `Boxed`: always a pointer (`Float`, `String`, `BitArray`, non-empty tuples, functions,
  custom types whose constructors all have fields). No low-bit check.
- `Any`: either (type variables, `List`, other custom types).

Freeing an object drops its fields iteratively, with an explicit work list,
so a long list does not overflow the C stack.

Planned (not in the first slice): Perceus reuse of freed cells, borrow
inference for parameters, unboxed `Int`/`Float` locals.

## Bit arrays

A `BitArray` is a `BITS` object:

```text
offset 0   header: tag = bit offset (0-7) of the first bit in data[0],
           count = 0 (the object holds its bytes) or 1 (a slice)
offset 8   uint64_t bit length
offset 16  const uint8_t *data
offset 24  count 0: the bytes, ceil(length / 8) of them
           count 1: the BITS object holding the bytes (a counted reference)
```

Bit `i` is bit `7 - (tag + i) % 8` of `data[(tag + i) / 8]`: the first bit is
the most significant bit of the first byte, as on Erlang. A bit array built by
the program holds its bytes (tag 0, `data` pointing at offset 24, unused low
bits of the last byte zero). A static bit array (all of a `<<..>>`'s segments
known at compile time, or a constant) has the same layout with rc 0.

Pattern matching takes sub-bit-arrays (`rest:bits`, `payload:bytes-size(n)`)
all the time, so like Erlang's sub-binaries a slice can share the bytes of the
bit array it is taken from: `gleam_rt_bits_slice` returns the bit array itself
for the whole of it, a copy for at most 512 bits (64 bytes, Erlang's heap
binary limit), and otherwise a 32-byte slice object whose `data` points into
the bytes and whose tag is the bit offset. A slice always refers to the object
holding the bytes, never to another slice, and holds a counted reference to it
in the field slot at offset 24, so freeing walks it like a field (`count` is 1)
and a loop over `<<_, rest:bits>>` allocates a constant amount per step without
copying. Equality compares the bits, whatever the representation.

NIR has one expression for bit arrays, `BitArray(BitArrayOp)`, which borrows
its operands and returns an owned value (`nir.rs` documents each operation):
`Build` (from segments), `Length`, `ReadInt`, `ReadFloat`, `IsFiniteFloat`,
`Slice` and `Matches`. Offsets and sizes are `Int` variables in bits. Lowering
(`lower/bit_array.rs`) turns the decision trees' `RuntimeCheck::BitArray`
tests (sizes, `bytes` alignment, non-negative read sizes, finite floats,
literal segments) into `Bool` variables and `If`s, and `BoundValue::BitArraySlice`
into reads; a segment read is reused on its path, including when a later size
refers to it (`<<len, payload:size(len)>>`). Literal segments are compared bit
by bit with `Matches` (literal `Int`s with the bits the decision tree computed,
strings with their encoded bytes); literal floats are read and compared like
Erlang (so `<<1.1:float-32>>` does not match itself). Segments whose value and
size are literals are encoded at compile time (`native/bits.rs`). Code
generation calls `runtime/gleam_rt_bits.c` for most operations, with inline
fast paths for the length, byte aligned 8/16/32-bit integer reads and 8-bit
integer writes at known byte positions.

Semantics follow the Erlang target: `Int` segments are truncated to their size
(two's complement, sign extended beyond 64 bits), a negative size counts as 0,
`little` puts the least significant byte first and the remaining `size % 8`
high bits last, `native` is little endian, 16-bit floats round to nearest
even (overflowing to infinity), float segments only match finite values of 16,
32 or 64 bits, UTF segments are validated on decoding. Building a float
segment whose size is not 16, 32 or 64, or a `bits` segment longer than its
value, panics (Erlang raises `badarg`). Reading an `Int` outside the fixnum
range panics like any `Int` overflow.

Not supported yet: `utf8_codepoint`, `utf16_codepoint` and `utf32_codepoint`
segments in patterns (the decision trees cannot express their variable size;
lowering reports them as unsupported), and `Int`s outside the fixnum
range (literals in segments with a dynamic size, reads of wider values). A
`String` variable in a `utf16` or `utf32` segment is encoded in UTF-16 or
UTF-32, like a literal and like JavaScript; the Erlang target writes its UTF-8
bytes instead.

C externals read bit arrays with `gleam_bits_length`, `gleam_bits_byte`,
`gleam_bits_data` and `gleam_bits_offset`, and build them with
`gleam_bits_new`, or `gleam_bits_alloc` then `gleam_bits_bytes` (`gleam_rt.h`).

## Functions and calls

- A Gleam function `f` in module `a/b` is the LLVM function `"a/b.f"`, with
  `tailcc`, `i64` parameters and an `i64` result. Gleam module names are
  unique in a build, so the names never clash. Private functions get internal
  linkage.
- Anonymous functions become functions `"a/b.f$1"`, `"a/b.f$2"`, ... taking
  the closure as their first parameter, followed by the arguments.
- Every call in tail position is a `tail call tailcc`, which LLVM guarantees to
  be a jump on the supported targets.
- A function used as a value becomes a static closure `"a/b.f$closure"` whose
  code `"a/b.f$code"` drops the closure argument and tail calls `"a/b.f"`. Both
  are `linkonce_odr`, emitted by every module that needs them.
- Module constants are constant `i64` globals `"a/b.NAME"` holding the word.

## Externals (FFI)

```gleam
@external(native, "./ffi.c", "my_symbol")
pub fn print(s: String) -> Nil
```

The first argument is a C source file relative to the module, like
JavaScript's `.mjs` path; the build compiles and links it. The second is the C
symbol. A C external takes `gleam_value` (`uint64_t`) arguments, which it
*borrows*, and returns an owned `gleam_value`. `runtime/gleam_rt.h` provides
the helpers to build and read values. The module defining the external emits
the Gleam-ABI wrapper `"a/b.print"`.

## Panics

`panic`, `todo`, failed `let assert` and failed `assert` call
`gleam_rt_panic(kind, module, function, line, message)`, which prints the
error to stderr and exits with status 1.

## Building, running, testing

- `gleam build --target native` writes `build/<mode>/native/<package>/_gleam_artefacts/<module>.bc`
  (`/` in the module name replaced by `@`, like `.erl` files) and copies the
  package's `.c`/`.h` FFI files from `src/`, `test/` and `dev/` next to them,
  keeping their relative paths. The runtime is written once per build, to
  `build/<mode>/native/gleam_rt.c` and `gleam_rt.h`.
- `gleam run --target native [-m module]` and `gleam test --target native`
  also write the entry module `build/dev/native/<root package>/_exe/<module>.entry.bc`
  and link the `.bc` of every module in the build (every package's, found
  from the build's module interfaces, so stale files are ignored), every
  copied `.c` file and `gleam_rt.c` with
  `clang -O2 -Wno-override-module ... -I build/dev/native -o build/dev/native/<root package>/_exe/<module> -lm`,
  then run the executable with the program's arguments and exit with its
  status. clang is `$GLEAM_CLANG`, else `$CLANG`, else the first of `clang`
  and `clang-22` on `PATH` reporting LLVM 22 or newer.

## Phases

1. Slice: `Int`, `Float`, `String`, `Bool`, `Nil`, custom types, tuples,
   lists, records (access, update), closures, pipes, `use`, `case` with
   guards, `let assert`, `assert`, `panic`, `todo`, constants, externals to C,
   reference counting, `gleam run`/`gleam test` on `--target native`.
2. `BitArray`s and bit array patterns (done, see above), string prefix patterns, `echo` and
   `string.inspect` (type descriptors), the `test/language` suite on native,
   a `gleam_stdlib` with native externals.
3. Performance: Perceus reuse, borrow inference, unboxed Int/Float, inlining,
   bignum promotion.
4. DWARF debug info, cross-compilation (target triples), wasm.
