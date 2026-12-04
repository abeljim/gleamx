/* Arbitrary precision Ints. See "Int" in docs/native-backend.md and "Ints"
 * in gleam_rt.h.
 *
 * An Int is a fixnum `(n << 1) | 1` for n in [-2^62, 2^62), and otherwise a
 * BIGINT object: a sign (the header's tag) and a magnitude of 64-bit limbs,
 * least significant first, without leading zero limbs. The form is
 * canonical: every result goes through `int_make`, which returns a fixnum
 * whenever the value fits one.
 *
 * Generated code handles fixnums inline and calls these functions when an
 * operand is a BIGINT or a result leaves the fixnum range. Arguments are
 * borrowed, results owned. The algorithms are the schoolbook ones (Knuth's
 * algorithm D for division): O(n * m) for operands of n and m limbs.
 * Temporary limbs are malloc'ed and freed before returning.
 *
 * gleam_rt_bits.c, which follows this file in the runtime's translation unit
 * (see runtime.rs), uses `int_make` and the `int_twos` helpers.
 */
#include "gleam_rt.h"

#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef unsigned __int128 int_u128;

/* 2^62: the magnitude of the smallest fixnum, one more than the largest. */
#define INT_FIXNUM_LIMIT ((uint64_t)1 << 62)

/* 10^19, the largest power of 10 in a limb. */
#define INT_DECIMAL_BASE 10000000000000000000ull
#define INT_DECIMAL_DIGITS 19

static void int_out_of_memory(void) {
  fputs("error: out of memory\n", stderr);
  abort();
}

/* `count` limbs (at least one is allocated), zeroed. */
static uint64_t *int_limbs(size_t count) {
  uint64_t *limbs = (uint64_t *)calloc(count == 0 ? 1 : count, sizeof(uint64_t));
  if (limbs == NULL) {
    int_out_of_memory();
  }
  return limbs;
}

/* An Int as a sign and a magnitude: `limbs` points into the BIGINT or, for
 * a fixnum, at `small`. `length` is 0 for zero. Not to be copied (`limbs`
 * may point into it). */
typedef struct {
  int negative;
  size_t length;
  const uint64_t *limbs;
  uint64_t small;
} int_view;

static void int_view_of(gleam_value value, int_view *view) {
  if (gleam_is_immediate(value)) {
    int64_t n = (int64_t)value >> 1;
    view->negative = n < 0;
    view->small = n < 0 ? (uint64_t)0 - (uint64_t)n : (uint64_t)n;
    view->length = view->small != 0;
    view->limbs = &view->small;
  } else {
    view->negative = gleam_bigint_negative(value);
    view->length = (size_t)gleam_bigint_length(value);
    view->limbs = gleam_bigint_limbs(value);
  }
}

/* The Int with this sign and magnitude (`length` limbs, maybe with leading
 * zeros): a fixnum when it fits one, else a new BIGINT. */
static gleam_value int_make(int negative, const uint64_t *limbs, size_t length) {
  while (length > 0 && limbs[length - 1] == 0) {
    length--;
  }
  if (length == 0) {
    return gleam_int(0);
  }
  if (length == 1 &&
      (limbs[0] < INT_FIXNUM_LIMIT || (negative && limbs[0] == INT_FIXNUM_LIMIT))) {
    int64_t n = negative ? -(int64_t)limbs[0] : (int64_t)limbs[0];
    return ((uint64_t)n << 1) | 1;
  }
  gleam_header *header = gleam_object_alloc(GLEAM_KIND_INT, negative ? 1 : 0, 0,
                                            sizeof(uint64_t) * (length + 1));
  uint64_t *data = (uint64_t *)(header + 1);
  data[0] = length;
  memcpy(data + 1, limbs, sizeof(uint64_t) * length);
  return gleam_from_pointer(header);
}

/* --- Magnitudes ----------------------------------------------------------- */

static int mag_compare(const uint64_t *a, size_t a_length, const uint64_t *b, size_t b_length) {
  if (a_length != b_length) {
    return a_length < b_length ? -1 : 1;
  }
  for (size_t i = a_length; i > 0; i--) {
    if (a[i - 1] != b[i - 1]) {
      return a[i - 1] < b[i - 1] ? -1 : 1;
    }
  }
  return 0;
}

/* out = a + b; `out` has room for max(a_length, b_length) + 1 limbs. Returns
 * that length. */
