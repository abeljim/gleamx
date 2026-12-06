/* The Gleam native runtime. See docs/native-backend.md.
 *
 * This header is for the runtime itself and for authors of C externals
 * (`@external(native, "./file.c", "symbol")`).
 *
 * Ownership: a C external *borrows* its arguments (it must not drop them, and
 * must `gleam_dup` one it stores or returns) and returns an *owned* value.
 * The helpers below say whether they take their arguments owned (moved into
 * the result) or borrowed, and whether their result is owned or borrowed.
 *
 * Every Gleam value is one 64-bit word, `gleam_value`. A word with its low
 * bit set is an immediate: an `Int` in the fixnum range (`(n << 1) | 1`, n in
 * [-2^62, 2^62)), or a constructor without fields (`(tag << 1) | 1`: `Nil`,
 * `False` = 0, `True` = 1, `[]`). Any other word points to a heap object
 * that starts with a `gleam_header`. `Int`s are arbitrary precision: one
 * outside the fixnum range is a BIGINT object (see "Ints" below).
 */
#ifndef GLEAM_RT_H
#define GLEAM_RT_H

/* Words hold pointers and object headers are stored as little-endian
 * words (see "Cross-compilation" in the design document). */
#if !defined(__SIZEOF_POINTER__) || __SIZEOF_POINTER__ != 8
#error "the Gleam native target needs a 64-bit platform"
#endif
#if !defined(__BYTE_ORDER__) || __BYTE_ORDER__ != __ORDER_LITTLE_ENDIAN__
#error "the Gleam native target needs a little-endian platform"
#endif

#include <stddef.h>
#include <stdint.h>
#include <string.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef uint64_t gleam_value;

#if defined(__cplusplus)
#define GLEAM_NORETURN [[noreturn]]
#else
#define GLEAM_NORETURN _Noreturn
#endif

typedef struct {
  uint32_t rc;   /* reference count; 0 = immortal (static data) */
  uint16_t tag;  /* constructor tag (FIELDS, RAW_FIELDS), bit offset (BITS), 0 otherwise */
  uint8_t kind;  /* GLEAM_KIND_* */
  uint8_t count; /* number of fields (FIELDS, RAW_FIELDS, CLOSURE, BITS), 0 otherwise */
} gleam_header;

enum {
  GLEAM_KIND_FIELDS = 0,  /* count value words */
  GLEAM_KIND_CLOSURE = 1, /* code pointer, then count captured words */
  GLEAM_KIND_FLOAT = 2,   /* double */
  GLEAM_KIND_STRING = 3,  /* uint64_t byte length, bytes, NUL */
  GLEAM_KIND_BITS = 4,    /* bit length, data pointer, bytes or owner (below) */
  GLEAM_KIND_INT = 5,     /* an Int outside the fixnum range (below) */
  GLEAM_KIND_DICT = 6,    /* a node of a Dict's trie (see "Dicts" below) */
  GLEAM_KIND_RAW_FIELDS = 7, /* count fields, some raw doubles, then their mask (below) */
  GLEAM_KIND_ID = 8          /* a pid or reference (see "Processes" below) */
};

/* The most fields an object can have. */
#define GLEAM_MAX_FIELDS 255

/* Immediates. */
#define GLEAM_NIL ((gleam_value)1)
#define GLEAM_FALSE ((gleam_value)1)
#define GLEAM_TRUE ((gleam_value)3)
#define GLEAM_EMPTY_LIST ((gleam_value)1)

/* Panic kinds, the first argument of `gleam_rt_panic`. */
enum {
  GLEAM_PANIC_PANIC = 0,
  GLEAM_PANIC_TODO = 1,
  GLEAM_PANIC_LET_ASSERT = 2,
  GLEAM_PANIC_ASSERT = 3
};

/* --- The runtime's functions (gleam_rt.c) ------------------------------ */

/* Allocates `size` bytes (8-aligned, `size` at least 8) for an object. The
 * caller writes the header (with rc 1) and the contents. Never returns NULL:
 * running out of memory exits. Freeing finds an object's size from its
 * header and length fields, so `size` must be exactly the size they imply
 * (the helpers below, such as `gleam_string_new` and `gleam_bits_alloc`,
 * take care of it): 8 + 8 * count for FIELDS, 16 + 8 * count for CLOSURE
 * and RAW_FIELDS, 16 for FLOAT, 16 + length + 1 for STRING, 24 + ceil(bits
 * / 8) for BITS holding its bytes and 32 for a slice, 16 + 8 * limbs for
 * INT, 16 for ID. */
void *gleam_rt_alloc(size_t size);

/* Frees the object `value` points to, whose reference count is 1 (the last
 * reference is being dropped), and drops its fields, iteratively. */
void gleam_rt_free(gleam_value value);

/* Drops any value (immediates and static objects are left alone). */
void gleam_rt_drop(gleam_value value);

/* Perceus reuse: consumes `object`, a FIELDS or RAW_FIELDS object, and
 * returns a reuse token. When `object` is unique, its fields are dropped and
 * set to `Nil` (raw fields are left as they are), and the token is `object`
 * (its memory, to be reused or freed); otherwise a reference is dropped and
 * the token is `Nil`. The fields whose bits are set in `kept` are not
 * dropped: the caller read them and takes over their references (and dups
 * them itself when the token is `Nil`). */
gleam_value gleam_rt_reset(gleam_value object, uint64_t kept);

/* `gleam_rt_reset` of an object the compiler knows to be unique (its count
 * is 1): the token is always `object`. */
gleam_value gleam_rt_reset_unique(gleam_value object, uint64_t kept);

/* Structural equality (borrowed arguments). Returns a Gleam Bool. */
gleam_value gleam_rt_eq(gleam_value a, gleam_value b);

/* String equality (borrowed arguments). Returns a Gleam Bool. */
gleam_value gleam_rt_string_eq(gleam_value a, gleam_value b);

/* A new string, `a` followed by `b` (borrowed arguments, owned result). */
gleam_value gleam_rt_string_concat(gleam_value a, gleam_value b);

/* Prints a Gleam error to stderr and exits with status 1. `kind` is a
 * GLEAM_PANIC_* value; `module` and `function` are UTF-8 with lengths;
 * `message` is a Gleam String (borrowed) or 0 for the default message. */
GLEAM_NORETURN void gleam_rt_panic(uint32_t kind, const char *module,
                              size_t module_length, const char *function,
                              size_t function_length, uint32_t line,
                              gleam_value message);

/* Whether string `a` starts with string `prefix` (borrowed arguments).
 * Returns a Gleam Bool. */
