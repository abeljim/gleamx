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
  uint16_t tag;     // constructor tag (FIELDS), 0 otherwise
  uint8_t kind;     // GLEAM_KIND_*
  uint8_t count;    // number of value fields (FIELDS, CLOSURE), 0 otherwise
} gleam_header;
```

| kind | layout after the header |
| --- | --- |
| `FIELDS` = 0 | `count` value words |
| `CLOSURE` = 1 | code pointer, then `count` captured value words |
| `FLOAT` = 2 | `double` |
| `STRING` = 3 | `uint64_t byte_length`, the bytes, a NUL byte (not counted) |
| `BITS` = 4 | `uint64_t bit_length`, the bytes |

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

Borrowing operations (`Prim`, `CallExternal`, `Field`, `Inspect`, `Switch`,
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
fit its descriptor, the value is printed from its word alone: an immediate as
an Int, a `FIELDS` object as a list if it is a chain of list cells, else as a
tuple when its tag is 0, else `//native(#tag(fields))`; a closure as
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

`echo value as message` writes `\x1b[90m<path>:<line>\x1b[39m <message>\n<value>\n`
to stderr, where `<path>` is the module's source file relative to its
package root, like on Erlang (the location is grey; without a message there
is no space after it). Lowering builds the header as a `String` and calls the
primitive `echo(header, inspected)`, which flushes stdout first so the output
interleaves as written. The value of `echo x` is `x`; `x |> echo` echoes the
previous step of the pipeline.

Differences from Erlang: values whose type is not known print from their word
(see above), where Erlang prints them in full; Ints are fixnums; Floats can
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
2. `BitArray`s and bit array patterns, string prefix patterns (done), `echo`
   and `string.inspect` (type descriptors, done), the `test/language` suite
   on native, a `gleam_stdlib` with native externals.
3. Performance: Perceus reuse, borrow inference, unboxed Int/Float, inlining,
   bignum promotion.
4. DWARF debug info, cross-compilation (target triples), wasm.