static size_t mag_add(const uint64_t *a, size_t a_length, const uint64_t *b, size_t b_length,
                      uint64_t *out) {
  if (a_length < b_length) {
    const uint64_t *t = a;
    a = b;
    b = t;
    size_t l = a_length;
    a_length = b_length;
    b_length = l;
  }
  uint64_t carry = 0;
  for (size_t i = 0; i < a_length; i++) {
    uint64_t x = a[i];
    uint64_t y = i < b_length ? b[i] : 0;
    uint64_t sum = x + y;
    uint64_t carry1 = sum < x;
    uint64_t total = sum + carry;
    uint64_t carry2 = total < sum;
    out[i] = total;
    carry = carry1 | carry2;
  }
  out[a_length] = carry;
  return a_length + 1;
}

/* out = a - b, where a >= b; `out` has room for a_length limbs. */
static void mag_sub(const uint64_t *a, size_t a_length, const uint64_t *b, size_t b_length,
                    uint64_t *out) {
  uint64_t borrow = 0;
  for (size_t i = 0; i < a_length; i++) {
    uint64_t x = a[i];
    uint64_t y = i < b_length ? b[i] : 0;
    uint64_t difference = x - y;
    uint64_t borrow1 = x < y;
    uint64_t result = difference - borrow;
    uint64_t borrow2 = difference < borrow;
    out[i] = result;
    borrow = borrow1 | borrow2;
  }
}

/* out = a * b; `out` has a_length + b_length zeroed limbs. */
static void mag_mul(const uint64_t *a, size_t a_length, const uint64_t *b, size_t b_length,
                    uint64_t *out) {
  for (size_t i = 0; i < a_length; i++) {
    uint64_t carry = 0;
    for (size_t j = 0; j < b_length; j++) {
      int_u128 t = (int_u128)a[i] * b[j] + out[i + j] + carry;
      out[i + j] = (uint64_t)t;
      carry = (uint64_t)(t >> 64);
    }
    out[i + b_length] = carry;
  }
}

/* Divides `u` (`length` limbs) by `divisor` in place, returning the
 * remainder. */
static uint64_t mag_divide_limb(uint64_t *u, size_t length, uint64_t divisor) {
  uint64_t remainder = 0;
  for (size_t i = length; i > 0; i--) {
    int_u128 numerator = ((int_u128)remainder << 64) | u[i - 1];
    u[i - 1] = (uint64_t)(numerator / divisor);
    remainder = (uint64_t)(numerator % divisor);
  }
  return remainder;
}

/* Knuth's algorithm D (TAOCP vol. 2, 4.3.1): q = u / v (m - n + 1 limbs) and
 * r = u % v (n limbs), for m >= n >= 1 and v[n - 1] != 0. */