gleam_value gleam_rt_string_starts_with(gleam_value a, gleam_value prefix);

/* A new string: `a` without its first `gleam_string_length(prefix)` bytes
 * (borrowed arguments, owned result). `a` must start with `prefix`. */
gleam_value gleam_rt_string_drop_prefix(gleam_value a, gleam_value prefix);

/* `echo`: flushes stdout, then writes `header`, a newline, `text` and a
 * newline to stderr (borrowed strings). Returns Nil. */
gleam_value gleam_rt_echo(gleam_value header, gleam_value text);

/* Ints (gleam_rt_int.c). Arguments are borrowed, results owned; an Int
 * result is a fixnum whenever it is in the fixnum range. The arithmetic has
 * Erlang's semantics: `div` and `rem` truncate, and dividing by zero gives
 * 0, like Gleam's `/` and `%`. */
gleam_value gleam_rt_int_add(gleam_value a, gleam_value b);
gleam_value gleam_rt_int_sub(gleam_value a, gleam_value b);
gleam_value gleam_rt_int_mul(gleam_value a, gleam_value b);
gleam_value gleam_rt_int_div(gleam_value a, gleam_value b);
gleam_value gleam_rt_int_rem(gleam_value a, gleam_value b);
gleam_value gleam_rt_int_negate(gleam_value a);
/* -1, 0 or 1 as `a` is less than, equal to or greater than `b`. */
int64_t gleam_rt_int_compare(gleam_value a, gleam_value b);
/* The Int `n`, for any `n` (`gleam_int` calls it outside the fixnum
 * range). */
gleam_value gleam_rt_int_from_i64(int64_t n);
gleam_value gleam_rt_int_from_u64(uint64_t n);
/* The low 64 bits of the two's complement of an Int, as an `int64_t`;
 * `*fits` (unless NULL) says whether that is its exact value. */
int64_t gleam_rt_int_to_i64(gleam_value value, int *fits);
/* The low 64 bits of the two's complement of an Int. */
uint64_t gleam_rt_int_low64(gleam_value value);
/* A bit array segment size: the Int's value, -1 for a negative BIGINT (a
 * negative size counts as 0), and a panic for a positive BIGINT. */
int64_t gleam_rt_int_size(gleam_value value);
/* The decimal digits of an Int, with a `-` if negative: an owned String. */
gleam_value gleam_rt_int_to_string(gleam_value value);
/* The Int written in decimal in `length` bytes of `text` (an optional `-`
 * or `+`, then at least one digit), or 0 (not a valid word) when it is not
 * one. */
gleam_value gleam_rt_int_from_string(const char *text, size_t length);

/* Ints: bitwise operations, bases and Floats (gleam_rt_int.c), with
 * Erlang's semantics. Arguments are borrowed, results owned. */
/* `band`, `bor`, `bxor` and `bnot`: on the two's complement, infinitely
 * sign extended (so negative Ints have infinitely many 1 bits). */
gleam_value gleam_rt_int_and(gleam_value a, gleam_value b);
gleam_value gleam_rt_int_or(gleam_value a, gleam_value b);
gleam_value gleam_rt_int_xor(gleam_value a, gleam_value b);
gleam_value gleam_rt_int_not(gleam_value a);
/* `bsl` and `bsr`: a * 2^shift, and floor(a / 2^shift) (rounding towards
 * negative infinity); a negative shift shifts the other way. Shifting a
 * non-zero Int left by more than 2^32 bits panics (a system limit). */
gleam_value gleam_rt_int_shift_left(gleam_value a, int64_t shift);
gleam_value gleam_rt_int_shift_right(gleam_value a, int64_t shift);
/* `integer_to_binary(N, Base)` for a base from 2 to 36: uppercase digits,
 * with a `-` if negative (an owned String). */
gleam_value gleam_rt_int_to_base_string(gleam_value value, unsigned base);
/* `binary_to_integer(Text, Base)`: the Int written in base `base` (2 to 36)
 * in `length` bytes of `text` (an optional `-` or `+`, then at least one
 * digit, letters in either case), or 0 (not a valid word) when it is not
 * one. */
gleam_value gleam_rt_int_from_base_string(const char *text, size_t length, unsigned base);
/* `float/1`: stores the Int as a double in `*result` and returns 1, or
 * returns 0 when it is beyond the finite doubles (Erlang raises `badarg`).
 * Rounds like Erlang, which is not always to the nearest double for Ints
 * above 2^64. */
int gleam_rt_int_to_double(gleam_value value, double *result);
/* `trunc/1`: the Int of `x` truncated towards zero, exactly. Panics when
 * `x` is infinite or NaN. */
gleam_value gleam_rt_int_from_double(double x);

/* `x` like Erlang's `float_to_binary(X, [short])`, as `string.inspect`
 * prints it (an owned String; see "Output format" in
 * docs/native-backend.md). */
gleam_value gleam_rt_float_to_string(double x);

/* --- Type descriptors and inspection ----------------------------------- */

/* A type descriptor says how to print a value of a type: the compiler emits
 * one, as static data, for the static type at each `echo` and
 * `string.inspect`. See "Type descriptors" in docs/native-backend.md. */
enum {
  GLEAM_TYPE_UNKNOWN = 0, /* a type variable: printed from the word alone */
  GLEAM_TYPE_INT = 1,
  GLEAM_TYPE_FLOAT = 2,
  GLEAM_TYPE_STRING = 3,
  GLEAM_TYPE_BIT_ARRAY = 4,
  GLEAM_TYPE_UTF_CODEPOINT = 5,
  GLEAM_TYPE_BOOL = 6,
  GLEAM_TYPE_NIL = 7,
  GLEAM_TYPE_LIST = 8,    /* args[0]: the elements */
  GLEAM_TYPE_RESULT = 9,  /* args[0], args[1]: Ok and Error */
  GLEAM_TYPE_TUPLE = 10,  /* count elements, args */
  GLEAM_TYPE_FN = 11,     /* count: the arity */
  GLEAM_TYPE_CUSTOM = 12, /* custom, applied to count args */
  GLEAM_TYPE_PARAM = 13,  /* count: the index of a parameter of the custom
                             type whose constructor field this describes */
  GLEAM_TYPE_DICT = 14    /* gleam/dict.Dict: args[0], args[1]: keys and values */
};

typedef struct gleam_type_desc gleam_type_desc;
typedef struct gleam_custom_type_desc gleam_custom_type_desc;

