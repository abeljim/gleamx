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
  native::reuse   -> nir::Module   Perceus reset / reuse
  native::borrow  -> nir::Module   borrowed parameters and returns
  native::rc      -> nir::Module   explicit Dup / Drop, owned calling convention
  native::unique  -> nir::Module   unchecked resets, unique-argument variants
  native::llvm    -> bitcode       one .bc per Gleam module
link (compiler-cli): clang -O2 -g *.bc runtime/gleam_rt.c <ffi .c files> -o <exe>
```

Each stage is in `compiler-core/src/native/`. `nir.rs` defines the IR and its
printer (snapshot tests print NIR before and after `rc`).

Modules carry no target triple or data layout: clang compiles them for the
target it links for, so the same bitcode serves every target (see
[Cross-compilation](#cross-compilation)). The supported architectures are
x86_64 and aarch64.

## Values

Every Gleam value is one 64-bit word (`i64` in LLVM), except that a `Float`
is *unboxed* wherever its static type is `Float`: the 64 bits of the IEEE 754
double, which are not a word (they may look like a pointer). Where a word is
needed it is boxed in a `FLOAT` object; see [Float boxing](#float-boxing).

| Gleam value | Word |
| --- | --- |
| `Int` | fixnum `(n << 1) \| 1` for n in [-2^62, 2^62), else pointer to an `INT` object (see [Ints](#ints)) |
| `UtfCodepoint` | fixnum of the code point |
| constructor without fields (incl. `Nil`, `True`, `False`, `[]`, `#()`) | immediate `(tag << 1) \| 1` |
| constructor with fields, tuple, `[x, ..y]` | pointer to a `FIELDS` object (`RAW_FIELDS` for a constructor with fields declared `Float`) |
| `Float` | unboxed: the double's bits; in a field declared `Float`: the double itself; boxed (in other fields, closures, generic code): pointer to a `FLOAT` object |
| `String` | pointer to a `STRING` object (UTF-8) |
| `BitArray` | pointer to a `BITS` object |
| function value | pointer to a `CLOSURE` object |

A word is a pointer exactly when its low bit is 0. No word is 0.

Tags: a custom type's constructors are numbered in declaration order
(`constructor_index`), except `Bool`: `False` is 0 and `True` is 1, so a Bool
word is 1 or 3. `Nil` is 0. `[]` is tag 0 (word 1) and `[x, ..y]` is a
`FIELDS` object with tag 1 and fields `[x, y]`. Tuples are `FIELDS` objects with
tag 0, except the empty tuple `#()`, which is the immediate of tag 0.

`Int`s are arbitrary precision, like on Erlang: a result outside the fixnum
range is an `INT` object, never an overflow. `/` and `%` truncate like
Erlang's `div`/`rem`, and divide by zero gives 0. `/.` by zero gives that
zero: `x /. -0.0` is `-0.0`, as on Erlang.

`==` on Floats is exact, like Erlang's `=:=`, which Gleam's `==` compiles
to: two Floats are equal when their bits are, so `0.0 != -0.0`, in
patterns too, while `<.` and friends compare them as numbers (`-0.0 <. 0.0`
is False). `!=` is the negation of `==` (`=/=` on Erlang).

### Objects

Every heap object starts with an 8-byte header:

```c
typedef struct {
  uint32_t rc;      // reference count; 0 = immortal (static data)
  uint16_t tag;     // constructor tag (FIELDS, RAW_FIELDS), bit offset (BITS), 0 otherwise
  uint8_t kind;     // GLEAM_KIND_*
  uint8_t count;    // number of fields (FIELDS, RAW_FIELDS, CLOSURE, BITS), 0 otherwise
} gleam_header;
```