static void mag_divmod(const uint64_t *u, size_t m, const uint64_t *v, size_t n, uint64_t *q,
                       uint64_t *r) {
  if (n == 1) {
    memcpy(q, u, sizeof(uint64_t) * m);
    r[0] = mag_divide_limb(q, m, v[0]);
    return;
  }
  /* Normalize: shift so the divisor's top limb has its top bit set. */
  unsigned shift = (unsigned)__builtin_clzll(v[n - 1]);
  uint64_t *vn = int_limbs(n);
  uint64_t *un = int_limbs(m + 1);
  for (size_t i = n - 1; i > 0; i--) {
    vn[i] = (v[i] << shift) | (shift == 0 ? 0 : v[i - 1] >> (64 - shift));
  }
  vn[0] = v[0] << shift;
  un[m] = shift == 0 ? 0 : u[m - 1] >> (64 - shift);
  for (size_t i = m - 1; i > 0; i--) {
    un[i] = (u[i] << shift) | (shift == 0 ? 0 : u[i - 1] >> (64 - shift));
  }
  un[0] = u[0] << shift;

  const int_u128 base = (int_u128)1 << 64;
  for (size_t step = m - n + 1; step > 0; step--) {
    size_t j = step - 1;
    /* Estimate the quotient limb from the top two limbs, then correct it. */
    int_u128 numerator = ((int_u128)un[j + n] << 64) | un[j + n - 1];
    int_u128 qhat = numerator / vn[n - 1];
    int_u128 rhat = numerator % vn[n - 1];
    while (qhat >= base || qhat * vn[n - 2] > ((rhat << 64) | un[j + n - 2])) {
      qhat--;
      rhat += vn[n - 1];
      if (rhat >= base) {
        break;
      }
    }
    /* un[j .. j + n] -= qhat * vn */
    uint64_t borrow = 0;
    uint64_t carry = 0;
    for (size_t i = 0; i < n; i++) {
      int_u128 product = (int_u128)(uint64_t)qhat * vn[i] + carry;
      carry = (uint64_t)(product >> 64);
      uint64_t low = (uint64_t)product;
      uint64_t x = un[i + j];
      uint64_t difference = x - low;
      uint64_t borrow1 = x < low;
      uint64_t result = difference - borrow;
      uint64_t borrow2 = difference < borrow;
      un[i + j] = result;
      borrow = borrow1 + borrow2;
    }
    uint64_t x = un[j + n];
    uint64_t difference = x - carry;
    uint64_t borrow1 = x < carry;
    uint64_t result = difference - borrow;
    uint64_t borrow2 = difference < borrow;
    un[j + n] = result;
    if (borrow1 + borrow2 != 0) {
      /* qhat was one too large: add the divisor back. */
      qhat--;
      uint64_t add_carry = 0;
      for (size_t i = 0; i < n; i++) {
        int_u128 sum = (int_u128)un[i + j] + vn[i] + add_carry;
        un[i + j] = (uint64_t)sum;
        add_carry = (uint64_t)(sum >> 64);
      }
      un[j + n] += add_carry;
    }
    q[j] = (uint64_t)qhat;
  }
  /* Unnormalize the remainder. */
  for (size_t i = 0; i < n - 1; i++) {
    r[i] = (un[i] >> shift) | (shift == 0 ? 0 : un[i + 1] << (64 - shift));
  }
  r[n - 1] = un[n - 1] >> shift;
  free(vn);
  free(un);
}

/* --- Arithmetic ----------------------------------------------------------- */

/* a + b, where b's sign is `b_negative`. */
static gleam_value int_add_views(const int_view *a, const int_view *b, int b_negative) {
  size_t length = (a->length > b->length ? a->length : b->length) + 1;
  uint64_t *out = int_limbs(length);
  gleam_value result;
  if (a->negative == b_negative) {
    length = mag_add(a->limbs, a->length, b->limbs, b->length, out);
    result = int_make(a->negative, out, length);
  } else if (mag_compare(a->limbs, a->length, b->limbs, b->length) >= 0) {
    mag_sub(a->limbs, a->length, b->limbs, b->length, out);
    result = int_make(a->negative, out, a->length);
  } else {
    mag_sub(b->limbs, b->length, a->limbs, a->length, out);
    result = int_make(b_negative, out, b->length);
  }
  free(out);
  return result;
}

gleam_value gleam_rt_int_add(gleam_value a, gleam_value b) {
  int_view x, y;
  int_view_of(a, &x);
  int_view_of(b, &y);
  return int_add_views(&x, &y, y.negative);
}

gleam_value gleam_rt_int_sub(gleam_value a, gleam_value b) {
  int_view x, y;
  int_view_of(a, &x);
  int_view_of(b, &y);
  return int_add_views(&x, &y, !y.negative);
}

gleam_value gleam_rt_int_negate(gleam_value a) {
  int_view x;
  int_view_of(a, &x);
  return int_make(!x.negative, x.limbs, x.length);
}

gleam_value gleam_rt_int_mul(gleam_value a, gleam_value b) {
  int_view x, y;
  int_view_of(a, &x);
  int_view_of(b, &y);
  if (x.length == 0 || y.length == 0) {
    return gleam_int(0);
  }
  size_t length = x.length + y.length;
  uint64_t *out = int_limbs(length);
  mag_mul(x.limbs, x.length, y.limbs, y.length, out);
  gleam_value result = int_make(x.negative != y.negative, out, length);
  free(out);
  return result;
}

/* Truncating division: the quotient, or the remainder (with the sign of
 * `a`). Dividing by zero gives 0. */
static gleam_value int_divide(gleam_value a, gleam_value b, int remainder) {
  int_view x, y;
  int_view_of(a, &x);
  int_view_of(b, &y);
  if (y.length == 0) {
    return gleam_int(0);
  }
  if (mag_compare(x.limbs, x.length, y.limbs, y.length) < 0) {
    return remainder ? gleam_dup(a) : gleam_int(0);
  }
  uint64_t *q = int_limbs(x.length - y.length + 1);
  uint64_t *r = int_limbs(y.length);
  mag_divmod(x.limbs, x.length, y.limbs, y.length, q, r);
  gleam_value result = remainder ? int_make(x.negative, r, y.length)
                                 : int_make(x.negative != y.negative, q, x.length - y.length + 1);
  free(q);
  free(r);
  return result;
}