struct gleam_type_desc {
  uint64_t kind; /* GLEAM_TYPE_* */
  uint64_t count;
  const gleam_custom_type_desc *custom; /* GLEAM_TYPE_CUSTOM, else NULL */
  const gleam_type_desc *const *args;   /* count (LIST: 1, RESULT, DICT: 2) or NULL */
};

typedef struct {
  const char *name; /* UTF-8, NUL-terminated */
  uint64_t field_count;
  const gleam_type_desc *const *fields; /* may use GLEAM_TYPE_PARAM */
} gleam_constructor_desc;

/* The constructors of a custom type, `"<module>.<Type>$type"`, emitted by
 * the module defining the type. */
struct gleam_custom_type_desc {
  const char *name; /* "<module>.<Type>" */
  uint64_t parameter_count;
  uint64_t constructor_count;                /* 0 for an external type */
  const gleam_constructor_desc *constructors; /* indexed by tag */
};

/* `value` (borrowed) in Gleam syntax, like `string.inspect` and `echo` on
 * the Erlang target: an owned String. `type` describes the value's type;
 * NULL is GLEAM_TYPE_UNKNOWN. */
gleam_value gleam_rt_inspect(gleam_value value, const gleam_type_desc *type);

/* The running process: its control block is at the lowest address of the
 * region its stack is in, which is aligned to its size, so code finds it
 * from the stack pointer as
 *
 *   (sp & gleam_rt_process_mask) | gleam_rt_process_base
 *
 * (base 0; where processes are not supported, mask 0 and base the main
 * process's block). Both are set before any Gleam code runs and never
 * change. A process keeps its stack when it moves to another scheduler's
 * thread, so this stays right where a thread-local variable would not.
 * Generated code uses these fields of the block (see "Processes" in
 * docs/native-backend.md):
 *
 *   offset 0     uintptr_t stack limit (see gleam_rt_stack_check)
 *   offset 16    the size classes' `recent` caches of the process's heap,
 *                16 bytes per class (see `gleam_rt_size_class` in
 *                gleam_rt.c)
 *   offset 544   int64_t objects allocated and not yet freed */
extern uintptr_t gleam_rt_process_mask;
extern uintptr_t gleam_rt_process_base;
#define GLEAM_RT_PROCESS_STACK_LIMIT 0
#define GLEAM_RT_PROCESS_SIZE_CLASSES 16
#define GLEAM_RT_PROCESS_LIVE_OBJECTS 544

/* The stack check of Gleam functions (see "Stack checks" in
 * docs/native-backend.md): a function making calls calls
 * gleam_rt_stack_check on entry when the stack pointer is not above the
 * running process's stack limit. It preserves all registers. */
#define GLEAM_RT_PRESERVE_ALL __attribute__((preserve_all))
GLEAM_RT_PRESERVE_ALL void gleam_rt_stack_check(void);

/* Runs `run` (such as an entry of `gleam_rt_tests`), catching a panic in
 * it. Returns 1 and stores its owned result in `*result` if it returns, or
 * returns 0 if it panics, after the panic is reported on stderr as usual.
 * Objects a caught panic abandons are leaked, so leak checking
 * (GLEAM_RT_CHECK_LEAKS) is off after one. */
int gleam_rt_catch_panic(gleam_value (*run)(void), gleam_value *result);

/* --- Defined in the entry module ---------------------------------------- */

/* `gleam_rt_call<n>(closure, arg1, ..., argn)` calls a Gleam function value
 * with n arguments (closure code uses LLVM's `tailcc`, which C cannot call
 * directly). It takes the closure and the arguments owned and returns an
 * owned result: to call a closure an external borrowed, `gleam_dup` it. */
gleam_value gleam_rt_call0(gleam_value closure);
gleam_value gleam_rt_call1(gleam_value closure, gleam_value a);
gleam_value gleam_rt_call2(gleam_value closure, gleam_value a, gleam_value b);
gleam_value gleam_rt_call3(gleam_value closure, gleam_value a, gleam_value b, gleam_value c);
gleam_value gleam_rt_call4(gleam_value closure, gleam_value a, gleam_value b, gleam_value c,
                           gleam_value d);
gleam_value gleam_rt_call5(gleam_value closure, gleam_value a, gleam_value b, gleam_value c,
                           gleam_value d, gleam_value e);
gleam_value gleam_rt_call6(gleam_value closure, gleam_value a, gleam_value b, gleam_value c,
                           gleam_value d, gleam_value e, gleam_value f);
gleam_value gleam_rt_call7(gleam_value closure, gleam_value a, gleam_value b, gleam_value c,
                           gleam_value d, gleam_value e, gleam_value f, gleam_value g);
gleam_value gleam_rt_call8(gleam_value closure, gleam_value a, gleam_value b, gleam_value c,
                           gleam_value d, gleam_value e, gleam_value f, gleam_value g,
                           gleam_value h);

/* A function for test runners: the public functions without arguments of the
 * root package's test modules. `module` is the module's name (`a/b`),
 * `function` the function's, and `run` calls it. The array ends with an entry
 * whose fields are NULL. */
typedef struct {
  const char *module;
  const char *function;
  gleam_value (*run)(void);
} gleam_rt_test;

extern const gleam_rt_test gleam_rt_tests[];

int gleam_rt_argc(void);
char **gleam_rt_argv(void);

/* Defined by the entry module: runs the Gleam `main` function. */
void gleam_main(void);

/* --- Inline helpers ---------------------------------------------------- */

/* Whether `value` is an immediate (not a pointer). */
static inline int gleam_is_immediate(gleam_value value) { return (int)(value & 1); }

/* The header of the object `value` points to. */
static inline gleam_header *gleam_header_of(gleam_value value) {
  return (gleam_header *)(uintptr_t)value;
}

/* The word of an object pointer. */
static inline gleam_value gleam_from_pointer(const void *pointer) {
  return (gleam_value)(uintptr_t)pointer;
}

/* Adds a reference to `value` (borrowed in, owned out). */
static inline gleam_value gleam_dup(gleam_value value) {
  if (!gleam_is_immediate(value)) {
    gleam_header *header = gleam_header_of(value);
    if (header->rc != 0) {
      header->rc++;
    }
  }
  return value;
}

/* Drops a reference to `value` (owned), freeing it at zero. */
static inline void gleam_drop(gleam_value value) {
  if (!gleam_is_immediate(value)) {
    gleam_header *header = gleam_header_of(value);
    if (header->rc == 1) {
      gleam_rt_free(value);
    } else if (header->rc != 0) {
      header->rc--;
    }
  }
}