| kind | layout after the header |
| --- | --- |
| `FIELDS` = 0 | `count` value words |
| `RAW_FIELDS` = 7 | `count` fields, each a value word or a raw double, then the `uint64_t` mask of the raw ones; see [Float boxing](#float-boxing) |
| `CLOSURE` = 1 | code pointer, then `count` captured value words |
| `FLOAT` = 2 | `double` |
| `STRING` = 3 | `uint64_t byte_length`, the bytes, a NUL byte (not counted) |
| `BITS` = 4 | `uint64_t bit_length`, `const uint8_t *data`, then the bytes, or for a slice (`count` 1) the `BITS` object holding them; see [Bit arrays](#bit-arrays) |
| `INT` = 5 | `uint64_t` limb count n, then n `uint64_t` limbs of the magnitude, least significant first; `tag` 1 when negative; see [Ints](#ints) |
| `DICT` = 6 | a node of a `Dict`'s trie; see [Dicts](#dicts) |

Fields start at offset 8: field `i` of a `FIELDS` or `RAW_FIELDS` object is
at `8 + 8 * i`, and capture `i` of a closure at `16 + 8 * i`. An object has at most 255 value
fields; a constructor, tuple or closure needing more is a compile error
(`native::Error::Unsupported`) for now.

Static data (string literals, constants, closures of top-level functions) is
emitted as constant globals with `rc` 0. `Dup` and `Drop` leave rc 0 objects
alone.

## Reference counting

Non-atomic counts: an object belongs to the heap of one process, which
alone references it (see "Processes"). The calling convention is *owned*: a Gleam
function consumes its arguments and returns an owned result, so tail calls stay
tail calls. A closure call also consumes the closure. The `rc` pass makes every
variable used exactly once by inserting `Dup` (rc + 1) and `Drop` (rc - 1,
freeing at 0), placing a `Drop` as early as possible (right after the last use,
or at the start of each branch the variable is not used in).

Borrowing operations (`Prim`, `CallExternal`, `Field`, `Inspect`, `BitArray`,
`Switch`, `If`, `Panic`) read their operands without consuming them. A `Field` result is borrowed from
its object, so `rc` dups it, unless it is lent (see "Lent variables"). A
variable passed to an owned and a borrowed parameter of the same call is
dupped before the call and dropped after: the callee may reset what it owns
while it reads what it borrows.

A variable's `Repr` comes from its type and lets `rc` and codegen skip work:

- `Immediate`: never a pointer (`Bool`, `Nil`, `UtfCodepoint`, custom types
  whose constructors have no fields, and `Int`s known to be fixnums: literals
  in the fixnum range, bit array lengths). No reference counting.
- `Boxed`: always a pointer (`String`, `BitArray`, non-empty tuples, functions,
  custom types whose constructors all have fields, boxed `Float`s). No
  low-bit check.
- `Any`: either (`Int`, type variables, `List`, other custom types).
- `Float`: an unboxed `Float`, not a word. No reference counting.

Freeing an object drops its fields iteratively, with an explicit work list,
so a long list does not overflow the C stack.

### Reuse

`native::reuse` (before `rc`) implements Perceus reuse: when an object read
with `Field` (so a `FIELDS` or `RAW_FIELDS` object) dies on a path that then
constructs an object of the same layout (as many fields, the same raw
fields), `let w = reset x` goes right after `x`'s last use (a use that only
reads it) and the first such construct on each path becomes
`Reuse { token: w, .. }`. `reset` (`gleam_rt_reset`) drops a unique object's
fields (not its raw ones), overwriting them with `Nil`, and hands over its
memory as the token; a shared object loses a reference and the token is
`Nil`. `Reuse` writes the new object (header, fields and mask) over the
token's when it has the same kind and field count, so the same size
(checked at run time: a `Field` layout is a lower bound for a field shared
by variants of different layouts), else frees it and allocates. Tokens are counted like any value, so an unused
one is dropped, freeing the memory. `list.map`, `list.reverse` or a tree
insert on unique data thus rewrite cells in place.

After `rc`, fields read from the object and dupped right away, then unused
until the reset, are not dupped (raw fields are never dupped, as they are not
counted): the reset keeps them (`Reset { kept }`),
handing them the field's reference when unique and dupping them when shared
(Lean's `ExpandResetReuse`), so a unique reset changes no other counts.

### Borrowed parameters

`native::borrow` (after `reuse`, before `rc`) infers which parameters of the
functions called directly in the module can be borrowed (Lean's borrow
inference): all start borrowed; one becomes owned when the function returns
it, stores it, passes it to a closure, a join point or an owned parameter,
or resets it or a field of it; and a parameter becomes owned when a tail
call passes it an owned variable, which would otherwise have to be dropped
after the call. A borrowed parameter, and the fields read from it, are never
dropped and are dupped only where consumed, so read-only traversals
(`list.fold`, `list.contains`, `list.length`) touch no counts.

Other modules, closures and function values keep the owned convention: a
function `f` borrowing any parameter becomes a private worker `f$borrow`,
and `f` a wrapper calling it then dropping the borrowed arguments. Direct
calls in the module call the worker; `Function::borrowed` lists its borrowed
parameters, which `rc` and the validator use at call sites.

A function borrowing a parameter may also return a value borrowed from it
(`Function::borrowed_return`, printed `-> &0`), when every return returns
that parameter's fields (transitively, and what the functions it calls
return borrowed from them) or an immediate or static object: a getter. It
returns without a dup, and its caller treats the result like a field of
the argument (dupped when owned, else lent). This is inferred to a fixpoint
over the module's functions, all borrowed at first; a caller that does not
return a borrowed result as borrowed dups it after the call, which is then
no longer a tail call (in a loop of tail calls the functions all return the
others' results, so they agree and keep their tail calls). The owned wrapper
dups the result before dropping the arguments.

### Lent variables

A field read or a borrowed return from an owned variable needs no reference
of its own when the variable outlives it (`rc::lend`, `Function::lent`,
printed `lent v3 from v0`): the variable is only read (never consumed), and
wherever its root (the owned variable at the end of its chain of lenders) is
consumed, neither that statement nor what follows uses it. `rc` then counts
every use of a lent variable as a use of its root, which is dropped after
the last one (also in join point bodies: the jumps hand the root over). So
`p.x + p.y`, or `owner(account).name`, touch no counts. A field used after
its object is reset (which frees the fields of a unique object) or moved
away gets a reference instead (and a reset keeps it). With borrowed returns,
this makes the `records` benchmark 7% faster (164 to 152 ms, functions
aligned to 64 bytes to rule out code placement: unaligned, a 39-byte change
elsewhere in `nbody` moved it by 5%), and removes 14% of the dups of the
standard library and benchmarks.

Floats are unboxed (see "Float boxing"), and `Int`s are fixnums (see
"Ints").

### Unique variants

`native::unique` (after `rc`) knows which variables are unique (their
object has one reference): new objects (`Construct`, `Reuse`,
`MakeClosure`), results of calls known to return unique values, and the
parameters of a variant, until something dups them or passes them where
they could be dupped (a borrowed parameter, an external, a primitive; field
reads, switches and `Inspect` do not). A reset of a unique variable is
marked `unique` (printed `reset unique v0`): it calls
`gleam_rt_reset_unique`, which drops the fields without checking the count,
and the reuse of its token does not check for `Nil`.

A call passing unique arguments to owned parameters of a function of the
module that can use them calls a private copy of it, `f$unique<mask>` (the
mask of those parameters), where they are unique. A function can use a
parameter's uniqueness when it resets it, or passes it on still unique to
such a parameter (to a fixpoint), and either calls itself with a unique
value for it again (a loop carrying its uniqueness) or does not call itself.
A loop passing itself a new state (`loop(State(..state, n: state.n + 1))`)
thus runs in its variant from the second iteration on. Elements read from a
unique object are not known to be unique (other objects may share them), so
a traversal of a unique list or tree would only skip the check of its first
cell: no variant then, as a copy costs more (a function with two callers is
inlined less: a copy of `insert` made the `tree` benchmark 9% slower). Which
variants exist, and which return unique values, is a fixpoint over the
variants called from the module's functions (at most 8 per function).

This makes the `state` benchmark 6% faster (517 to 488 ms, aligned). The
interpreter fails on a unique reset of a shared object, and so does the
runtime built with `GLEAM_RT_SYSTEM_MALLOC`, which checks the compiler's
claims across the test suites.

## Allocation

Objects are allocated with `gleam_rt_alloc(size)` and freed by
`gleam_rt_free` (`runtime/gleam_rt.c`, whose comments state the invariants).
Objects of more than 256 bytes use malloc and free. Smaller ones come from
the runtime's allocator, in size classes of 8-byte granularity: class n
holds blocks of 8 * n bytes, n from 1 to 32 (a `Float` is 16 bytes, a list
cell or 2-field record 24, a 4-field record 40).

- Each process has a heap of its own (see "Processes"): its pages, the
  `recent` caches below and its large objects, so that it can be freed at
  once when the process exits.
- Blocks are in pages aligned to their size, each holding blocks of one
  class after a 64-byte header, and each with its own free list (free list
  sharding, as in mimalloc). A heap takes small pages (4 KiB) until it has
  16 pages, then big ones (64 KiB): a small process needs a page per class it
  uses, and a big heap is faster with big pages (blocks allocated in turn
  are contiguous over more memory; with only small pages, `records` takes
  65% more cycles for the same instructions). Pages come from 64 KiB
  segments, each a big page or 16 small ones, taken from `aligned_alloc`ed
  arenas of 1 to 512 segments. A class allocates from its current page's
  free list, then from the page's never used rest; when the page is full it
  takes another page of the class with free blocks, else an empty page,
  else a new one. Freeing pushes a block onto its own page's free list (the
  page is the block's address rounded down to 64 KiB if that is a big page,
  else to 4 KiB: a segment's first page header says which), and a page whose
  blocks are all free is reset, to hand out its blocks in address order
  again, or goes to the pool of empty pages any heap and class can take.
  Each scheduler thread has a pool of its own, which takes and gives back
  16 pages at a time from and to a shared, locked one, keeping at most 64
  of each size.
  A heap lists its full pages too, so all its pages can be found.
- Each class also caches its last 64 freed blocks (`recent`), reused first:
  they are likely in the cache, and an object freed and another allocated
  in turn (copying the path of a tree, rebuilding a list) reuse the same
  blocks without touching page headers.
- Code generation pops `recent` inline for objects of a known small size
  (`alloc_small` in `llvm/body.rs`), calling `gleam_rt_alloc` only when it
  is empty, so it relies on the layout of the running process's size classes
  (16 bytes per class: the list, then its length) and increments its live
  object count itself. Both are in the process's block ("Schedulers").
- Freeing needs to know whether an object is small. It computes the
  object's size from its header and length fields (`object_size`): 8 + 8 *
  count for `FIELDS`, 16 + 8 * count for `CLOSURE` and `RAW_FIELDS`, 16 for
  `FLOAT`, 16 +
  length + 1 for `STRING`, 24 + ceil(bits / 8) for a `BITS` holding its
  bytes and 32 for a slice, 16 + 8 * limbs for `INT`, 24 + 8 * value words
  for `DICT`. So an object must be allocated with exactly that size (the
  helpers in `gleam_rt.h` are; C externals should use them). Static objects
  (rc 0) are never freed. Reusing a block for another object (Perceus) is
  sound when both are small and the new one fits the block's class, or both
  are large, but the `GLEAM_RT_SYSTEM_MALLOC` check below wants equal sizes.
- Memory is never returned to the system: freed small blocks stay in their
  pages, so a program holds its peak small-object usage in whole pages
  (empty pages are reused by any heap and class). Large objects are freed
  with free; each is malloc'ed after 16 bytes linking it into its heap's
  list of large objects.
- A heap is only touched by its process, on whichever thread runs it
  (and, before it runs, by the process spawning it, copying its function
  in), so it needs no locks.

A single free list per class (last freed, first reused) scrambles the
order of the blocks it hands out over time, and so the order of the cells
of the lists built from them: the `lists` benchmark (map, filter, reverse
and fold over a million-element list, 20 rounds) took 185 ms for 1 round,
1.6 s for 5 and 10.9 s for 20 with glibc's malloc, which misses the cache at
nearly every cell, and takes 111 ms, 354 ms and 1.26 s with pages. The
inline fast path saves a quarter of the time of `float_loop` (boxed
`Float`s) and 5% of `lists`.

Debugging: building the runtime with `-DGLEAM_RT_SYSTEM_MALLOC` allocates
every object with malloc after a 32-byte prefix holding its size (and its
heap's links), frees it
with free (the inline path then always finds `recent` empty), and checks
when freeing that the header implies the size it was allocated with. Use
it with AddressSanitizer, which cannot see use after free inside pages:
link with a wrapper as `GLEAM_CLANG`, such as

```sh
#!/bin/sh
exec clang "$@" -DGLEAM_RT_SYSTEM_MALLOC -g -fsanitize=address,undefined
```

and run with `ASAN_OPTIONS=detect_leaks=0` (a caught panic leaks on
purpose; `GLEAM_RT_CHECK_LEAKS=1` counts leaks either way).
`tests/runtime_stress.c` allocates and frees objects of every kind and
size, checking that live objects never change; `cargo test` runs it with
and without `GLEAM_RT_SYSTEM_MALLOC`, and its header says how to run it
under the sanitizers.

## Ints

An `Int` is a fixnum `(n << 1) | 1` when n is in [-2^62, 2^62), and
otherwise a pointer to an `INT` object (a bignum):

```text
offset 0   header: tag = 1 when negative, 0 otherwise; count = 0
offset 8   uint64_t n, the number of limbs (at least 1)
offset 16  n uint64_t limbs of the magnitude, least significant first,
           the last one non-zero
```

The form is canonical: a value in the fixnum range is always a fixnum, and
an `INT` object always holds a value outside it. So two `Int`s are equal
exactly when their words are, or when both are `INT` objects with the same
sign and limbs, and a fixnum never equals an `INT`. `Int` literals outside the
fixnum range are static `INT` objects (rc 0), in functions (`Expr::BigInt`)
and in constants (`ConstantValue::BigInt`). `UtfCodepoint`s are always
fixnums.

`Int` is `Repr::Any`, so `Int` variables are reference counted: `Dup` and
`Drop` check the low bit and do nothing for a fixnum. Literals in the fixnum
range are `Immediate`, and the code generator knows the variables bound to
one, so they cost nothing. Bit array offsets and sizes are `Int`s too.

Every `Int` operation (`int_add`, `int_sub`, `int_mul`, `int_div`, `int_rem`,
`int_negate`, the comparisons and `int_eq`) has an inline fast path: when the
operands are fixnums (one `and` of the words and a test of the low bit,
skipped for operands known to be fixnums), it computes on the words with
LLVM's `*.with.overflow` intrinsics (`a + b - 1`, `a - (b - 1)`,
`(a - 1) * (b >> 1) + 1`, `2 - a`), and only when an operand is an `INT` or
the result overflows the fixnum range does it call the runtime
(`gleam_rt_int_add` and friends in `runtime/gleam_rt_int.c`, which return a
fixnum whenever the result fits one). Comparisons call
`gleam_rt_int_compare`; `int_eq` is a word comparison unless both words are
pointers. The slow paths are marked unlikely. The fast path is computed
whatever the words are (the instructions are harmless on pointers), so one
branch tests both the tags and the overflow. `rc` drops the operands an
operation uses last right after it; on the fast path they are fixnums, so the
code generator only emits those drops on the slow path. The remainder of a
division by a fixnum literal is a fixnum, so lowering makes it `Immediate`.

Cost: a loop of fixnum arithmetic pays a tag test per operation and per
`Drop` of a loop variable. Measured at `-O2` (best of 5, x86_64), summing
1..10^8 takes 87 ms (36 ms before bignums, when LLVM could reason about the
plain words), `fib(35)` 71 ms (57 ms), and a loop of `acc + n % 7 * 3` over
10^8 values 248 ms (121 ms).

Fixnums are the unboxed representation of `Int`: an `Int` in a variable,
a field or a list never allocates unless it leaves the fixnum range, and
`Drop` of one costs a tag test. There is no separate raw `Repr` for `Int`s
as there is for `Float`s, because a raw word cannot hold a bignum, so every
operation would still need its overflow check and a way back to the tagged
form. What a raw form would save is the tag tests, shifts and retagging
between operations. Measured against C at `-O2`, with link-time
optimisation, best of 7 (2026-12):

| loop over 10^8 values | Gleam | C (`int64_t`) |
|---|---|---|
| `acc + n % 7 * 3` | 260 ms | 114 ms |
| `acc + n` | 86 ms | 4 ms (LLVM computes the sum in closed form) |
| `(acc + i * 3) % 1_000_000_007` (`native/bench` `int_loop`, 5 * 10^7) | 270 ms | 230 ms |

The loop body is one tag test, the overflow checks (well predicted), and
`%` by a literal as a multiplication; closing the rest of the gap would
take speculative versions of loops whose `Int`s are known fixnums,
falling back to the tagged version on overflow, which is not done.

The runtime's bignums are sign and magnitude with 64-bit limbs: schoolbook
addition, subtraction and multiplication, and Knuth's algorithm D for
division, so operations are O(n * m) in the operands' sizes. Printing
(`gleam_rt_int_to_string`, used by `echo` and `string.inspect`) divides by
10^19 repeatedly. The interpreter (`interp.rs`) represents an `INT` object as
a `num_bigint::BigInt` and checks the canonical form.

`case` on `Int`s switches on the word with fixnum keys (an `INT` takes the
default branch); keys outside the fixnum range are compared with `int_eq` in
the default branch.

C externals build `Int`s with `gleam_int(int64_t)` (an `INT` when outside the
fixnum range), `gleam_rt_int_from_u64` and `gleam_rt_int_from_string`, and
read them with `gleam_int_to_i64(value, &fits)`, `gleam_int_fits_i64`,
`gleam_int_value` (exact when the value fits an `int64_t`, else its low 64
bits), `gleam_int_is_fixnum`, `gleam_rt_int_to_string` and the `INT` object
accessors (`gleam_bigint_negative`, `gleam_bigint_length`,
`gleam_bigint_limbs`); the arithmetic functions are also available
(`gleam_rt.h`).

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
`Slice`, `Matches`, `CodepointLength` and `ReadCodepoint`; `float` segments
are unboxed `Float`s (`gleam_rt_bits_put_float` takes and
`gleam_rt_bits_read_float` returns the double's bits). Offsets and sizes
are `Int` variables in bits. Lowering (`lower/bit_array.rs`) turns the
decision trees' `RuntimeCheck::BitArray` tests (sizes, `bytes` alignment,
non-negative read sizes, finite floats, valid codepoints, literal segments)
into `Bool` variables and `If`s, and `BoundValue::BitArraySlice` into reads;
a segment read is reused on its path, including when a later size refers to
it (`<<len, payload:size(len)>>`).

A `utf8_codepoint` or `utf16_codepoint` segment has no size known before
decoding it: the decision tree's `SegmentIsUtfCodepoint` test comes first,
and the following offsets and sizes add a `VariableUsage::CodepointLength`,
the codepoint's length in bits. Lowering computes it once per path with
`CodepointLength` (0 when no valid codepoint starts there, so the test is
`length > 0`), then reads the codepoint with `ReadCodepoint`. A
`utf32_codepoint` is 32 bits, checked after its size test. Literal segments are compared bit
by bit with `Matches` (literal `Int`s with the bits the decision tree computed,
strings with their encoded bytes); literal floats are read and compared like
Erlang (so `<<1.1:float-32>>` does not match itself). Segments whose value and
size are literals are encoded at compile time (`native/bits.rs`). Code
generation calls `runtime/gleam_rt_bits.c` for most operations, with inline
fast paths for the length, byte aligned 8/16/32-bit integer reads and 8-bit
integer writes at known byte positions. Sizes and offsets are `Int`s; reads
only happen after the size tests passed, so their offsets and sizes are
fixnums. A segment size that is an `INT` counts as 0 when negative and panics
when positive (Erlang raises an error too).

Semantics follow the Erlang target: `Int` segments are truncated to their size
(two's complement, sign extended beyond 64 bits), a negative size counts as 0,
`little` puts the least significant byte first and the remaining `size % 8`
high bits last, `native` is little endian, 16-bit floats round to nearest
even (overflowing to infinity), float segments only match finite values of 16,
32 or 64 bits, UTF segments are validated on decoding. Codepoint segments
match like Erlang's `utf8`, `utf16` and `utf32`, at any bit offset: not
overlong UTF-8, surrogates, values above U+10FFFF or unpaired UTF-16
surrogates. Building a float
segment whose size is not 16, 32 or 64, or a `bits` segment longer than its
value, panics (Erlang raises `badarg`). `Int` segments of any size are
written from the two's complement of the value, `INT`s included, and reading
one gives an `INT` when it is outside the fixnum range.

A `String` variable in a `utf16` or `utf32` segment is encoded in UTF-16 or
UTF-32, like a literal and like JavaScript; the Erlang target writes its UTF-8
bytes instead.

C externals read bit arrays with `gleam_bits_length`, `gleam_bits_byte`,
`gleam_bits_data` and `gleam_bits_offset`, and build them with
`gleam_bits_new`, or `gleam_bits_alloc` then `gleam_bits_bytes` (`gleam_rt.h`).

## Functions and calls

- A Gleam function `f` in module `a/b` is the LLVM function `"a/b.f"`, with
  `tailcc`, `i64` parameters and an `i64` result. Gleam module names are
  unique in a build, so the names never clash. Private functions get internal
  linkage. A parameter or result whose *declared* type is `Float` is an
  unboxed `Float`; every other one is a word (see
  [Float boxing](#float-boxing)).
- Anonymous functions become functions `"a/b.f$1"`, `"a/b.f$2"`, ... taking
  the closure as their first parameter, followed by the arguments.
- Every call in tail position is a `tail call tailcc`, which LLVM guarantees to
  be a jump on the supported targets.
- A function used as a value becomes a static closure `"a/b.f$closure"` whose
  code `"a/b.f$code"` drops the closure argument and tail calls `"a/b.f"`. Both
  are `linkonce_odr`, emitted by every module that needs them. Closures take
  and return words, so a function with unboxed `Float` parameters or result
  is used as a value through its wrapper `"a/b.f$boxed"` (the closure is
  `"a/b.f$boxed$closure"`).
- Module constants are constant `i64` globals `"a/b.NAME"` holding the word.
  A constant's initializer must be a link-time constant, and the word in
  another module's global is not one, so a constant referring to another
  constant gets a copy of its value (from the module interface; a record
  read from the build cache names its constructor only by name, which
  lowering looks up in the interfaces of the build). Functions referred to
  by constants are not private, since the copies can refer to them.
  Functions read other modules' constants from their globals.

## Float boxing

A `Float` is unboxed wherever its static type is `Float` (`Repr::Float` in
NIR): the bits of the double, in an `i64` (LLVM `bitcast`s it to a `double`
for arithmetic, for free). It is not reference counted. Float primitives
(arithmetic, comparisons, `==` on `Float`s, literals, bit array `float`
segments) take and give unboxed `Float`s, so a loop over `Float`s allocates
nothing.

A field whose *declared* type in its constructor is exactly `Float` holds
the double itself (a *raw* field, see below). Other positions hold a
uniform word whatever the value's type: there a `Float` is a `FLOAT` object
(`header`, `double`), made by the primitive `float_box` (which allocates,
rc 1) and read by `float_unbox`. Lowering boxes and unboxes
(`Lowerer::coerce`) at these boundaries:

- Other object fields: a field whose declared type is a type variable (even
  when instantiated at `Float`, as in `Box(1.5)` or `Ok(1.5)`), tuple and
  list cell fields, and closure captures hold boxed `Float`s. Reading such a
  field at type `Float` reads the double out of the box: an `Expr::Field`
  of a field that is not raw into a `Repr::Float` variable is an unboxing
  read (no dup, no drop).
- Generic code: a direct call to a Gleam function passes unboxed `Float`s
  exactly for the parameters whose *declared* (generalised) type is `Float`,
  and gets an unboxed result when the declared result is `Float`; the
  callee's type comes from the module interfaces (the call site's type is
  an instantiation). So `identity(1.5)` boxes its argument and unboxes its
  result, while `float.add(a, b)` passes the doubles.
- Closures take and return words: an anonymous function unboxes its `Float`
  arguments on entry and boxes a `Float` result, and a closure call boxes
  arguments and unboxes the result. A top-level function with unboxed
  `Float` parameters or result is used as a value through its `$boxed`
  wrapper (taking and returning words, calling the function), defined by
  its module, as public as the function, for every public such function and
  for the private ones used as values (also in constants, which other
  modules copy). Constructor wrappers take words already.
- C externals keep the C API: `gleam_value` arguments and results, `Float`s
  boxed. The Gleam-ABI wrapper of an external with `Float` parameters or
  result boxes and unboxes around the C call; its `$boxed` wrapper calls the
  C function directly.
- `echo` and `string.inspect` inspect a boxed `Float`.
- Module constants are words: a `Float` constant is inlined as a literal,
  and a constant holding `Float`s holds static `FLOAT` objects (or the
  doubles themselves, in raw fields).
- The entry module calls the `$boxed` wrapper of a `main` or test function
  returning a `Float`, as it drops a word.

Boxing allocates only when no word holding the `Float` is at hand: a literal
is a static object; a `Float` read from a boxed field is boxed by reading the
field again as a word; a `Float` unboxed from a word (an argument of a
closure, a generic function's result) is boxed in that word; and a `Float`
boxed once in a scope is not boxed again there. A `Float` read from a raw
field has no word: boxing it allocates.

Tail calls stay tail calls when the caller and the callee return the same
representation, which is the case for self-recursive `Float` functions (the
declared types are the same). A call whose result needs boxing or unboxing
before it is returned (a closure returning a direct call's `Float`, a
`Float` function returning a generic function's result) is not a tail call.

The validator checks that unboxed `Float`s and words are not mixed up: what
each primitive takes and gives, unboxed `Float`s in raw fields and words in
the others, closure and external calls, switches and conditions, jump
arguments matching their parameters, calls to functions of the module
matching their parameters, and one representation for all of a function's
results. The interpreter keeps an unboxed `Float` as its bits too, and does
not check it as a word.

### Raw `Float` fields

A constructor's field whose declared type is `Float`, among its first 64
fields, is *raw*: it holds the double itself, not a word. So a record of
`Float`s is one object (n-body's `Body`, with 7 `Float` fields, was 8
objects: the record and 7 boxes), and reading, updating and matching its
`Float`s neither boxes nor counts them. A field whose type is a type
variable stays a word whatever it is instantiated with (generic code reads
it without knowing the instantiation), and so do tuple and list cell
fields and closure captures. A constructor's raw field mask is a function
of its declaration alone, which every module computes the same way: from
the type's constructors in this module or in the module interfaces of the
build (which have every type's constructors, private and opaque ones
included).

A constructor with raw fields makes `RAW_FIELDS` objects:

```text
offset 0              header: tag, kind RAW_FIELDS (7), count = the number of fields
offset 8 + 8 * i      field i: a word, or a raw double when bit i of the mask is set
offset 8 + 8 * count  uint64_t mask: bit i set when field i is raw (never 0)
```

A constructor without raw fields keeps the `FIELDS` layout. Fields keep
their declared order and offsets, and the mask goes after them rather than
before: a field shared by variants (`shape.r`, read without knowing the
variant) has the same declared type, so the same rawness, in every variant,
and is at the same offset whether a variant has raw fields or not. So code
reading a field only needs to know whether that field is raw, which the
declaration says.

In NIR, `ObjectLayout::Fields { count, raw }` (printed `fields/3 raw[0, 2]`)
says which fields a `Field` reads are raw, and `Construct`, `Reuse` and
constant `Object`s carry their constructor's mask (printed
`#0 raw[0, 2](..)`). A raw field is constructed from an unboxed `Float`
variable, and read into one as it is. Lowering computes masks from the
declared types (`variant_raw`): constructors, record updates, patterns,
record access and guards, constructor functions (whose wrapper, taking
words like any closure, unboxes the raw fields' arguments), and constants
(a raw field of a static object holds the double; a `Float` constant is
always a literal).

Runtime code that does not know the type reads the mask from the object:
freeing, `gleam_rt_reset`, `==` (raw fields compare like `FLOAT` objects,
see [Values](#values)), hashing (raw fields hashed like `FLOAT`s),
`gleam_rt_compare` (raw fields ordered numerically), and untyped and typed
inspection (a raw field prints as a `Float`, in declared order). A new kind
rather than a flag on `FIELDS` means that code checking for `FIELDS`
objects (list cells, tuples, Dynamic atoms) cannot mistake a raw double for
a word. C externals read records with `gleam_is_fields`,
`gleam_field_is_raw`, `gleam_raw_field` and `gleam_field_value` (any field
as an owned word, boxing a raw one), and build them with `gleam_record_new`
and `gleam_set_raw_field` (`gleam_rt.h`). `gleam/dynamic` treats a
`RAW_FIELDS` object as a tuple, boxing its raw fields when decoding them.

Measured on x86_64 (the executables of `native/bench/run.sh`, run in
turn, best of 15), `nbody` (whose `Body` records are rebuilt at every
interaction and move, besides the tuples, lists and `float.square_root`
results it allocates) took 436 ms with boxed fields and takes 348 ms;
`tree`, without `Float`s, is unchanged.

## String prefix patterns

`case s { "ab" as prefix <> rest -> .. }` checks the prefix with the primitive
`string_starts_with(s, "ab")`. The rest is
`string_drop_prefix(s, "ab")`, a new `String` holding a copy of the bytes
after the prefix, computed on the paths that use it only (like the fields of
a matched record, see `lower/case.rs`). `prefix` is the literal. Checks on
the same string (literals and prefixes) are tested in order with `if`s; once a
prefix matched, the exhaustiveness checker only asks for the rest of the
longer prefixes and literals that start with it.

Copying makes `"a" <> rest -> f(rest)` loops quadratic in the length of the
string. A zero-copy rest would need a new object kind (a slice: a pointer
into its parent string, which it keeps alive), which every reader of a
`String` (runtime, FFI helpers, codegen) would have to handle; it is left for
the performance phase.

## Type descriptors

`echo` and `string.inspect` print values in Gleam syntax, but a word does not
say what it is: the immediate 5 is the Int 2 or the third constructor
without fields of some type, and a `FIELDS` object of tag 0 is a tuple or the
first constructor of a custom type. So printing needs the value's type, which
is known statically where it is inspected, up to type variables.

At an inspection site lowering builds a `nir::TypeDesc` from the value's type
and emits `Expr::Inspect { value, type_ }` (the value is borrowed, the result
is an owned `String`). The descriptor is a tree: `Int`, `Float`, `String`,
`BitArray`, `UtfCodepoint`, `Bool`, `Nil`, `List(e)`, `Result(o, e)`,
`Dict(k, v)` (the type `Dict` of `gleam/dict`, see [Dicts](#dicts)),
`#(a, b, ..)`, `fn/arity`, `Custom(symbol, args)` and `Unknown` for type
variables. A custom type is not expanded in the tree: `Custom` names the
type's `nir::CustomTypeDesc`, applied to the descriptors of its type
arguments. So `List(Option(Int))` is `List("gleam/option.Option$type"(Int))`,
and recursive types need no cycles.

Every module emits a `CustomTypeDesc` for each custom type it defines (also
private, opaque and external ones), in `nir::Module::custom_types`, as the
public constant `"<module>.<Type>$type"`: the constructor names by tag, and
the descriptors of their fields, where `Param(n)` is the type's `n`th type
parameter. Other modules refer to it by symbol; they cannot build it
themselves as lowering only sees the interfaces of other modules, not their
constructors. The prelude's types are built into the runtime.

In the runtime (`gleam_rt.h`) a descriptor is a `gleam_type_desc` (kind,
count, custom type, arguments) and a custom type a `gleam_custom_type_desc`
(name, parameter count, constructors with names and field descriptors), all
static data: the codegen emits one private constant per distinct
`TypeDesc` in a module. `gleam_rt_inspect(value, type)` walks the value and
the descriptor together on an explicit work stack. Entering a constructor's
fields pushes an environment holding the custom type's arguments (and the
environment they are relative to), so `Param(n)` resolves to the argument at
the use site, however deeply generic types nest. The interpreter
(`interp/inspect.rs`) implements the same printing.

When the type is `Unknown` (inside a generic function), or the value does not
fit its descriptor, the value is printed from its word alone: an immediate or
an `INT` object as an Int, a `FIELDS` object as a list if it is a chain of list cells, else as a
tuple when its tag is 0, else `//native(#tag(fields))` (so is a `RAW_FIELDS`
object, its raw fields printed as Floats); a closure as
`//fn(...) { ... }` (closures do not record their arity). C externals that
only receive a word can call `gleam_inspect_untyped(value)` for this.

`string.inspect` is an intrinsic: a call to `gleam/string.inspect` with an
argument is lowered to `Inspect` with the argument's type. Using it as a
function value calls the standard library's function, which can only inspect
the untyped word.

### Output format

The format is the Erlang target's (`compiler-core/templates/echo.erl`):

- Ints and UtfCodepoints as integers; Floats as the shortest digits that read
  back (`float_to_list(X, [short])`): decimal notation (`0.001`, `100.0`)
  when it is no longer than the scientific one (`1.0e-4`, `1.0e3`) and the
  magnitude is below 2^53, else scientific (`1.0e15`, `9.007199254740992e15`).
- Strings quoted, with `\"`, `\\`, `\n`, `\r`, `\t`, `\f` escaped and
  code points below 32 and from 127 to 159 written `\u{XXXX}`.
- `True`, `False`, `Nil`, `#(a, b)`, `#()`, `[a, b]`; a non-empty list whose
  elements are all Ints from 32 to 126 is `charlist.from_string("..")`, as on
  Erlang (where such a list is a charlist).
- Constructors by name, with their fields in parentheses, without labels:
  `Ok(1)`, `Node(Leaf, 1, Leaf)`, `None`.
- Functions as `//fn(a, b) { ... }`.
- Bit arrays as `<<1, 2, 3:size(4)>>`, except that a byte-aligned bit array
  holding valid UTF-8 prints as a string, as on Erlang (`<<104, 105>>` is
  `"hi"`, `<<>>` is `""`).
- Dicts as `dict.from_list([#(k, v), ..])`, the entries sorted by key
  (`gleam_rt_compare`), which is how Erlang prints a map of at most 32 keys
  of one type. Erlang prints a larger map in its internal order.

`echo value as message` writes `\x1b[90m<path>:<line>\x1b[39m <message>\n<value>\n`
to stderr, where `<path>` is the module's source file relative to its
package root, like on Erlang (the location is grey; without a message there
is no space after it). Lowering builds the header as a `String` and calls the
primitive `echo(header, inspected)`, which flushes stdout first so the output
interleaves as written. The value of `echo x` is `x`; `x |> echo` echoes the
previous step of the pipeline.

Differences from Erlang: values whose type is not known print from their word
(see above), where Erlang prints them in full; Floats can
be infinite or NaN on overflow, printed `Infinity`, `-Infinity` and `NaN`
(Erlang raises instead). The JavaScript target differs from Erlang more:
labelled fields, `1e+21`-style Floats, `//utfcodepoint(a)`.

## Externals (FFI)

```gleam
@external(native, "./ffi.c", "my_symbol")
pub fn print(s: String) -> Nil
```

The first argument is a C source file relative to the module, like
JavaScript's `.mjs` path; the build compiles and links it. The second is the C
symbol. A C external takes `gleam_value` (`uint64_t`) arguments, which it
*borrows*, and returns an owned `gleam_value`. `runtime/gleam_rt.h` provides
the helpers to build and read values, and `gleam_inspect_untyped` to show any
value (see "Type descriptors"). The module defining the external emits
the Gleam-ABI wrapper `"a/b.print"`.

C calls a Gleam function value (a closure) with `gleam_rt_call<n>(closure,
arg1, ..., argn)`, n up to 8. Closure code uses `tailcc`, which C cannot call,
so the entry module defines these as C-callable wrappers. They take the
closure and the arguments owned and return an owned result, so an external
calling a closure it borrowed dups it (and each borrowed argument) first.

A function that has neither a Gleam body nor a native external is left out
of the native build, as on JavaScript. The type checker only allows that for
private functions that only code unable to run on native uses, such as the
Gleam body of a function that has a native external.

## Panics

`panic`, `todo`, failed `let assert` and failed `assert` call
`gleam_rt_panic(kind, module, function, line, message)`, which prints the
error to stderr and exits with status 1 in the main process. In a spawned
process it ends the process instead (see "Processes").

`gleam_rt_catch_panic(run, &result)` calls `run` and returns 0 if it
panics, and `gleam_rt_catch_panic_closure(closure, &result)` does the same
for a closure, storing the panic's reason (see "Processes") in `result`.
The panic is still reported on stderr, then `longjmp`s back. The objects
that the abandoned frames owned are leaked, so `GLEAM_RT_CHECK_LEAKS` does
not report the process's heap after a caught panic.

## Processes

BEAM-style processes (`runtime/gleam_rt_process.c`) back
`gleam/native/process`, in the native target's own package
`native/gleam_native`: spawning, subjects and selective receive, links,
monitors, exit signals, timers and registered names, with Erlang's
semantics but an API of its own (no atoms or `Dynamic`; exit reasons are
`Normal`, `Killed` or `Abnormal(String)`). `gleam_rt.h` has the C API it
uses.

- Each process has its own heap ("Allocation") and stack. A process only
  references objects of its heap and static ones, so reference counts need
  not be atomic, even with processes running on several threads, and when a
  process exits its heap is freed at once, whatever it still held: a
  panicking or killed process leaks nothing.
- Messages are copied into the receiver's heap (`copy_value`), like on the
  BEAM, in two steps, since the receiver may be running on another thread:
  the sender copies the message into a fragment (chunks of memory of its
  own, malloc'ed), and the receiver copies it from there into its heap when
  it takes it, freeing the fragment. Static objects are shared, not copied.
  An object referenced more than once is copied once per message (a table
  maps it to its copy), so the sharing within a message survives (the BEAM
  copies a shared subterm each time). A bit array slice becomes a bit array
  holding its bytes. A process sending to itself keeps the value as is.
- Pids and references (monitors, timers, names) are `ID` objects (kind 8:
  the header, then a 64-bit id). A pid's id is the process's slot in the
  process table and the slot's generation, shown as
  `//native(<0.slot.generation>)`.
- A mailbox message has a kind and an integer key: a subject's message (its
  key the subject's tag, a unique Int, or its name's id), a monitor's
  `Down` (its key the monitor's id) or a trapped exit's `ExitMessage`.
  Receiving matches kinds and keys, without looking at the messages. The
  runtime makes the `Down`, `ExitMessage` and `ExitReason` values it
  delivers, so their constructors' order in `gleam/native/process` is fixed
  (`gleam_rt.h` lists it). A selector is a Gleam record of dicts from keys
  to handlers; the C external takes the selected message, and Gleam code
  runs its handler.
- Processes run on a scheduler per core ("Schedulers"). Each, the main one
  included, has an 8 MiB stack (`GLEAM_RT_STACK_SIZE` bytes, rounded up to
  a power of 2) whose pages the system commits as they are touched, so an
  idle process takes a few KiB of stack. Stacks are mapped 16 at a time and never
  unmapped: an exited process's stack is the next new process's. A process
  starts with a stack limit 64 KiB below the top of its stack; the first
  time it goes deeper, the stack check moves the limit to the end and marks
  it deep, and a deep process's stack pages but the top 64 KiB are given
  back to the system (`madvise`) when it exits. So most processes cost no
  system call (mapping and unmapping each stack took 20 us a process).
  There are no guard pages, which would cost a memory mapping each (Linux
  allows 65530 by default): Gleam code checks the stack instead ("Stack
  checks").
- `gleam_rt_context_switch` saves the callee-saved registers on the stack
  and swaps the stack pointer (assembly for x86_64 System V and AArch64; on
  other platforms, Windows included, the main process runs on the main
  thread's stack and `spawn` exits with an error). A process runs until it
  waits for a message, sleeps, exits or is preempted, then the next
  runnable process runs. A waiting process wakes on a message, its timer
  (each scheduler has a binary heap of deadlines) or an exit signal. When
  every scheduler has nothing to run, no timer is set and no process waits
  for I/O, the runtime reports a deadlock and exits with status 1, like Go
  (the BEAM would wait forever, but nothing could wake it).
- Preemption: a monitor thread, started by the first `spawn`, sets the
  stack limit of a process that ran 10 ms without a switch to the maximum.
  Its next stack check then fails: due timers fire and the next runnable
  process runs.
- Exit signals and links are Erlang's: a process exiting signals its links
  with its reason; `gleam_rt_kill` ends a process unconditionally with
  reason `Killed`; others ignore `Normal` and exit with any other reason,
  unless they trap exits, getting `ExitMessage`s instead. A monitor gets a
  `Down` (with `Abnormal("not alive")` for a process that is not alive).
  Signals are asynchronous, as on the BEAM: the process they end exits on
  its own stack when it next runs (soon: a waiting process is woken, and a
  running one's stack limit is raised so that its next stack check
  notices). Meanwhile `process.is_alive` is already `False`. The main
  process reports the signal and exits with status 1 (or returns from the
  `gleam_rt_catch_panic` it runs in). Since processes run in parallel, a
  process can exit before it is monitored, its monitor then getting
  `Abnormal("not alive")`: `gleam_rt_run_in_process` monitors the process
  it spawns before it can run.
- A panic in a spawned process (or a stack overflow) is reported with a
  `process: <0.slot.generation>` line and ends the process, with reason
  `Abnormal(message)` (`Abnormal("stack overflow")`).
- The program exits when the main process returns, whatever other
  processes are doing, like `gleam run` on Erlang, which halts the VM.
- `GLEAM_RT_CHECK_LEAKS=1` checks the heap of each process that returns
  normally (after dropping its unread messages), and the main heap at exit.
- gleeunit's native runner runs each test in a process of its own
  (`gleam_rt_run_in_process`), like eunit.
- `send_after` messages wait in a fragment until they are delivered to
  their destination (a pid, or a name looked up then).

Costs (`gleam_native`'s `dev/bench`, x86_64, 32 cores): `ping_pong` sends
an Int back and forth 500,000 times (a million messages and switches) in
0.21 s (0.16 s on one thread, before the fragments and locks; the same
program with `gleam_erlang` takes 1.2 s on Erlang, less its start-up);
`spawn` starts processes that each send a message to their parent, 3 us a
process (200,000 in 0.6 s). A process starts with a heap of no pages, a
4 KiB block and its stack's top page; most of its cost is touching that
memory for the first time. `parallel_dicts`, 64 processes building dicts,
takes 0.9 s, and 15 s with `GLEAM_RT_SCHEDULERS=1`; `parallel_fib` 17 ms
and 102 ms.

### Schedulers

The runtime runs processes on a scheduler per core (M:N, like the BEAM and
Go): `GLEAM_RT_SCHEDULERS` threads, by default as many as the system has
online cores. The main thread is the first scheduler's; the others, and the
monitor thread, start at the first `spawn`, so a program that never spawns
stays on one thread.

- A process's block (its control block: its heap's size classes and live
  object count, its stack limit, its mailbox, links and monitors) is at the
  lowest address of its stack's region, which is aligned to its size. Code
  finds the running process from the stack pointer: `(sp &
  gleam_rt_process_mask) | gleam_rt_process_base` (a base, with a mask of
  0, for the main thread's stack where processes are not supported).
  Generated code computes it once on entry to a function (`llvm.stacksave`
  and two loads, of variables declared constant), and reads the stack limit
  (offset 0), the size classes (16) and the live count (544) from it
  (`process_block` in `llvm.rs`). Unlike a thread-local variable, this stays
  right when a process moves to another thread in the middle of a function:
  LLVM assumes a function's thread does not change, and caches the address
  of thread-locals across calls. Nothing a process uses is thread-local;
  what each thread uses on its own (work lists, a page pool, the copy table)
  is its scheduler's, found through the running process too.
- Each scheduler has a run queue: a FIFO, and `runnext`, the process woken
  by a message from the one running (Go's), which runs next, so that two
  processes exchanging messages stay on one thread. An idle scheduler
  takes half of another's queue, or, after 5 us, a `runnext` that is still
  waiting while the process that woke it keeps running. Making a process
  runnable wakes a parked scheduler, unless one is already looking for work
  or the process goes in `runnext` (the monitor thread wakes one if it is
  still there 10 ms later). A scheduler with nothing to do parks on a
  condition variable until its next timer, or waits in the poller if no
  other scheduler does ("I/O").
- A process's shared state (its inbox, links, monitors, what it waits for)
  is locked by the spin lock of its slot in the process table, whose slots
  are in chunks that are never freed. A thread holds at most one such lock
  at a time. A receiver moves its inbox to its own list of messages under
  the lock, and looks through them without it.
- A thread switches into a process only once the thread that ran it last
  has switched away from it (`on_cpu`, as in Linux): only an idle
  scheduler, which holds no process, waits for that, so two threads never
  wait for each other's processes.
- A process exits on its own stack; the next code to run on its thread
  frees it (its heap, into the thread's pool, and its stack).
- Timers are their scheduler's, locked, so `cancel_timer` from another
  thread finds them.

Spin locks are short: copying a message happens outside them. The costs on
one thread compared with the scheduler before it, which ran processes on
the program's thread only (`native/bench`, same machine): the same
within noise, but for `nbody` (5% slower: freeing finds its heap through
the stack pointer). The tests run with 1 to 32 schedulers, under the
`poll()` loop too, and on AArch64 under qemu.

### Actors and supervisors

`gleam_native` builds OTP's behaviours in Gleam on `gleam/native/process`,
with an API close to `gleam_otp`'s:

- `gleam/native/actor`: an actor is a process looping over a selector (its
  subject's, plus any its initialiser or a handler gives), handing each
  message and its state to `on_message`, which returns `continue(state)`,
  `stop()` or `stop_abnormal(reason)`. `start` spawns it linked to the
  caller and waits for its initialiser (with a timeout, after which it is
  unlinked and killed): an `InitFailed` actor unlinks its parent before it
  exits, so only a panic in an initialiser takes the caller down. `named`
  registers it, so that `process.named_subject` reaches it across restarts.
- `gleam/native/supervisor`: a static supervisor, an actor trapping exits,
  starts its children (`gleam/native/supervision` specifications) in order
  and restarts them one for one, one for all or rest for one, as their
  restart type (`Permanent`, `Transient`, `Temporary`) says, allowing
  `intensity` restarts in `period` milliseconds (2 in 5 seconds by
  default). It stops a child by unlinking it and sending it
  `Abnormal("shutdown")`, then killing it after its timeout (supervisors
  get as long as they take). When its parent exits it stops its children in
  reverse order and exits with the same reason; with too many restarts,
  with `Abnormal("too many restarts")`. Significant children and
  `auto_shutdown` are as in OTP.
- `gleam/native/factory_supervisor`: children started while it runs, from
  one template given an argument (OTP's `simple_one_for_one`): a TCP
  server's connections, say. Its children are stopped all at once.

`process.exit(reason)` (`gleam_rt_exit_self`) ends the running process with
any reason, trapping exits or not: an actor stopping abnormally, or a
supervisor exiting with its parent's reason, uses it. There is no `sys`
module, logger or hot code upgrade.

### I/O

`runtime/gleam_rt_io.c` lets processes wait for I/O without stopping the
others, with libc only: epoll on Linux, `poll()` elsewhere (or with
`-DGLEAM_RT_POLL`, which CI tests on Linux too), pthreads for a pool.
`gleam_native`'s `gleam/native/tcp` is built on it.

- `gleam_rt_wait_fd(fd, events, timeout)`: the running process waits for a
  non-blocking descriptor to be readable or writable. A descriptor has at
  most one process waiting to read and one to write. As in Go's netpoller,
  epoll watches a descriptor from its first wait until it closes,
  edge-triggered for both directions, and an edge that comes while nobody
  waits is remembered, so the next wait returns at once: a wait costs no
  system call (adding and removing the descriptor at each wait cost a
  fifth of a TCP round trip). `poll()` builds its array from the directions
  processes wait for, at each poll.
- One scheduler polls at a time. Busy schedulers poll without waiting
  every 61 schedules, and an idle one waits in the poller until a
  descriptor is ready, a blocking call is done, its next timer is due or it
  is woken (through the pool's pipe) to steal work. With `poll()`, a wait
  for a descriptor or direction it does not watch wakes it, to poll them
  too. A deadlock is reported only when no process waits for I/O either.
- `gleam_rt_blocking(run, cleanup, data)` runs a C function on a pool thread
  (16 at most, started as needed) while its process waits, for calls with
  no non-blocking form: `getaddrinfo` (connecting to a host name), and
  files (see below). Pool threads queue what they did and write a byte to
  a pipe the poller watches. If the process exits first, `cleanup` frees
  `data` instead.
- Handles are descriptors owned by a process, closed when it exits (like
  Erlang's ports), unless given to another (`gleam_rt_handle_give`). A
  handle's id is the descriptor and a 30-bit generation, so it names
  nothing once closed, even when the system reuses the descriptor's number;
  closing one wakes the processes waiting for it, which find it closed.
  With several schedulers, a process on another thread may have just got
  the descriptor from the handle: closing shuts the socket down at once,
  but closes the descriptor only once every scheduler running a process has
  switched since (processes get a handle's descriptor again after waiting),
  so its number is not reused meanwhile. The closes waiting are a ring in
  the order they were made, so a scheduler switching closes the ones due
  from its front, a batch at a time, without holding a lock while it
  calls `close`.
- Each descriptor has its own lock, for its waiters, readiness, owner and
  data: processes using different descriptors never wait for each other.
  It is taken before a process's lock (a process's handles are under its
  lock), never with another descriptor's. Finding a handle's descriptor
  (`gleam_rt_handle_fd`, before each send or receive) takes no lock at
  all: the descriptors' table grows a page at a time and never moves, and
  a handle's generation and owner are written atomically. A handle closing
  meanwhile can be found open, which is safe for the same reason as above.
  With the `poll()` event loop, the poller marks that it waits before
  reading what to watch, and a process starting to wait marks what it
  waits for before reading whether the poller waits, so one of them sees
  the other (the poller is woken). A process exiting closes its handles
  once it is out of the process table, so no other process changes its
  set of handles meanwhile. With 32 schedulers serving 1 KiB files, the one
  lock all descriptors had, and the closes' list scanned under it, held
  gale to 93,000 requests a second; it serves 294,000 since.
- `gleam_rt_notify_fd(fd, tag)`: instead of waiting, the running process
  asks for a message (with a subject's tag and `Nil`) once a descriptor is
  readable, to wait for it and for other messages at once with a selector,
  like Erlang's `{active, once}` sockets. The request takes the place of
  the descriptor's reader until the message is sent (or a wait or another
  request cancels it), and counts as waiting for I/O. As the poller only
  sees new bytes coming (edge-triggered), the request first checks with a
  `poll()` of no timeout whether bytes are there already, and sends the
  message at once then.
- A handle can carry data (`gleam_rt_handle_attach`), released with it:
  once it is closed and every scheduler has switched since, as for its
  descriptor, so a process using the data it got before the close is done
  with it by then. gust's TLS sessions are such data.
- `gleam/native/tcp`: `listen`, `accept`, `connect` (resolving names on the
  pool), `send` (waiting for room as long as it takes), `send_file`,
  `receive` (the bytes that came), `receive_exact`, `shutdown`, `close`,
  `give`, `peer_address`, and `notify_readable` and `notify_acceptable`
  (on `gleam_rt_notify_fd`), with timeouts, and the errors `Closed`,
  `Timeout`, `ConnectionRefused`, `AddressInUse`, `HostNotFound` and
  `Failed(reason)`. Sockets have `TCP_NODELAY` and never raise SIGPIPE.
- `gleam/native/file`: `open` (to read), `info` and `path_info` (size,
  kind, modification time), `read` (at an offset), `close`, `give`,
  `read_file`, `write_file` and `delete`, with the errors `NotFound`,
  `PermissionDenied`, `IsDirectory`, `Closed` and `Failed(reason)`. An open
  file is a handle, closed when its process exits. Regular files cannot be
  waited for (epoll refuses them: they are always "ready", though reading
  them can wait for the disk), so the calls that can block run on the
  pool. On Linux, opens and reads are first tried at once in ways that fail
  instead of waiting: `openat2` with `RESOLVE_CACHED` (Linux 5.12) opens
  only if every directory of the path is in the kernel's caches, and
  `preadv2` with `RWF_NOWAIT` reads only what is in the page cache. They go
  to the pool only for what is not; serving the same small file over and
  over, the pool is never used. Reads on the pool use a `dup` of the
  descriptor, as the process can be killed, and its handle closed, while
  the pool reads.
- `tcp.send_file(socket, file, offset, count)` sends a file's bytes with
  `sendfile(2)` on Linux, from the page cache to the socket without copying
  them (elsewhere, and for files `sendfile` cannot send, with `pread` and
  `send`). `sendfile` has no `MSG_NOSIGNAL`: SIGPIPE is blocked on the
  thread for each call, and a SIGPIPE it raised taken back with
  `sigtimedwait` (it can raise it and still return the bytes it sent
  before). It sends 4 MiB at a time, each asked first with `cachestat(2)`
  (Linux 6.5; it does not wait) whether its pages are all in the page
  cache: if they are, it is sent at once; if not (or it cannot tell), it
  is sent by a thread of the pool, with `dup`s of the descriptors, so that
  the scheduler does not wait for the disk.

Costs: `gleam_native`'s `dev/bench/tcp_echo`, 50 clients each sending 64
bytes to an echo server and waiting for them back 2,000 times over the
loopback interface, takes 1.86 s (most of it the system's TCP); the same
program in Erlang with `gen_tcp` takes 2.4 to 2.8 s, on every core.

### Servers

Two packages build servers on `gleam_native`, as glisten and mist do on
Erlang/OTP:

- `native/gust`, TCP and TLS servers. A server is an actor that owns the
  listening socket and traps exits: it waits for connections with
  `notify_acceptable`, accepts every one waiting, and starts a process for
  each, linked to it, giving it the socket (if the connection's process is
  done with the socket before it is given, giving it fails and the server
  closes it). Its parent exiting stops it, and so its connections. A
  connection's process runs the TLS handshake, then a loop over the bytes
  that come (`notify_readable`, then a `receive` that does not wait) and
  the messages it is sent, selected at once.
- `gust/tls` is OpenSSL (3.0 or newer, the only library outside libc the
  native packages use, linked as "Linking libraries" says). A TLS socket is
  its TCP socket's handle, with the session attached to it, freed with it
  (see "I/O"). OpenSSL reads and writes through a BIO of gust's sending
  with `MSG_NOSIGNAL`, so a peer gone raises no SIGPIPE. When OpenSSL wants
  to read or write, the process waits for the descriptor without holding
  the session's lock, so one process can receive while another sends.
  OpenSSL's error queue is per thread: each call's errors are read before
  the process can wait, so on the same thread.
- `native/gale`, an HTTP/1.1 server with WebSockets, on gust, with
  `gleam_http`'s `Request` and `Response` (which, with `gleam_yielder`,
  build for native unchanged). A connection's process calls the handler
  for each request, one after the other (keep-alive, and pipelining). The
  request head is parsed in C (`gale_ffi.c`); the body is read by the
  handler with `read_body` (`Content-Length` or chunked, with
  `Expect: 100-continue`), which tells the connection's loop where the next
  request starts with a message to itself; a body not read is skipped (or
  the connection closed, when it is long). Responses are bytes, or chunks
  from a `Yielder`, or a file's (`send_file`, like mist's: a range of it,
  with its length as `content-length`; or `serve_file`, which answers a
  request with a file as a static file server does: its `content-type`
  from its extension, `last-modified` and an `etag` of its size and
  modification time, 304 for `if-none-match` and `if-modified-since`, a
  single `range` with 206 or 416, honouring `if-range`), sent with
  `tcp.send_file` over
  HTTP (read and encrypted 64 KiB at a time over HTTPS). Files of 64 KiB or
  less are read and sent with the response's head in one `send` instead:
  a request then costs one `send` instead of a `send`, a `sendfile` and the
  signal mask's calls around it. `websocket` runs a WebSocket in the
  connection's process until it closes; frames are unmasked in C, and the
  handshake's SHA-1 is libcrypto's.

Costs: `gale`'s `dev/bench/hello` answers 390,000 requests a second to
`wrk -t8 -c256` (204,000 with 32 connections) over the loopback interface
of a 32-core machine, which also runs wrk; mist on Erlang/OTP 28, the same
way, answers 252,000 (180,000). Serving files (`dev/bench/files`, with
`serve_file`; with mist's `send_file` for mist): a 1 KiB file 318,000 times
a second (mist 20,500), a 64 KiB one 124,000 times (mist 20,000), and a 1
MiB one about as often as mist, 13,000 times with 64 connections (both
copying about 13 GB a second, from one run to the next within 10%).

### Stack checks

A Gleam function calling a Gleam function or a closure starts by comparing
the stack pointer (`llvm.stacksave`) with the running process's stack
limit (a monotonic atomic load from its block), and calls
`gleam_rt_stack_check` when it is not above it. That function uses the `preserve_all` calling convention, so the
call on the slow path makes the fast path save no registers. LLVM turns
self tail calls into a loop starting at the entry block, so a loop checks at
every iteration. A function calling no Gleam code returns without going
deeper, so it does not check.

The limit is 64 KiB above the end of the stack (`STACK_SLACK`), room for the
C code (the runtime, externals) running below Gleam functions. Where
processes are not supported, the main thread's stack end comes from
`pthread_getattr_np` (Linux) or `pthread_get_stackaddr_np` (macOS), else
`RLIMIT_STACK`. When the stack is
exhausted, `gleam_rt_stack_check` reports `error: stack overflow` and ends
the process like a panic, where the program used to crash with a
segmentation fault. The scheduler preempts through it too ("Processes").

It costs three instructions per call: 10% more instructions for `fib`, 17%
for `float_loop`, 9% for `int_loop`, 8% for `traverse`, and no change in
cycles beyond the noise of `native/bench`.

## Debug info

Every module's bitcode has DWARF debug info (`native::llvm::debug`), and
the link passes `-g` so the runtime and FFI files have it too. gdb and lldb
stop at `file.gleam:line` breakpoints, backtraces show Gleam functions
with their arguments, and `info locals` shows the Gleam variables:

```text
Breakpoint 1, main.add (a=41, b=45) at main.gleam:4
4	  let sum = a + b
#0  main.add (a=41, b=45) at main.gleam:4
#1  0x0000555555556e70 in main.main () at main.gleam:9
```

- A compile unit per module, for its source file (relative to the
  package's root, which is the compilation directory, so debuggers find the
  sources). The `Dwarf Version` module flag is 4, which every target
  supports, as the bitcode is the same for every target; it takes the
  largest version of the linked modules, so with link-time optimisation the
  program gets the version clang uses for the target in the C files' modules
  (5 on Linux).
- A subprogram per function, named after the Gleam function
  (`module.function`, or `module.function$1` for an anonymous function),
  without the suffixes of its compiled variants (`$borrow`, `$unique<mask>`,
  `$boxed`): a debugger shows them all as the Gleam function and breaks on
  all of them. They have no linkage name, which gdb would show instead; the
  symbol table has the symbols.
- Lowering records where each NIR variable is defined
  (`nir::VarInfo::location`, the line and byte column where the expression
  computing it starts; a parameter's is the function's). Passes that add
  variables leave theirs unknown. Code generation gives a `let`'s
  instructions its variable's location, and the code after it keeps it
  until the next known one; a branch's statement does not leak its location
  into the code emitted after it. A panic has its own line.
- Parameters and named locals are described with `#dbg_value` records, as
  `gleam_value` (an unsigned word, so an `Int` shows as its fixnum `2n + 1`
  or a pointer) or `Float` for unboxed Floats. Locals are one variable per
  name and function: a shadowing `let x` updates `x`. A variable per
  definition made LLVM's variable location analysis take two minutes on a
  function with 6000 `let x` (the `very_long_function` test).

Debug info does not change the generated code (the benchmarks' machine code
is the same, but for addresses), but it makes the standard library's test
suite take about 10% longer to link and its executable 70% larger
(2.2 MB). `native::tests::debug_info` checks the DWARF of a program's
objects with `llvm-dwarfdump --verify`, and with gdb, when installed, that
it stops at a Gleam line and shows the backtrace above; the execution tests
compile every case with debug info, so clang would drop invalid debug info
with a warning they fail on.

## Cross-compilation

The bitcode has no target triple, so cross-compiling is linking it for
another target:

```sh
gleam run --triple aarch64-linux-gnu          # implies --target native
gleam export native-executable --triple aarch64-linux-gnu [--sysroot DIR] [--out PATH]
```

- `--triple` (on `gleam run`, `gleam test`, `gleam dev` and
  `gleam export native-executable`) is passed to clang as `--target=` and
  `--sysroot` as `--sysroot=`. clang needs the target's C library headers
  and startup files: a sysroot, the cross toolchain it finds by itself
  (Debian's `gcc-aarch64-linux-gnu`), or a clang wrapper for the target
  (`GLEAM_CLANG=aarch64-unknown-linux-gnu-clang`, as from nixpkgs'
  `pkgsCross`).
- Link-time optimisation uses the lld for the target's object format
  (`ld.lld`, `ld64.lld` for Apple triples, `lld-link` for MSVC ones).
- Executables for a triple go to `_exe/<triple>/<module>`, next to the
  host's `_exe/<module>`; the entry module's bitcode is shared.
- `GLEAM_NATIVE_RUNNER`, a command line, runs executables through it:
  `GLEAM_NATIVE_RUNNER="qemu-aarch64 -L /usr/aarch64-linux-gnu" gleam test
  --triple aarch64-linux-gnu` runs the tests in an emulator.
- `gleam export native-executable` links without running, and copies the
  executable to `--out`, or `build/native-executable/[<triple>/]<module>`.
- Only x86_64 and aarch64 are supported (`gleam` rejects other
  architectures): words hold pointers and object headers are stored as
  little-endian words, so the target must be 64-bit and little-endian
  (`gleam_rt.h` also checks), and Gleam calls rely on `tailcc` tail calls,
  which LLVM 22 does not guarantee elsewhere: RISC-V rejects `tailcc`, and
  LoongArch, PowerPC and MIPS compile tail calls needing more stack
  arguments than the caller has as ordinary calls. wasm is a later phase.

The language suite and the standard library's suite pass on aarch64 Linux
under qemu, with and without link-time optimisation, and CI runs the
language suite that way. Apple and Windows targets are untested.

## Building, running, testing

- `gleam build --target native` writes `build/<mode>/native/<package>/_gleam_artefacts/<module>.bc`
  (`/` in the module name replaced by `@`, like `.erl` files) and copies the
  package's `.c`/`.h` FFI files from `src/`, `test/` and `dev/` next to them,
  keeping their relative paths. The runtime is written once per build, to
  `build/<mode>/native/gleam_rt.c` and `gleam_rt.h`.
- `gleam run --target native [-m module]` and `gleam test --target native`
  also write the entry module `build/dev/native/<root package>/_exe/<module>.entry.bc`
  and link the `.bc` of every module in the build (every package's, found
  from the build's module interfaces, so stale files are ignored), the
  root package's copied `.c` files and its dependencies' from `src/` (a
  path dependency's `test/` files are copied too, but are not part of it),
  and `gleam_rt.c` with
  `clang -O2 -g -Wno-override-module [--target=<triple>] [--sysroot=<dir>] [-flto -fuse-ld=lld] ... -I build/dev/native -o build/dev/native/<root package>/_exe/[<triple>/]<module> -lm -pthread`,
  then run the executable (through `$GLEAM_NATIVE_RUNNER` if set) with the
  program's arguments and exit with its status. clang is `$GLEAM_CLANG`, else `$CLANG`, else the first of `clang`
  and `clang-22` on `PATH` reporting LLVM 22 or newer.
- Libraries a package's C files use are linked as "Linking libraries"
  says.
- Link-time optimisation (`-flto -fuse-ld=lld`) is used when the lld clang
  would run (`clang -print-prog-name=ld.lld`; `ld64.lld` on macOS,
  `lld-link` on Windows) reports LLVM 22 or newer, as it must read the
  bitcode. Every module is compiled on its own, so without it nothing is
  inlined across modules or from the runtime into Gleam code. With it the
  whole program is optimised at once, and only the code reachable from the
  entry module is compiled, which halves the time to link a benchmark
  (about 4 s instead of 9 s, most of it the standard library) and adds a
  few seconds to the standard library's test suite, which reaches
  everything. `GLEAM_NATIVE_LTO=0` links without it, and
  `GLEAM_NATIVE_LTO=1` makes a missing lld an error (CI sets it).
- The entry module also defines `gleam_rt_tests`, an array of `{ module,
  function, run }` naming the public functions without arguments of the root
  package's test modules (those under `test/`, found by path because the
  build cache does not keep a module's origin). `run` is a C wrapper of the
  function. Erlang and JavaScript test runners find tests by reflection; on
  native, gleeunit's runner reads this table instead (see `native/README.md`).

### Linking libraries

A package whose C files use a library says so in its `gleam.toml`:

```toml
[native]
pkg-config = ["openssl"]       # compiled and linked with pkg-config's flags
libraries = ["ssl", "crypto"]  # else linked with -lssl -lcrypto
```

Building writes each package's `[native]` section to its
`_gleam_artefacts/native.toml` (as a dependency's `gleam.toml` is not at
hand when linking). Linking a program runs `pkg-config --cflags` and
`--libs` with each package's `pkg-config` packages (`$PKG_CONFIG` if set,
for a cross pkg-config), and links its `libraries` instead if that fails
(as when pkg-config is not installed). The compiling flags apply to every C
file (all are compiled by one clang), the linking ones go after the files.
For the host, the executable also looks for libraries in pkg-config's
library directories when it runs (`-Wl,-rpath`), as they may not be the
system's (Nix's or Homebrew's).

## The standard library

`native/gleam_stdlib` is a fork of `gleam_stdlib` with a native external
for every function that has no Gleam implementation, written in C in its
`src/gleam_stdlib*.c`, plus `@target(native)` variants where the stdlib has
target-specific code. Its whole test suite runs natively with
`gleam test --target native`, through its vendored gleeunit (whose `main`
has a native external running each test of `gleam_rt_tests` with
`gleam_rt_run_in_process`). Packages use it as a path dependency
(`native/README.md`).

`native/gleam_native` is the native target's own package (its `target` is
native): `gleam/native/process` (see "Processes"), with externals in
`src/gleam_native_ffi.c`, `gleam/native/tcp` (see "I/O"), and actors and
supervisors (see "Actors and supervisors"). Its tests cover what
`gleam_erlang`'s process tests do, plus preemption, copying, exits through
links and stack overflows, and the actors' and supervisors' starting,
restarting and stopping, a supervised TCP server among them.

### Ints, Floats and bit arrays

`native/gleam_stdlib` implements `gleam/int`, `gleam/float` and
`gleam/bit_array` in `gleam_stdlib_number.c` and `gleam_stdlib_bit_array.c`,
with the Erlang target's semantics; the Int algorithms are in the runtime
(`gleam_rt_int.c`, declared under "Ints: bitwise operations, bases and
Floats" in `gleam_rt.h`) for generated code to use too:

- `gleam_rt_int_and`, `_or`, `_xor`, `_not`: Erlang's `band`, `bor`, `bxor`,
  `bnot`, on the infinitely sign extended two's complement (fixnums are
  handled on the words). `gleam_rt_int_shift_left`/`_right` take an
  `int64_t`; a shift right rounds towards negative infinity, and a negative
  shift shifts the other way.
- `gleam_rt_int_to_base_string` (uppercase digits, like
  `integer_to_binary/2`; linear for powers of two, else repeated division by
  the largest power of the base in a limb) and
  `gleam_rt_int_from_base_string` (either case, an optional sign).
- `gleam_rt_int_to_double` is Erlang's `float/1`, including its rounding:
  Horner's rule on the 64-bit limbs, which is not always the nearest double
  above 2^64 (`float((2^53 + 1) * 2^64 + 1)` is 1.661534994731145e35, one
  unit in the last place below the nearest). `gleam_rt_int_from_double` is
  `trunc/1`, exact for any finite Float.
- `gleam_rt_float_to_string` is the `string.inspect` printing (`float_to_binary(X, [short])`).

`float.parse` accepts what `binary_to_float` accepts: a sign, digits, `.`
(or `,`, as Erlang does), digits, and an optional exponent; the text ends at
its first NUL byte (Erlang reads it as a C string); values beyond the finite
doubles are errors, tiny ones underflow. `float.random` uses xoshiro256**
seeded from `/dev/urandom`.

`bit_array.slice` takes constant time (`gleam_rt_bits_slice`), and
`bit_array.from_string` too: a string over 64 bytes becomes a slice object
whose owner is the `STRING` (whose bytes are laid out like a flat bit
array's), so the owner of a slice is a `BITS` or a `STRING` object.
`bit_array.to_string` copies the bytes, unless they are a whole string from
`from_string`.

Differences from Erlang, where Erlang raises an exception:

- `int.to_float` (and `float.to_precision`) of an Int beyond the finite
  doubles panics (Erlang: `badarg`).
- `int.bitwise_shift_left` of a non-zero Int by more than 2^32 bits panics
  ("system limit"); Erlang's limit is lower (Ints of 4194240 bits).
- `float.power` and `float.exponential` overflow to `Infinity`, like native
  Float arithmetic (Erlang: `badarith`); `float.truncate`, `round`, and
  `to_precision` of an infinite Float panic.

### Strings

`native/gleam_stdlib` implements `gleam/string`, `gleam/string_tree`,
`gleam/uri`'s helpers and `gleam/io` in `src/gleam_stdlib_string.c` and
`src/gleam_stdlib.c`, following the Erlang target (OTP's `string` module on
binaries, `uri_string:dissect_query`, gleam_stdlib.erl). Code units are bytes.

- Unicode (`src/gleam_stdlib_unicode.c`): grapheme clusters and case mapping
  follow OTP 28's `unicode_util` (Unicode 16.0.0), with tables generated by
  `tools/gen_unicode_tables.py` into `src/gleam_stdlib_unicode_tables.h`.
  Like OTP, rule GB9c (Indic conjuncts) takes its consonants and linkers from
  Indic_Syllabic_Category Consonant and Virama in every script, rather than
  from UAX #29's Indic_Conjunct_Break, and lets any extending character
  come between linker and consonant. Case mapping is per code point with the
  unconditional SpecialCasing mappings (`"ß"` uppercases to `"SS"`, no final
  sigma). Both were checked against `erl` for every code point and millions
  of random sequences.
- A pattern matches (`split`, `crop`, `contains`, `replace`) where its bytes
  occur and its last code point is a whole grapheme cluster there, like
  `string:find`/`split`: `"e"` is not found in `"e\u{301}"`, nor `"\r"` in
  `"\r\n"`, but `"\n"` is.
- A `StringTree` is a `String` or a list of `StringTree`s, like Erlang's
  iodata: `from_string`, `from_strings` and `concat` are the identity and
  `append` is O(1); `to_string` walks the tree with an explicit stack.
  `split` keeps the parts of several strings as a list of the parts, as
  Erlang does, so `==` on its results behaves as on Erlang in the usual
  cases; `is_equal` and `is_empty` compare contents (native externals).

Differences from Erlang: `string_tree.split` on a tree of several strings
finds what `string.split` finds in its content (OTP's iodata path skips a
whole grapheme cluster after a failed candidate, so it can miss matches of
patterns starting inside a cluster); `uri.parse_query` returns `Error(Nil)`
for an unterminated or invalid `&#N;` reference, where Erlang raises.
Functions returning the rest of a string (`pop_grapheme`, the URI parser's
`pop_codeunit`) copy it, as there are no string slices yet, so `uri.parse`
is quadratic in the length of the URI; `to_graphemes` is a native external
to stay linear.

### Dicts

`gleam/dict.Dict` is built into the runtime, like maps are on the BEAM
(`runtime/gleam_rt_dict.c`, API in `gleam_rt.h`). A dict is a persistent
CHAMP trie (a compressed hash array mapped prefix tree) whose nodes are
`DICT` objects:

```text
offset 0   header: tag 0 (bitmap node) or 1 (collision node);
           count = the number of value words of a bitmap node, 0 otherwise
offset 8   uint64_t size: the number of entries under the node
offset 16  uint32_t datamap, uint32_t nodemap (bitmap nodes)
offset 24  the value words: the entries (key, value) in the order of their
           datamap bits, then the child nodes in the order of their nodemap
           bits; a collision node holds `size` entries
```

A bitmap node at depth d places a key by bits 5d to 5d + 4 of its 64-bit
hash: as an entry when no other key under the node has those bits, else in
a child node. The 13 levels use all 64 bits, so keys with equal hashes end
up together in a collision node at depth 13. A node other than the root has
at least two entries (deleting moves a last entry up into the parent), so
the trie of a set of keys does not depend on the insertion order. Children
are counted references in value words: freeing walks them like fields, and
an update copies the nodes on the path to the entry it changes and shares
the rest with the old version. The dict is its root node; the empty dict is
a static node. C externals borrow their arguments, so they cannot know a
dict is unshared: every update copies its path, and the standard library's
"transient" dicts are ordinary dicts.

Keys are compared with `gleam_rt_eq` and hashed with `gleam_rt_hash`, which
agrees with it: Ints are canonical, a Float hashes its bits (`0.0` and
`-0.0` are different keys, as on Erlang), a bit array hashes its bits whatever its representation, and a
dict hashes the sum of its entries' hashes. Two dicts are equal when they
have the same size and every key of one has an equal value in the other.

A dict of at most 32 entries iterates (`fold`, `to_list`, `keys`, `values`,
decoding) in key order, like an Erlang map of at most 32 keys, whose
entries are sorted; a larger one iterates in the order of its trie, which
only depends on its keys. The order is `gleam_rt_compare`, a total order
of values that follows Erlang's term order for values of the same type:
Ints and Floats numerically, Strings and bit arrays bytewise, tuples and
records by size then fields, lists element-wise. It differs where the
representation does: constructors without fields are ordered by tag
(Erlang orders atoms by name, but `False` is before `True` either way), and
dicts by size then hash.

### Dynamic

A `Dynamic` is a value's word, so `gleam/dynamic` and `gleam/dynamic/decode`
(`gleam_stdlib_dynamic.c`) tell types apart by representation only, as
closely to the Erlang target as that allows:

- `dynamic.nil()`, `dynamic.bool(False)` and `dynamic.bool(True)` are
  static objects of their own, "Dynamic atoms" (`FIELDS` objects without
  fields, which no Gleam value is, told apart by tag), printing as `Nil`,
  `False` and `True`. `classify` says `"Nil"` and `"Bool"` for them, and
  `dynamic.nil()` is the only value `decode.optional` treats as absent, so
  `0`, `False` and `[]` are not taken for `nil`.
- An immediate is an `Int`: `classify` says `"Int"`, and `decode.int`
  accepts it. `True` is the word of `1` and `False`, `Nil` and `[]` that of
  `0`. `decode.bool` accepts the Dynamic atoms and also the words of `0` and
  `1`, since a record coerced to `Dynamic` holds Bools as words, so
  `dynamic.int(1)` decodes as `True` (Erlang: an error); `decode.list`
  accepts `0` as `[]`.
- A `FIELDS` object of tag 1 with two fields is a list cell; any other is a
  tuple (`"Array"`), and so is a `RAW_FIELDS` object (whose raw fields
  decode as new `FLOAT`s): `dynamic.array` builds one (at most 255
  elements; an empty one is `#()`, the word of `0`), and `decode.at([i], ..)`
  indexes its fields. A record is a tuple of its fields, where on Erlang it
  is a tuple starting with the constructor's atom, so indexes differ by
  one.
- Strings and byte-aligned bit arrays are both binaries on Erlang:
  `decode.string` accepts a bit array holding UTF-8 (copying it into a
  `String`), `decode.bit_array` accepts a `String` (copying its bytes), and
  `classify` says `"String"` for a byte-aligned bit array.

## Tests

`cargo test -p gleam-core native::` runs:

- `native/tests/{lower,rc,validate,interp,llvm}.rs`: snapshot and unit tests of
  each stage; `llvm.rs` links hand-written NIR with the runtime, and runs
  the allocator stress test `runtime_stress.c` (see [Allocation](#allocation)),
  which also copies values between heaps.
- `native/tests/exec.rs`: whole programs. Each directory of
  `native/tests/exec/cases/` is a program (`main.gleam` and any other
  modules, which can `import exec_io` to print) with its expected stdout,
  `expected.txt`, generated from the Erlang target by
  `native/tests/exec/regenerate.sh`. A program that panics has a hand-written
  `panic.txt` with the lines its stderr must contain; a program whose
  behaviour legitimately differs on Erlang has an `erlang_differs.txt`
  saying why and a hand-written `expected.txt`. Every
  program is lowered against fresh and cache-decoded module interfaces (the
  NIR must be the same), runs in the NIR interpreter (no leaks, no use after
  free), and, with clang 22, is linked with the runtime and
  `exec/support/exec_ffi.c` at `-O0` and `-O2` (with debug info and `-g`)
  and run with `GLEAM_RT_CHECK_LEAKS=1`.
- `debug_info.rs`: the DWARF of a program, with `llvm-dwarfdump` and gdb
  (see "Debug info").

Tests needing clang 22 print `skipped:` without it, unless
`GLEAM_NATIVE_REQUIRE_TOOLS=1`. `.github/workflows/native.yaml` runs them with
clang 22, runs `test/project_native`, the language suite, the standard
library's and `gleam_native`'s suites, and checks that `regenerate.sh`
leaves the expected output unchanged.

## Phases

1. Slice: `Int`, `Float`, `String`, `Bool`, `Nil`, custom types, tuples,
   lists, records (access, update), closures, pipes, `use`, `case` with
   guards, `let assert`, `assert`, `panic`, `todo`, constants, externals to C,
   reference counting, `gleam run`/`gleam test` on `--target native`.
2. `BitArray`s and bit array patterns (done), string prefix patterns (done),
   `echo` and `string.inspect` (type descriptors, done), the `test/language`
   suite on native, a `gleam_stdlib` with native externals.
3. Performance (done): Perceus reuse, borrow inference, unboxed `Float`s
   and `Float` record fields, a size-class allocator, arbitrary precision
   `Int`s whose fixnums are their unboxed form (see "Ints" for why there is
   no raw `Int` representation), link-time optimisation. `native/bench`
   measures them.
4. DWARF debug info (done, see "Debug info"), cross-compilation (done, see
   "Cross-compilation"), wasm.
5. Processes, BEAM-style (see "Processes"): per-process heaps, stack checks
   and preemption, `gleam_native`'s processes, an I/O event loop and TCP
   (done, see "I/O"), actors and supervisors (done, see "Actors and
   supervisors"), a scheduler per core (done, see "Schedulers").
6. Servers (see "Servers"): TCP and TLS servers (`gust`), an HTTP/1.1
   server with WebSockets (`gale`), and linking libraries (done, see
   "Linking libraries"), files (done, see "I/O"; served with `sendfile`).
   Next: idle connection timeouts, HTTP/2.