gleam_value gleam_rt_int_div(gleam_value a, gleam_value b) { return int_divide(a, b, 0); }

gleam_value gleam_rt_int_rem(gleam_value a, gleam_value b) { return int_divide(a, b, 1); }

int64_t gleam_rt_int_compare(gleam_value a, gleam_value b) {
  if (gleam_is_immediate(a) && gleam_is_immediate(b)) {
    int64_t x = (int64_t)a, y = (int64_t)b;
    return x < y ? -1 : x > y ? 1 : 0;
  }
  int_view x, y;
  int_view_of(a, &x);
  int_view_of(b, &y);
  if (x.negative != y.negative) {
    return x.negative ? -1 : 1;
  }
  int order = mag_compare(x.limbs, x.length, y.limbs, y.length);
  return x.negative ? -order : order;
}

/* --- Conversions ---------------------------------------------------------- */

gleam_value gleam_rt_int_from_i64(int64_t n) {
  uint64_t magnitude = n < 0 ? (uint64_t)0 - (uint64_t)n : (uint64_t)n;
  return int_make(n < 0, &magnitude, 1);
}

gleam_value gleam_rt_int_from_u64(uint64_t n) { return int_make(0, &n, 1); }

uint64_t gleam_rt_int_low64(gleam_value value) {
  int_view x;
  int_view_of(value, &x);
  uint64_t low = x.length == 0 ? 0 : x.limbs[0];
  return x.negative ? (uint64_t)0 - low : low;
}

int64_t gleam_rt_int_to_i64(gleam_value value, int *fits) {
  int_view x;
  int_view_of(value, &x);
  if (fits != NULL) {
    uint64_t limit = (uint64_t)1 << 63;
    *fits = x.length <= 1 && (x.length == 0 || x.limbs[0] < limit ||
                              (x.negative && x.limbs[0] == limit));
  }
  return (int64_t)gleam_rt_int_low64(value);
}

int64_t gleam_rt_int_size(gleam_value value) {
  if (gleam_is_immediate(value)) {
    return (int64_t)value >> 1;
  }
  if (gleam_bigint_negative(value)) {
    return -1;
  }
  fflush(stdout);
  fputs("error: panic\nmessage: Bit array segment size is too large\n", stderr);
  exit(1);
}

/* The decimal digits of an Int, NUL-terminated, in a malloc'ed buffer. */
static char *int_decimal(gleam_value value, size_t *length) {
  int_view x;
  int_view_of(value, &x);
  /* At most 20 digits per limb, a sign and a NUL. */
  char *text = (char *)malloc(x.length * 20 + 3);
  if (text == NULL) {
    int_out_of_memory();
  }
  if (x.length == 0) {
    strcpy(text, "0");
    *length = 1;
    return text;
  }
  uint64_t *magnitude = int_limbs(x.length);
  memcpy(magnitude, x.limbs, sizeof(uint64_t) * x.length);
  size_t magnitude_length = x.length;
  /* Chunks of 19 digits, least significant first. */
  uint64_t *chunks = int_limbs(x.length * 2 + 1);
  size_t chunk_count = 0;
  while (magnitude_length > 0) {
    chunks[chunk_count++] = mag_divide_limb(magnitude, magnitude_length, INT_DECIMAL_BASE);
    while (magnitude_length > 0 && magnitude[magnitude_length - 1] == 0) {
      magnitude_length--;
    }
  }
  char *p = text;
  if (x.negative) {
    *p++ = '-';
  }
  p += sprintf(p, "%llu", (unsigned long long)chunks[chunk_count - 1]);
  for (size_t i = chunk_count - 1; i > 0; i--) {
    p += sprintf(p, "%019llu", (unsigned long long)chunks[i - 1]);
  }
  free(magnitude);
  free(chunks);
  *length = (size_t)(p - text);
  return text;
}

gleam_value gleam_rt_int_to_string(gleam_value value) {
  size_t length;
  char *text = int_decimal(value, &length);
  gleam_value string = gleam_string_new(text, length);
  free(text);
  return string;
}