/* Allocates an object with rc 1 and `extra` bytes after the header. */
static inline gleam_header *gleam_object_alloc(uint8_t kind, uint16_t tag,
                                               uint8_t count, size_t extra) {
  gleam_header *header = (gleam_header *)gleam_rt_alloc(sizeof(gleam_header) + extra);
  header->rc = 1;
  header->tag = tag;
  header->kind = kind;
  header->count = count;
  return header;
}

/* Ints.
 *
 * An Int in [GLEAM_FIXNUM_MIN, GLEAM_FIXNUM_MAX] is always the fixnum
 * `(n << 1) | 1`; any other Int is a BIGINT object (GLEAM_KIND_INT):
 *
 *   offset 0   header: tag = 1 when negative, else 0; count = 0
 *   offset 8   uint64_t limb count n (at least 1)
 *   offset 16  n uint64_t limbs of the magnitude, least significant first,
 *              the last one non-zero
 *
 * So two Ints are equal exactly when their words are equal, or both are
 * BIGINTs with the same sign and limbs. Build Ints with `gleam_int`,
 * `gleam_rt_int_from_u64` or `gleam_rt_int_from_string`, never by writing a
 * fixnum outside the range or a BIGINT inside it. */
#define GLEAM_FIXNUM_MIN (-((int64_t)1 << 62))
#define GLEAM_FIXNUM_MAX (((int64_t)1 << 62) - 1)

/* Whether an Int is a fixnum (not a BIGINT). */
static inline int gleam_int_is_fixnum(gleam_value value) { return gleam_is_immediate(value); }

/* The Int `n` (owned result): a fixnum, or a BIGINT outside the fixnum
 * range. */
static inline gleam_value gleam_int(int64_t n) {
  if (n >= GLEAM_FIXNUM_MIN && n <= GLEAM_FIXNUM_MAX) {
    return ((uint64_t)n << 1) | 1;
  }
  return gleam_rt_int_from_i64(n);
}

/* The value of an Int (borrowed) as an `int64_t`, and in `*fits` (unless
 * NULL) whether it is exact: for an Int outside [INT64_MIN, INT64_MAX] it is
 * the low 64 bits of its two's complement. */
static inline int64_t gleam_int_to_i64(gleam_value value, int *fits) {
  if (gleam_is_immediate(value)) {
    if (fits != NULL) {
      *fits = 1;
    }
    return (int64_t)value >> 1;
  }
  return gleam_rt_int_to_i64(value, fits);
}

/* Whether an Int is in [INT64_MIN, INT64_MAX]. */
static inline int gleam_int_fits_i64(gleam_value value) {
  int fits;
  (void)gleam_int_to_i64(value, &fits);
  return fits;
}

/* The value of an Int, exact when `gleam_int_fits_i64` (always for a
 * fixnum), else the low 64 bits of its two's complement. */
static inline int64_t gleam_int_value(gleam_value value) { return gleam_int_to_i64(value, NULL); }

/* BIGINTs: the sign, number of limbs and limbs (borrowed). */
static inline int gleam_bigint_negative(gleam_value value) { return gleam_header_of(value)->tag != 0; }
static inline uint64_t gleam_bigint_length(gleam_value value) {
  uint64_t length;
  memcpy(&length, gleam_header_of(value) + 1, sizeof(length));
  return length;
}
static inline const uint64_t *gleam_bigint_limbs(gleam_value value) {
  return (const uint64_t *)(gleam_header_of(value) + 1) + 1;
}

/* Bools and Nil. */
static inline gleam_value gleam_bool(int b) { return b ? GLEAM_TRUE : GLEAM_FALSE; }
static inline int gleam_bool_value(gleam_value value) { return value == GLEAM_TRUE; }
static inline gleam_value gleam_nil(void) { return GLEAM_NIL; }

/* A constructor without fields, by tag. */
static inline gleam_value gleam_nullary(uint32_t tag) { return ((gleam_value)tag << 1) | 1; }

/* The constructor tag of any custom type value, list, tuple (0) or Bool. */
static inline uint32_t gleam_tag(gleam_value value) {
  if (gleam_is_immediate(value)) {
    return (uint32_t)(value >> 1);
  }
  return gleam_header_of(value)->tag;
}

/* Floats (owned result). */
static inline gleam_value gleam_float(double x) {
  gleam_header *header = gleam_object_alloc(GLEAM_KIND_FLOAT, 0, 0, sizeof(double));
  memcpy(header + 1, &x, sizeof(double));
  return gleam_from_pointer(header);
}
static inline double gleam_float_value(gleam_value value) {
  double x;
  memcpy(&x, gleam_header_of(value) + 1, sizeof(double));
  return x;
}

/* Strings: UTF-8 bytes with a length (owned result; `bytes` is copied). The
 * data is followed by a NUL byte, so it is also a C string when it contains
 * no NUL. */
static inline gleam_value gleam_string_new(const char *bytes, size_t length) {
  gleam_header *header =
      gleam_object_alloc(GLEAM_KIND_STRING, 0, 0, sizeof(uint64_t) + length + 1);
  uint64_t length64 = length;
  memcpy(header + 1, &length64, sizeof(uint64_t));
  char *data = (char *)(header + 1) + sizeof(uint64_t);
  if (length != 0) {
    memcpy(data, bytes, length);
  }
  data[length] = 0;
  return gleam_from_pointer(header);
}
static inline gleam_value gleam_string(const char *c_string) {
  return gleam_string_new(c_string, strlen(c_string));
}
static inline size_t gleam_string_length(gleam_value value) {
  uint64_t length;
  memcpy(&length, gleam_header_of(value) + 1, sizeof(uint64_t));
  return (size_t)length;
}
static inline const char *gleam_string_data(gleam_value value) {
  return (const char *)(gleam_header_of(value) + 1) + sizeof(uint64_t);
}

/* Bit arrays: BITS objects (see "Bit arrays" in docs/native-backend.md).
 *
 *   offset 0   header: tag = the position (0-7) of the first bit in data[0],
 *              count = 0 when the object holds its bytes, 1 for a slice
 *   offset 8   uint64_t length in bits
 *   offset 16  const uint8_t *data
 *   offset 24  the bytes (count 0), or the BITS object holding them (count 1,
 *              a counted reference)
 *
 * Bit i is bit 7 - (tag + i) % 8 of data[(tag + i) / 8]: the first bit is the
 * most significant one. Read bit arrays with the helpers below, which work
 * for both forms. */

static inline uint64_t gleam_bits_length(gleam_value bits) {
  uint64_t length;
  memcpy(&length, (const char *)gleam_header_of(bits) + 8, sizeof(length));
  return length;
}

