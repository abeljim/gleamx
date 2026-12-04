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