gleam_value gleam_rt_int_from_string(const char *text, size_t length) {
  size_t i = 0;
  int negative = 0;
  if (length > 0 && (text[0] == '-' || text[0] == '+')) {
    negative = text[0] == '-';
    i = 1;
  }
  if (i == length) {
    return 0;
  }
  for (size_t j = i; j < length; j++) {
    if (text[j] < '0' || text[j] > '9') {
      return 0;
    }
  }
  /* A digit is less than 4 bits. */
  size_t capacity = (length - i) / 16 + 2;
  uint64_t *magnitude = int_limbs(capacity);
  size_t magnitude_length = 0;
  while (i < length) {
    /* magnitude = magnitude * 10^count + the next `count` digits */
    size_t count = length - i < INT_DECIMAL_DIGITS ? length - i : INT_DECIMAL_DIGITS;
    uint64_t chunk = 0, scale = 1;
    for (size_t j = 0; j < count; j++) {
      chunk = chunk * 10 + (uint64_t)(text[i + j] - '0');
      scale *= 10;
    }
    i += count;
    uint64_t carry = chunk;
    for (size_t j = 0; j < magnitude_length; j++) {
      int_u128 t = (int_u128)magnitude[j] * scale + carry;
      magnitude[j] = (uint64_t)t;
      carry = (uint64_t)(t >> 64);
    }
    if (carry != 0) {
      magnitude[magnitude_length++] = carry;
    }
  }
  gleam_value result = int_make(negative, magnitude, magnitude_length);
  free(magnitude);
  return result;
}

/* --- Two's complement, for bit arrays ------------------------------------ */

/* An Int's two's complement: `length` limbs, least significant first, then
 * `fill` (0 or all ones) for every limb above. */
typedef struct {
  const uint64_t *limbs;
  size_t length;
  uint64_t fill;
  uint64_t *owned; /* allocated limbs to free, or NULL */
  uint64_t small;
} int_twos;

static void int_twos_of(gleam_value value, int_twos *twos) {
  twos->owned = NULL;
  if (gleam_is_immediate(value)) {
    int64_t n = (int64_t)value >> 1;
    twos->small = (uint64_t)n;
    twos->limbs = &twos->small;
    twos->length = 1;
    twos->fill = n < 0 ? ~(uint64_t)0 : 0;
    return;
  }
  size_t length = (size_t)gleam_bigint_length(value);
  const uint64_t *limbs = gleam_bigint_limbs(value);
  twos->length = length;
  if (!gleam_bigint_negative(value)) {
    twos->limbs = limbs;
    twos->fill = 0;
    return;
  }
  /* -m is ~(m - 1). */
  uint64_t *owned = int_limbs(length);
  uint64_t borrow = 1;
  for (size_t i = 0; i < length; i++) {
    owned[i] = ~(limbs[i] - borrow);
    borrow = borrow && limbs[i] == 0;
  }
  twos->owned = owned;
  twos->limbs = owned;
  twos->fill = ~(uint64_t)0;
}

static void int_twos_free(int_twos *twos) { free(twos->owned); }

/* Limb `index` of a two's complement. */
static uint64_t int_twos_limb(const int_twos *twos, uint64_t index) {
  return index < twos->length ? twos->limbs[index] : twos->fill;
}

/* The Int whose two's complement is the `count` limbs of `limbs` (modified),
 * negative when `negative` (the bits above are then all ones). */
static gleam_value int_from_twos(uint64_t *limbs, size_t count, int negative) {
  if (negative) {
    /* m = ~t + 1 */
    uint64_t carry = 1;
    for (size_t i = 0; i < count; i++) {
      uint64_t inverted = ~limbs[i];
      limbs[i] = inverted + carry;
      carry = carry && limbs[i] == 0;
    }
  }
  return int_make(negative, limbs, count);
}

/* --- Bitwise operations, bases and Floats ---------------------------------
 *
 * For the standard library's `gleam/int` and `gleam/float`, and generated
 * code. Erlang's semantics: bitwise operations act on the infinite two's
 * complement, shifts are arithmetic, and a shift right rounds towards
 * negative infinity. */

static GLEAM_NORETURN void int_panic(const char *function, const char *message) {
  gleam_rt_panic(GLEAM_PANIC_PANIC, "gleam_rt", 8, function, strlen(function), 0,
                 gleam_string(message));
}

enum { INT_AND, INT_OR, INT_XOR };