static inline const uint8_t *gleam_bits_data(gleam_value bits) {
  const uint8_t *data;
  memcpy(&data, (const char *)gleam_header_of(bits) + 16, sizeof(data));
  return data;
}

/* The position of the first bit in `gleam_bits_data(bits)[0]`. */
static inline unsigned gleam_bits_offset(gleam_value bits) { return gleam_header_of(bits)->tag; }

/* Bits 8 * index to 8 * index + 7 of a bit array as a byte, the bits after
 * its end being 0. `index` must be below `(gleam_bits_length(bits) + 7) / 8`. */
static inline uint8_t gleam_bits_byte(gleam_value bits, uint64_t index) {
  const uint8_t *data = gleam_bits_data(bits);
  unsigned offset = gleam_bits_offset(bits);
  uint64_t length = gleam_bits_length(bits);
  unsigned byte = (unsigned)data[index] << offset;
  if (offset != 0 && 8 * index + (8 - offset) < length) {
    byte |= data[index + 1] >> (8 - offset);
  }
  byte &= 0xFF;
  if (8 * index + 8 > length) {
    byte &= 0xFFu << (8 * index + 8 - length);
  }
  return (uint8_t)byte;
}

/* A new bit array of `bit_length` zero bits (owned result). Its bytes can be
 * written with `gleam_bits_bytes` until it is used. */
static inline gleam_value gleam_bits_alloc(uint64_t bit_length) {
  size_t bytes = (size_t)((bit_length + 7) / 8);
  gleam_header *header = gleam_object_alloc(GLEAM_KIND_BITS, 0, 0, 16 + bytes);
  uint8_t *data = (uint8_t *)header + 24;
  memcpy((char *)header + 8, &bit_length, sizeof(bit_length));
  memcpy((char *)header + 16, &data, sizeof(data));
  if (bytes != 0) {
    memset(data, 0, bytes);
  }
  return gleam_from_pointer(header);
}

/* The bytes of a bit array from `gleam_bits_alloc`. */
static inline uint8_t *gleam_bits_bytes(gleam_value bits) {
  return (uint8_t *)gleam_bits_data(bits);
}

/* A new bit array holding the first `bit_length` bits of `bytes` (copied;
 * owned result). */
static inline gleam_value gleam_bits_new(const uint8_t *bytes, uint64_t bit_length) {
  gleam_value bits = gleam_bits_alloc(bit_length);
  size_t whole = (size_t)(bit_length / 8);
  unsigned rest = (unsigned)(bit_length % 8);
  uint8_t *data = gleam_bits_bytes(bits);
  if (whole != 0) {
    memcpy(data, bytes, whole);
  }
  if (rest != 0) {
    data[whole] = (uint8_t)(bytes[whole] & (0xFFu << (8 - rest)));
  }
  return bits;
}

/* The `length` bits of `bits` (borrowed) from bit `offset`, which must be
 * within it, as a new reference: `bits` itself, a copy, or a slice sharing its
 * bytes. */
gleam_value gleam_rt_bits_slice(gleam_value bits, uint64_t offset, uint64_t length);

/* Whether two bit arrays (borrowed) hold the same bits. */
int gleam_rt_bits_equal(gleam_value a, gleam_value b);

/* Copies the first `count` bits of `source` (borrowed) to bit `cursor` of
 * `bits`, a new bit array from `gleam_bits_alloc`. Returns Nil. */
gleam_value gleam_rt_bits_put_bits(gleam_value bits, uint64_t cursor, gleam_value source,
                                   uint64_t count);

/* The `size` bits of `bits` (borrowed) from bit `offset`, which must be
 * within it, as an unsigned big endian Int when `flags` is 0 (owned). */
gleam_value gleam_rt_bits_read_int(gleam_value bits, uint64_t offset, uint64_t size,
                                   uint64_t flags);

/* FIELDS objects: custom type values with fields, tuples, list cells.
 *
 * A custom type's constructor with a field whose declared type is `Float`,
 * among its first GLEAM_MAX_RAW_FIELDS fields, makes RAW_FIELDS objects
 * instead (see "Float boxing" in docs/native-backend.md): such fields hold
 * the double itself, not a word. A field whose type is a type parameter is
 * a word whatever the type is instantiated with, and tuples, list cells and
 * closures only hold words.
 *
 *   offset 0               header: tag, kind RAW_FIELDS, count fields
 *   offset 8 + 8 * i       field i: a word, or a raw double
 *   offset 8 + 8 * count   uint64_t mask: bit i is set when field i is a
 *                          raw double (never 0)
 *
 * A field is at the same offset in both kinds. Code that does not know the
 * type of an object must not read a raw field as a word: it can test
 * `gleam_field_is_raw`, or read any field as a word with
 * `gleam_field_value`, which boxes a raw one. */
#define GLEAM_MAX_RAW_FIELDS 64

/* A new FIELDS object with rc 1 and `count` (1 to 255) fields, all to be
 * set with `gleam_set_field` before the value is used. */
static inline gleam_value gleam_object_new(uint16_t tag, uint8_t count) {
  gleam_header *header =
      gleam_object_alloc(GLEAM_KIND_FIELDS, tag, count, sizeof(gleam_value) * count);
  return gleam_from_pointer(header);
}
/* Whether `value` is a FIELDS or RAW_FIELDS object. */
static inline int gleam_is_fields(gleam_value value) {
  return !gleam_is_immediate(value) && (gleam_header_of(value)->kind == GLEAM_KIND_FIELDS ||
                                        gleam_header_of(value)->kind == GLEAM_KIND_RAW_FIELDS);
}
/* The raw field mask of a FIELDS or RAW_FIELDS object: 0 for FIELDS. */
static inline uint64_t gleam_raw_mask(gleam_value object) {
  gleam_header *header = gleam_header_of(object);
  if (header->kind != GLEAM_KIND_RAW_FIELDS) {
    return 0;
  }
  uint64_t mask;
  memcpy(&mask, (gleam_value *)(header + 1) + header->count, sizeof(mask));
  return mask;
}
/* Whether field `index` of a FIELDS or RAW_FIELDS object is a raw double. */
static inline int gleam_field_is_raw(gleam_value object, size_t index) {
  return index < GLEAM_MAX_RAW_FIELDS && ((gleam_raw_mask(object) >> index) & 1) != 0;
}
/* Field `index` of a FIELDS object (borrowed from it), which is not raw. */
static inline gleam_value gleam_field(gleam_value object, size_t index) {
  return ((gleam_value *)(gleam_header_of(object) + 1))[index];
}
/* The raw field `index` of a RAW_FIELDS object. */
static inline double gleam_raw_field(gleam_value object, size_t index) {
  double x;
  memcpy(&x, (gleam_value *)(gleam_header_of(object) + 1) + index, sizeof(x));
  return x;
}
/* Field `index` of a FIELDS or RAW_FIELDS object as a word (owned): a new
 * Float for a raw field. */