static uint64_t int_bit_op(int op, uint64_t x, uint64_t y) {
  switch (op) {
  case INT_AND:
    return x & y;
  case INT_OR:
    return x | y;
  default:
    return x ^ y;
  }
}

static gleam_value int_bitwise(int op, gleam_value a, gleam_value b) {
  if (gleam_is_immediate(a) && gleam_is_immediate(b)) {
    /* The tag bits are 1 in both words, so and and or keep the tag and xor
     * clears it. The result is in the fixnum range, like the operands. */
    return op == INT_XOR ? (a ^ b) | 1 : int_bit_op(op, a, b);
  }
  int_twos x, y;
  int_twos_of(a, &x);
  int_twos_of(b, &y);
  /* One more limb than the operands, equal to the result's fill, holds its
   * sign, so `int_from_twos` sees the whole value. */
  size_t count = (x.length > y.length ? x.length : y.length) + 1;
  uint64_t *limbs = int_limbs(count);
  for (size_t i = 0; i < count; i++) {
    limbs[i] = int_bit_op(op, int_twos_limb(&x, i), int_twos_limb(&y, i));
  }
  int negative = int_bit_op(op, x.fill, y.fill) != 0;
  gleam_value result = int_from_twos(limbs, count, negative);
  free(limbs);
  int_twos_free(&x);
  int_twos_free(&y);
  return result;
}

gleam_value gleam_rt_int_and(gleam_value a, gleam_value b) { return int_bitwise(INT_AND, a, b); }

gleam_value gleam_rt_int_or(gleam_value a, gleam_value b) { return int_bitwise(INT_OR, a, b); }

gleam_value gleam_rt_int_xor(gleam_value a, gleam_value b) { return int_bitwise(INT_XOR, a, b); }

gleam_value gleam_rt_int_not(gleam_value a) {
  if (gleam_is_immediate(a)) {
    return a ^ ~(uint64_t)1; /* ~n is in the fixnum range too */
  }
  /* ~n = -n - 1 */
  gleam_value negated = gleam_rt_int_negate(a);
  gleam_value result = gleam_rt_int_add(negated, gleam_int(-1));
  gleam_drop(negated);
  return result;
}

/* The largest left shift of a non-zero Int: a larger one panics ("system
 * limit"), as on Erlang, whose own limit is lower (Ints of about 2^22 bits). */
#define INT_MAX_SHIFT ((int64_t)1 << 32)

/* The number of significant bits of a non-zero magnitude. */
static uint64_t mag_bit_length(const uint64_t *limbs, size_t length) {
  return (uint64_t)length * 64 - (uint64_t)__builtin_clzll(limbs[length - 1]);
}

/* floor(x / 2^shift). */
static gleam_value int_shift_right_view(const int_view *x, uint64_t shift) {
  if (x->length == 0) {
    return gleam_int(0);
  }
  if (shift >= mag_bit_length(x->limbs, x->length)) {
    /* Every bit is shifted out. */
    return gleam_int(x->negative ? -1 : 0);
  }
  size_t limb_shift = (size_t)(shift / 64);
  unsigned bit_shift = (unsigned)(shift % 64);
  size_t length = x->length - limb_shift;
  uint64_t *out = int_limbs(length + 1);
  for (size_t i = 0; i < length; i++) {
    uint64_t low = x->limbs[i + limb_shift] >> bit_shift;
    uint64_t high =
        bit_shift != 0 && i + 1 < length ? x->limbs[i + limb_shift + 1] << (64 - bit_shift) : 0;
    out[i] = low | high;
  }
  if (x->negative) {
    /* floor(-m / 2^s) = -ceil(m / 2^s): one more when a 1 bit was dropped. */
    int dropped = bit_shift != 0 && (x->limbs[limb_shift] << (64 - bit_shift)) != 0;
    for (size_t i = 0; i < limb_shift && !dropped; i++) {
      dropped = x->limbs[i] != 0;
    }
    if (dropped) {
      uint64_t one = 1;
      length = mag_add(out, length, &one, 1, out);
    }
  }
  gleam_value result = int_make(x->negative, out, length);
  free(out);
  return result;
}

gleam_value gleam_rt_int_shift_left(gleam_value a, int64_t shift) {
  if (gleam_is_immediate(a)) {
    int64_t n = (int64_t)a >> 1;
    if (shift <= 0) {
      /* An arithmetic shift right (clang shifts negative numbers
       * arithmetically, as the rest of the runtime assumes). */
      return gleam_int(shift <= -63 ? (n < 0 ? -1 : 0) : n >> -shift);
    }
    if (shift < 62) {
      int64_t limit = (int64_t)1 << (62 - shift);
      if (n >= -limit && n < limit) {
        return gleam_int((int64_t)((uint64_t)n << shift));
      }
    }
  }
  int_view x;
  int_view_of(a, &x);
  if (shift < 0) {
    /* -INT64_MIN overflows, but such a shift drops every bit anyway. */
    return int_shift_right_view(&x, shift == INT64_MIN ? UINT64_MAX : (uint64_t)-shift);
  }
  if (x.length == 0) {
    return gleam_int(0);
  }
  if (shift > INT_MAX_SHIFT) {
    int_panic("gleam_rt_int_shift_left", "System limit: the shifted Int would be too large");
  }
  size_t limb_shift = (size_t)(shift / 64);
  unsigned bit_shift = (unsigned)(shift % 64);
  size_t length = x.length + limb_shift + 1;
  uint64_t *out = int_limbs(length);
  for (size_t i = 0; i < x.length; i++) {
    out[i + limb_shift] |= x.limbs[i] << bit_shift;
    if (bit_shift != 0) {
      out[i + limb_shift + 1] = x.limbs[i] >> (64 - bit_shift);
    }
  }
  gleam_value result = int_make(x.negative, out, length);
  free(out);
  return result;
}

gleam_value gleam_rt_int_shift_right(gleam_value a, int64_t shift) {
  if (shift == INT64_MIN) {
    /* -shift overflows: shift left by at least as much, which panics unless
     * `a` is 0. */
    return gleam_rt_int_shift_left(a, INT64_MAX);
  }
  return gleam_rt_int_shift_left(a, -shift);
}

static const char int_digit_chars[] = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";

/* The value of a digit in bases up to 36 (letters in either case), or 36
 * when the character is not one. */
static unsigned int_digit_value(unsigned char c) {
  if (c >= '0' && c <= '9') {
    return c - '0';
  }
  if (c >= 'A' && c <= 'Z') {
    return c - 'A' + 10u;
  }
  if (c >= 'a' && c <= 'z') {
    return c - 'a' + 10u;
  }
  return 36;
}

/* The number of digits `*digits` in base `base` whose largest value fits a
 * limb, and `base^*digits`, or 0 when that is 2^64. */
static uint64_t int_chunk(unsigned base, unsigned *digits) {
  uint64_t scale = 1;
  unsigned count = 0;
  while (scale <= UINT64_MAX / base) {
    scale *= base;
    count++;
  }
  *digits = count;
  return scale;
}

gleam_value gleam_rt_int_from_base_string(const char *text, size_t length, unsigned base) {
  if (base < 2 || base > 36) {
    return 0;
  }
  size_t i = 0;
  int negative = 0;
  if (length > 0 && (text[0] == '-' || text[0] == '+')) {
    negative = text[0] == '-';
    i = 1;
  }
  if (i == length) {
    return 0;
  }
  for (size_t j = i; j < length; j++) {
    if (int_digit_value((unsigned char)text[j]) >= base) {
      return 0;
    }
  }
  unsigned chunk_digits;
  (void)int_chunk(base, &chunk_digits);
  /* Each chunk of digits adds at most a limb. */
  size_t capacity = (length - i) / chunk_digits + 2;
  uint64_t *magnitude = int_limbs(capacity);
  size_t magnitude_length = 0;
  while (i < length) {
    /* magnitude = magnitude * base^count + the next `count` digits */
    size_t count = length - i < chunk_digits ? length - i : chunk_digits;
    uint64_t chunk = 0, scale = 1;
    for (size_t j = 0; j < count; j++) {
      chunk = chunk * base + int_digit_value((unsigned char)text[i + j]);
      scale *= base;
    }
    i += count;
    uint64_t carry = chunk;
    for (size_t j = 0; j < magnitude_length; j++) {
      int_u128 t = (int_u128)magnitude[j] * scale + carry;
      magnitude[j] = (uint64_t)t;
      carry = (uint64_t)(t >> 64);
    }
    if (carry != 0) {
      magnitude[magnitude_length++] = carry;
    }
  }
  gleam_value result = int_make(negative, magnitude, magnitude_length);
  free(magnitude);
  return result;
}