static inline gleam_value gleam_field_value(gleam_value object, size_t index) {
  if (gleam_field_is_raw(object, index)) {
    return gleam_float(gleam_raw_field(object, index));
  }
  return gleam_dup(gleam_field(object, index));
}
/* Sets field `index` of a new object to `field` (owned, moved in). */
static inline void gleam_set_field(gleam_value object, size_t index, gleam_value field) {
  ((gleam_value *)(gleam_header_of(object) + 1))[index] = field;
}
/* A new object of a constructor whose raw field mask is `raw` (see above):
 * a RAW_FIELDS object, or a FIELDS object when `raw` is 0. Its fields are to
 * be set with `gleam_set_field` and `gleam_set_raw_field` before the value
 * is used. */
static inline gleam_value gleam_record_new(uint16_t tag, uint8_t count, uint64_t raw) {
  if (raw == 0) {
    return gleam_object_new(tag, count);
  }
  gleam_header *header = gleam_object_alloc(GLEAM_KIND_RAW_FIELDS, tag, count,
                                            sizeof(gleam_value) * ((size_t)count + 1));
  memcpy((gleam_value *)(header + 1) + count, &raw, sizeof(raw));
  return gleam_from_pointer(header);
}
/* Sets the raw field `index` of a new RAW_FIELDS object to `x`. */
static inline void gleam_set_raw_field(gleam_value object, size_t index, double x) {
  memcpy((gleam_value *)(gleam_header_of(object) + 1) + index, &x, sizeof(x));
}

/* Tuples (owned fields, owned result). */
static inline gleam_value gleam_tuple(size_t count, const gleam_value *fields) {
  gleam_value tuple = gleam_object_new(0, (uint8_t)count);
  for (size_t i = 0; i < count; i++) {
    gleam_set_field(tuple, i, fields[i]);
  }
  return tuple;
}
static inline gleam_value gleam_tuple2(gleam_value a, gleam_value b) {
  gleam_value fields[2] = {a, b};
  return gleam_tuple(2, fields);
}

/* Lists: `[]` is immediate tag 0, `[head, ..tail]` a FIELDS object with tag 1
 * (owned arguments, owned result; head and tail are borrowed from `list`). */
static inline gleam_value gleam_list_empty(void) { return GLEAM_EMPTY_LIST; }
static inline gleam_value gleam_list_cons(gleam_value head, gleam_value tail) {
  gleam_value cell = gleam_object_new(1, 2);
  gleam_set_field(cell, 0, head);
  gleam_set_field(cell, 1, tail);
  return cell;
}
static inline int gleam_list_is_empty(gleam_value list) { return list == GLEAM_EMPTY_LIST; }
static inline gleam_value gleam_list_head(gleam_value list) { return gleam_field(list, 0); }
static inline gleam_value gleam_list_tail(gleam_value list) { return gleam_field(list, 1); }

/* Any value (borrowed) in Gleam syntax, for externals that only have the
 * word, like `fn to_string(a) -> String`: an owned String. Without the type,
 * an Int and a constructor without fields look the same (both print as Ints),
 * as do a tuple and a record (both print as tuples); see "Type descriptors"
 * in docs/native-backend.md. */
static inline gleam_value gleam_inspect_untyped(gleam_value value) {
  return gleam_rt_inspect(value, NULL);
}

/* Results: `Ok(value)` is tag 0, `Error(value)` tag 1 (owned argument, owned
 * result). */
static inline gleam_value gleam_ok(gleam_value value) {
  gleam_value result = gleam_object_new(0, 1);
  gleam_set_field(result, 0, value);
  return result;
}
static inline gleam_value gleam_error(gleam_value value) {
  gleam_value result = gleam_object_new(1, 1);
  gleam_set_field(result, 0, value);
  return result;
}

/* --- Dicts, hashing and ordering (gleam_rt_dict.c) --------------------- */

/* A `Dict` is a persistent hash array mapped trie (CHAMP) of DICT objects,
 * built into the runtime like maps are on the BEAM. See "Dicts" in
 * docs/native-backend.md. Keys are compared with `gleam_rt_eq` and hashed
 * with `gleam_rt_hash`. Every operation leaves its dict unchanged: an
 * update copies the path to the changed entry and shares the rest. */

/* The empty dict (a static object; owned result). */
gleam_value gleam_rt_dict_new(void);

/* The number of entries of a dict (borrowed). */
uint64_t gleam_rt_dict_size(gleam_value dict);

/* The value of `key` in `dict` (both borrowed), borrowed from the dict, or 0
 * (not a valid word) when the dict has no such key. */
gleam_value gleam_rt_dict_get(gleam_value dict, gleam_value key);

/* `dict` (borrowed) with `key` mapped to `value` (both owned, moved in): an
 * owned dict. When the dict already has the key, the dict keeps its key and
 * the new one is dropped. */
gleam_value gleam_rt_dict_insert(gleam_value dict, gleam_value key, gleam_value value);

/* `dict` without `key` (both borrowed): an owned dict. */
gleam_value gleam_rt_dict_delete(gleam_value dict, gleam_value key);

/* A dict with the keys of `dict` (borrowed), each mapped to
 * `map(context, key, value)` (key and value borrowed, owned result). */
gleam_value gleam_rt_dict_map_values(gleam_value dict,
                                     gleam_value (*map)(void *context, gleam_value key,
                                                        gleam_value value),
                                     void *context);

/* Iteration. A dict of at most GLEAM_DICT_SORTED_MAX entries is iterated in
 * the order of its keys (`gleam_rt_compare`), like an Erlang map of at most
 * 32 keys; a larger one in the order of its trie. Either way the order only
 * depends on the dict's entries.
 *
 *   gleam_dict_iter iter;
 *   gleam_value key, value;
 *   gleam_rt_dict_iter_start(&iter, dict);
 *   while (gleam_rt_dict_iter_next(&iter, &key, &value)) { ... }
 *
 * The keys and values are borrowed from the dict, which must outlive the
 * iteration. */
#define GLEAM_DICT_SORTED_MAX 32
#define GLEAM_DICT_MAX_DEPTH 14 /* 13 levels of 5 hash bits, then collisions */
typedef struct {
  uint32_t sorted_count; /* entries in `sorted` (0 for a trie walk) */
  uint32_t sorted_next;
  int depth; /* the current node of the trie walk, -1 when done */
  gleam_value sorted[2 * GLEAM_DICT_SORTED_MAX]; /* key, value, key, ... */
  gleam_value nodes[GLEAM_DICT_MAX_DEPTH];
  uint32_t positions[GLEAM_DICT_MAX_DEPTH];
} gleam_dict_iter;
void gleam_rt_dict_iter_start(gleam_dict_iter *iter, gleam_value dict);
int gleam_rt_dict_iter_next(gleam_dict_iter *iter, gleam_value *key, gleam_value *value);

/* A hash of any value (borrowed), consistent with `gleam_rt_eq`: equal
 * values have equal hashes. */
uint64_t gleam_rt_hash(gleam_value value);

/* A total order of values (borrowed): -1, 0 or 1 as `a` is before, equal to
 * or after `b`. Equal values are 0. For values of the same type it follows
 * Erlang's term order: Ints and Floats numerically, Strings and bit arrays
 * bytewise, tuples and records by size then fields, lists element-wise. */
int gleam_rt_compare(gleam_value a, gleam_value b);

static inline int gleam_is_dict(gleam_value value) {
  return !gleam_is_immediate(value) && gleam_header_of(value)->kind == GLEAM_KIND_DICT;
}

/* Dynamic atoms: `dynamic.nil()` and `dynamic.bool(b)`, the values
 * Erlang's `nil`, `false` and `true` atoms stand for in `Dynamic` data.
 * Gleam's `Nil`, `False` and `True` are the immediates 1, 1 and 3, which are
 * also the Ints 0 and 1 (and `[]`), so Dynamic data uses these distinct
 * static objects instead: FIELDS objects without fields, which no Gleam
 * value is, told apart by their tag. They print as `Nil`, `False` and
 * `True`. Decoders also accept the immediates where a record's fields hold
 * them. */
enum { GLEAM_DYNAMIC_NIL = 0, GLEAM_DYNAMIC_FALSE = 1, GLEAM_DYNAMIC_TRUE = 2 };
extern const gleam_header gleam_rt_dynamic_atoms[3];
static inline int gleam_is_dynamic_atom(gleam_value value) {
  return !gleam_is_immediate(value) && gleam_header_of(value)->kind == GLEAM_KIND_FIELDS &&
         gleam_header_of(value)->count == 0;
}
static inline gleam_value gleam_dynamic_nil(void) {
  return gleam_from_pointer(&gleam_rt_dynamic_atoms[GLEAM_DYNAMIC_NIL]);
}
static inline int gleam_is_dynamic_nil(gleam_value value) {
  return gleam_is_dynamic_atom(value) && gleam_header_of(value)->tag == GLEAM_DYNAMIC_NIL;
}
static inline gleam_value gleam_dynamic_bool(int b) {
  return gleam_from_pointer(&gleam_rt_dynamic_atoms[b ? GLEAM_DYNAMIC_TRUE : GLEAM_DYNAMIC_FALSE]);
}
/* Whether `value` is `dynamic.bool(_)`. */
static inline int gleam_is_dynamic_bool(gleam_value value) {
  return gleam_is_dynamic_atom(value) && gleam_header_of(value)->tag != GLEAM_DYNAMIC_NIL;
}

/* --- Processes (gleam_rt_process.c) ----------------------------------- */

/* BEAM-style processes, each with its own heap: see "Processes" in
 * docs/native-backend.md. gleam_native's `gleam/native/process` is built on
 * this API. Values sent between processes are copied.
 *
 * Pids and references are ID objects:
 *
 *   offset 0   header: tag = GLEAM_ID_*, kind ID, count 0
 *   offset 8   uint64_t id
 *
 * The runtime makes the values of `gleam/native/process` types it
 * delivers, so their constructors must stay in this order:
 *
 *   ExitReason   Normal (tag 0, no fields), Killed (tag 1, no fields),
 *                Abnormal(reason: String) (tag 2)
 *   Down         Down(monitor: Monitor, pid: Pid, reason: ExitReason)
 *   ExitMessage  ExitMessage(pid: Pid, reason: ExitReason)
 *
 * A process's mailbox holds messages of three kinds: a subject's message
 * (its key the subject's tag), a monitor's Down (its key the monitor's id)
 * and a trapped exit's ExitMessage (key 0). */
enum { GLEAM_ID_PID = 0, GLEAM_ID_REFERENCE = 1 };
enum { GLEAM_MESSAGE_SUBJECT = 0, GLEAM_MESSAGE_DOWN = 1, GLEAM_MESSAGE_EXIT = 2 };

static inline int gleam_is_id(gleam_value value, unsigned which) {
  return !gleam_is_immediate(value) && gleam_header_of(value)->kind == GLEAM_KIND_ID &&
         gleam_header_of(value)->tag == which;
}
/* The GLEAM_ID_* of an ID object. */
static inline unsigned gleam_id_which(gleam_value value) { return gleam_header_of(value)->tag; }
static inline uint64_t gleam_id_value(gleam_value value) {
  uint64_t id;
  memcpy(&id, gleam_header_of(value) + 1, sizeof(id));
  return id;
}

/* A new unique reference (owned). Subjects' tags, monitors, timers and
 * names are references. */
gleam_value gleam_rt_make_reference(void);

/* The running process's Pid (owned). */
gleam_value gleam_rt_self(void);

/* Starts a process running `function` (a closure without arguments,
 * owned), linked to the running process if `link`, and returns its Pid.
 * Processes run in parallel: it may run (and exit) at once, on another
 * thread. */
gleam_value gleam_rt_spawn(gleam_value function, int link);

/* Sends `message` (owned) with `tag` to `destination` (borrowed: a Pid, or
 * a name, a reference registered with gleam_rt_register): a copy of it, in
 * the receiver's heap. Returns 0, dropping the message, if there is no such
 * process. */
int gleam_rt_send(gleam_value destination, uint64_t tag, gleam_value message);

/* Takes the first message of the running process's mailbox that `match`
 * (called with `context`, the message's GLEAM_MESSAGE_* kind and its key)
 * accepts, waiting for one for up to `timeout` milliseconds (forever if
 * negative). Returns 1 and stores the message's kind, key and value (owned)
 * in `*kind`, `*key` and `*message`, or returns 0 on timeout. */