gleam_value gleam_rt_int_to_base_string(gleam_value value, unsigned base) {
  if (base == 10 || base < 2 || base > 36) {
    return gleam_rt_int_to_string(value);
  }
  int_view x;
  int_view_of(value, &x);
  if (x.length == 0) {
    return gleam_string("0");
  }
  /* At most 64 digits per limb (base 2) and a sign, written backwards from
   * the end. */
  size_t capacity = x.length * 64 + 1;
  char *text = (char *)malloc(capacity);
  if (text == NULL) {
    int_out_of_memory();
  }
  size_t at = capacity;
  if ((base & (base - 1)) == 0) {
    /* A power of two: each digit is `width` bits of the magnitude. */
    unsigned width = (unsigned)__builtin_ctz(base);
    uint64_t bits = mag_bit_length(x.limbs, x.length);
    for (uint64_t position = 0; position < bits; position += width) {
      size_t limb = (size_t)(position / 64);
      unsigned shift = (unsigned)(position % 64);
      uint64_t digit = x.limbs[limb] >> shift;
      if (shift + width > 64 && limb + 1 < x.length) {
        digit |= x.limbs[limb + 1] << (64 - shift);
      }
      text[--at] = int_digit_chars[digit & (base - 1)];
    }
  } else {
    /* Divide by the largest power of the base in a limb, repeatedly. */
    unsigned chunk_digits;
    uint64_t chunk_scale = int_chunk(base, &chunk_digits);
    uint64_t *magnitude = int_limbs(x.length);
    memcpy(magnitude, x.limbs, sizeof(uint64_t) * x.length);
    size_t magnitude_length = x.length;
    while (magnitude_length > 0) {
      uint64_t chunk = mag_divide_limb(magnitude, magnitude_length, chunk_scale);
      while (magnitude_length > 0 && magnitude[magnitude_length - 1] == 0) {
        magnitude_length--;
      }
      /* Every chunk has `chunk_digits` digits, except the most significant
       * one, which has no leading zeros. */
      for (unsigned j = 0; j < chunk_digits && (magnitude_length > 0 || chunk != 0); j++) {
        text[--at] = int_digit_chars[chunk % base];
        chunk /= base;
      }
    }
    free(magnitude);
  }
  if (x.negative) {
    text[--at] = '-';
  }
  gleam_value string = gleam_string_new(text + at, capacity - at);
  free(text);
  return string;
}

int gleam_rt_int_to_double(gleam_value value, double *result) {
  if (gleam_is_immediate(value)) {
    *result = (double)((int64_t)value >> 1);
    return 1;
  }
  /* Erlang's `float/1` (big_to_double in erts/emulator/beam/big.c): Horner's
   * rule on the 64-bit limbs, rounding at each step. That is not always
   * correctly rounded (it can be one unit in the last place off), but it is
   * what Erlang gives. */
  const uint64_t *limbs = gleam_bigint_limbs(value);
  double x = 0.0;
  for (size_t i = (size_t)gleam_bigint_length(value); i > 0; i--) {
    x = x * 18446744073709551616.0 + (double)limbs[i - 1];
  }
  if (!isfinite(x)) {
    return 0;
  }
  *result = gleam_bigint_negative(value) ? -x : x;
  return 1;
}

gleam_value gleam_rt_int_from_double(double x) {
  x = trunc(x);
  if (!isfinite(x)) {
    int_panic("gleam_rt_int_from_double", "A non-finite Float cannot be converted to an Int");
  }
  int negative = x < 0;
  double magnitude = fabs(x);
  if (magnitude < 18446744073709551616.0) {
    uint64_t limb = (uint64_t)magnitude;
    return int_make(negative, &limb, 1);
  }
  /* magnitude = mantissa * 2^(exponent - 64), where the mantissa's 53 bits
   * are at the top of a limb and exponent > 64 (at most 1024). */
  int exponent;
  double fraction = frexp(magnitude, &exponent);
  uint64_t mantissa = (uint64_t)ldexp(fraction, 64);
  unsigned shift = (unsigned)exponent - 64;
  size_t limb_shift = shift / 64;
  unsigned bit_shift = shift % 64;
  uint64_t limbs[1024 / 64 + 2] = {0};
  limbs[limb_shift] = mantissa << bit_shift;
  limbs[limb_shift + 1] = bit_shift == 0 ? 0 : mantissa >> (64 - bit_shift);
  return int_make(negative, limbs, limb_shift + 2);
}