int gleam_rt_receive(int (*match)(void *context, unsigned kind, uint64_t key), void *context,
                     int64_t timeout, unsigned *kind, uint64_t *key, gleam_value *message);

/* Drops every message of the running process's mailbox. */
void gleam_rt_flush_messages(void);

/* Waits `milliseconds` (forever if negative) without taking messages. */
void gleam_rt_sleep(int64_t milliseconds);

/* Whether the process `pid` (borrowed) is alive: 0 once an exit signal
 * ends it, even before it has exited. */
int gleam_rt_is_alive(gleam_value pid);

/* Links the running process with `pid` (borrowed); 0 if it is not alive. */
int gleam_rt_link(gleam_value pid);
void gleam_rt_unlink(gleam_value pid);

/* Monitors `pid` (borrowed): when it exits (or now, with
 * Abnormal("not alive"), if it is not alive), the running process gets a
 * Down message. Returns the monitor, a reference (owned). */
gleam_value gleam_rt_monitor(gleam_value pid);
/* Stops a monitor (borrowed), removing its Down message if it came. */
void gleam_rt_demonitor(gleam_value monitor);

/* Sends an exit signal with `reason` (an ExitReason, borrowed) to `pid`
 * (borrowed): a process trapping exits gets an ExitMessage; others ignore
 * Normal and exit with any other reason. Exiting processes send their
 * reason to their links the same way. */
void gleam_rt_exit(gleam_value pid, gleam_value reason);
/* Ends `pid` (borrowed), trapping exits or not, with reason Killed. */
void gleam_rt_kill(gleam_value pid);
/* Ends the running process with `reason` (an ExitReason, borrowed), whether
 * it traps exits or not, as if it got an exit signal: its links and
 * monitors are told. The main process stops the program (with status 0 for
 * Normal). */
GLEAM_NORETURN void gleam_rt_exit_self(gleam_value reason);
/* Whether exit signals become ExitMessages for the running process. */
void gleam_rt_trap_exits(int trap);

/* Sends `message` (owned) with `tag` to `destination` (borrowed, as for
 * gleam_rt_send, a name being looked up then) after `delay` milliseconds.
 * Returns the timer, a reference (owned). */
gleam_value gleam_rt_send_after(gleam_value destination, uint64_t tag, int64_t delay,
                                gleam_value message);
/* Cancels a timer (borrowed): the milliseconds it had left, or -1 if it
 * already fired or was cancelled. */
int64_t gleam_rt_cancel_timer(gleam_value timer);

/* Registers the process `pid` under `name` (a reference; both borrowed): 0
 * if the name is taken, the process is not alive or already has a name. */
int gleam_rt_register(gleam_value name, gleam_value pid);
/* 0 if `name` is not registered. */
int gleam_rt_unregister(gleam_value name);
/* The Pid registered under `name` (owned), or 0. */
gleam_value gleam_rt_whereis(gleam_value name);

/* Calls `closure` (a function without arguments, owned), catching a panic
 * in it: returns 1 and stores its result (owned) in `*result`, or returns 0
 * and stores the panic's exit reason, Abnormal(message), in `*result`
 * (owned). */
int gleam_rt_catch_panic_closure(gleam_value closure, gleam_value *result);

/* --- I/O (gleam_rt_io.c) --------------------------------------------------- */

/* See "I/O" in docs/native-backend.md. Descriptors given to these must be
 * non-blocking. */
enum { GLEAM_RT_READABLE = 1, GLEAM_RT_WRITABLE = 2 };

/* Waits up to `timeout` milliseconds (forever if negative) for `fd` to be
 * ready for `events` (GLEAM_RT_READABLE, GLEAM_RT_WRITABLE or both), other
 * processes running meanwhile. Returns 1 when it may be (try the call
 * again: it can still find nothing to do), 0 on timeout, and -1 if another
 * process already waits for `fd` for one of `events`. A handle's descriptor
 * can be closed meanwhile: check the handle again. */
int gleam_rt_wait_fd(int fd, unsigned events, int64_t timeout);

/* Asks for a message to be sent to the running process once `fd` is
 * readable (perhaps: try reading, which can still find nothing), with the
 * subject tag `tag` and the value Nil: to wait for it and for other
 * messages at once. Until then it waits to read `fd` in the process's
 * place, as with gleam_rt_wait_fd, which cancels it, as does asking again
 * (with `tag` 0 to only cancel it). A handle closing sends the message.
 * Returns 1, or -1 if another process waits to read `fd`. */
int gleam_rt_notify_fd(int fd, uint64_t tag);

/* Runs `run(data)` on a thread of the runtime's pool while the running
 * process waits (other processes run meanwhile): for calls with no
 * non-blocking form, such as getaddrinfo. `run` must not touch Gleam
 * values. Returns 1 when it is done. If the process exits first (killed),
 * this never returns, and `cleanup(data)` (unless NULL) is called once
 * `run` is done, to free `data`. */
int gleam_rt_blocking(void (*run)(void *data), void (*cleanup)(void *data), void *data);

/* Handles: descriptors owned by a process, closed when it exits (unless
 * given to another). A handle is an id that names its descriptor until it
 * is closed (never a later descriptor with the same number). */
/* Makes `fd` (open, non-blocking) a handle of the running process. */
int64_t gleam_rt_handle_open(int fd);
/* The descriptor of an open handle, or -1 if it is closed. */
int gleam_rt_handle_fd(int64_t handle);
/* Attaches `data` to an open handle, to be released with `release(data)`
 * once the handle is closed and no process can be using it any more: a
 * process uses the data it got from gleam_rt_handle_data until it waits,
 * then gets it again. `release` must only free memory. Returns 0 if the
 * handle is closed (the data is then the caller's). */
int gleam_rt_handle_attach(int64_t handle, void *data, void (*release)(void *data));
/* The data attached to an open handle, or NULL (if it is closed). */
void *gleam_rt_handle_data(int64_t handle);
/* Closes a handle: 0 if it was closed already. Processes waiting for its
 * descriptor wake. */
int gleam_rt_handle_close(int64_t handle);
/* Gives a handle of the running process to the process `pid` (borrowed): 0
 * if the handle is closed, not the running process's, or `pid` is not
 * alive. */
int gleam_rt_handle_give(int64_t handle, gleam_value pid);

/* Runs `run` in a new process and waits for it to exit: returns 1 if it
 * returned, 0 if it panicked or was killed. For test runners: like eunit,
 * each test runs in a process of its own. */
int gleam_rt_run_in_process(gleam_value (*run)(void));

#ifdef __cplusplus
}
#endif

#endif
