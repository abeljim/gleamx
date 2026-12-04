/* Bit arrays. See "Bit arrays" in docs/native-backend.md and gleam_rt.h.
 *
 * Generated code builds a bit array with `gleam_rt_bits_alloc` and the
 * `gleam_rt_bits_put_*` functions, and pattern matching reads it with
 * `gleam_rt_bits_read_*`, `gleam_rt_bits_slice`, `gleam_rt_bits_matches` and
 * `gleam_rt_bits_codepoint_length`.
 * Every argument and result is a 64-bit integer (a word, a raw count of bits,
 * flags or a pointer), so the code generator declares them all alike.
 *
 * Bit `i` of a bit array is bit `7 - (offset + i) % 8` of byte
 * `(offset + i) / 8` of its data, where `offset` is the header's tag.
 * Generated code only reads within the bit array (its pattern tests check
 * the sizes first). The semantics are those of the Erlang target; the NIR
 * interpreter (`native/bits.rs`) implements the same ones.
 *
 * Ints of any size are written and read through their two's complement
 * (`int_twos` and `int_from_twos` from gleam_rt_int.c, which comes before
 * this file in the runtime).
 */
#include "gleam_rt.h"

#include <math.h>
#include <stdlib.h>
#include <string.h>

/* Slices of at most this many bits are copied; longer ones share the bytes
 * of the bit array they are taken from. `native::bits::COPY_MAX_BITS`. */
#define BITS_COPY_MAX_BITS 512

/* Flags of the put and read functions. */
#define BITS_LITTLE 1u
#define BITS_SIGNED 8u
#define BITS_ENCODING(flags) (((flags) >> 1) & 3u) /* 0 UTF-8, 1 UTF-16, 2 UTF-32 */

static const uint8_t *bits_data(gleam_value bits) { return gleam_bits_data(bits); }

/* The position of the first bit in the data. */
static uint64_t bits_start(gleam_value bits) { return gleam_bits_offset(bits); }

/* The bytes of a bit array being built. */
static uint8_t *flat_data(gleam_value bits) { return gleam_bits_bytes(bits); }

/* `count` (at most 64) bits at bit `position` of `data`, most significant
 * first. */
static uint64_t get_bits(const uint8_t *data, uint64_t position, unsigned count) {
  uint64_t value = 0;
  while (count > 0) {
    unsigned available = 8 - (unsigned)(position & 7);
    unsigned take = count < available ? count : available;
    unsigned byte = data[position >> 3];
    unsigned chunk = (byte >> (available - take)) & ((1u << take) - 1);
    value = (value << take) | chunk;
    position += take;
    count -= take;
  }
  return value;
}

/* Writes the `count` (at most 64) low bits of `value` at bit `position` of
 * `data`, most significant first. */
static void put_bits(uint8_t *data, uint64_t position, uint64_t value, unsigned count) {
  while (count > 0) {
    unsigned available = 8 - (unsigned)(position & 7);
    unsigned take = count < available ? count : available;
    unsigned chunk = (unsigned)(value >> (count - take)) & ((1u << take) - 1);
    unsigned shift = available - take;
    unsigned mask = ((1u << take) - 1) << shift;
    uint8_t *byte = &data[position >> 3];
    *byte = (uint8_t)((*byte & ~mask) | (chunk << shift));
    position += take;
    count -= take;
  }
}

/* Copies `count` bits from bit `from` of `source` to bit `to` of `target`. */
static void copy_bits(uint8_t *target, uint64_t to, const uint8_t *source, uint64_t from,
                      uint64_t count) {
  if ((to & 7) == 0 && (from & 7) == 0) {
    uint64_t whole = count / 8;
    if (whole != 0) {
      memcpy(target + to / 8, source + from / 8, (size_t)whole);
    }
    unsigned rest = (unsigned)(count % 8);
    if (rest != 0) {
      put_bits(target, to + whole * 8, get_bits(source, from + whole * 8, rest), rest);
    }
    return;
  }
  while (count > 0) {
    unsigned take = count < 56 ? (unsigned)count : 56;
    put_bits(target, to, get_bits(source, from, take), take);
    to += take;
    from += take;
    count -= take;
  }
}

/* Whether `count` bits at `a_from` of `a` equal those at `b_from` of `b`. */
static int bits_range_equal(const uint8_t *a, uint64_t a_from, const uint8_t *b, uint64_t b_from,
                            uint64_t count) {
  if ((a_from & 7) == 0 && (b_from & 7) == 0) {
    uint64_t whole = count / 8;
    if (whole != 0 && memcmp(a + a_from / 8, b + b_from / 8, (size_t)whole) != 0) {
      return 0;
    }
    unsigned rest = (unsigned)(count % 8);
    return rest == 0 ||
           get_bits(a, a_from + whole * 8, rest) == get_bits(b, b_from + whole * 8, rest);
  }
  while (count > 0) {
    unsigned take = count < 56 ? (unsigned)count : 56;
    if (get_bits(a, a_from, take) != get_bits(b, b_from, take)) {
      return 0;
    }
    a_from += take;
    b_from += take;
    count -= take;
  }
  return 1;
}

/* --- Objects ------------------------------------------------------------ */

gleam_value gleam_rt_bits_alloc(uint64_t bit_length) {
  return gleam_bits_alloc(bit_length);
}

gleam_value gleam_rt_bits_slice(gleam_value bits, uint64_t offset, uint64_t length) {
  if (offset == 0 && length == gleam_bits_length(bits)) {
    return gleam_dup(bits);
  }
  const uint8_t *data = bits_data(bits);
  uint64_t start = bits_start(bits) + offset;
  if (length <= BITS_COPY_MAX_BITS) {
    gleam_value copy = gleam_bits_alloc(length);
    copy_bits(flat_data(copy), 0, data, start, length);
    return copy;
  }
  gleam_header *header = gleam_header_of(bits);
  gleam_value owner = bits;
  if (header->count == 1) {
    memcpy(&owner, (char *)header + 24, sizeof(owner));
  }
  gleam_dup(owner);
  gleam_header *slice = gleam_object_alloc(GLEAM_KIND_BITS, (uint16_t)(start & 7), 1, 24);
  const uint8_t *slice_data = data + start / 8;
  memcpy((char *)slice + 8, &length, sizeof(length));
  memcpy((char *)slice + 16, &slice_data, sizeof(slice_data));
  memcpy((char *)slice + 24, &owner, sizeof(owner));
  return gleam_from_pointer(slice);
}

int gleam_rt_bits_equal(gleam_value a, gleam_value b) {
  uint64_t length = gleam_bits_length(a);
  return length == gleam_bits_length(b) &&
         bits_range_equal(bits_data(a), bits_start(a), bits_data(b), bits_start(b), length);
}

gleam_value gleam_rt_bits_matches(gleam_value bits, uint64_t offset, uint64_t expected,
                                  uint64_t count) {
  const uint8_t *expected_bytes = (const uint8_t *)(uintptr_t)expected;
  return gleam_bool(
      bits_range_equal(bits_data(bits), bits_start(bits) + offset, expected_bytes, 0, count));
}

/* --- Integers ----------------------------------------------------------- */

/* Byte `index` (0 = least significant) of a two's complement. */
static unsigned int_byte(const int_twos *n, uint64_t index) {
  return (unsigned)(int_twos_limb(n, index / 8) >> (8 * (index % 8))) & 0xFF;
}

/* Writes `n` truncated (or sign extended) to `size` bits. Little endian puts
 * the least significant byte first and the `size % 8` most significant bits
 * last, as on Erlang. */
static void put_int(uint8_t *data, uint64_t position, const int_twos *n, uint64_t size,
                    int little) {
  uint64_t whole = size / 8;
  unsigned rest = (unsigned)(size % 8);
  if (!little && size <= 64) {
    put_bits(data, position, int_twos_limb(n, 0), (unsigned)size);
    return;
  }
  if (little) {
    for (uint64_t i = 0; i < whole; i++) {
      put_bits(data, position + 8 * i, int_byte(n, i), 8);
    }
    if (rest != 0) {
      put_bits(data, position + 8 * whole, int_byte(n, whole), rest);
    }
    return;
  }
  if (rest != 0) {
    put_bits(data, position, int_byte(n, whole), rest);
    position += rest;
  }
  for (uint64_t i = whole; i > 0; i--) {
    put_bits(data, position, int_byte(n, i - 1), 8);
    position += 8;
  }
}

/* `put_int` of a 64-bit integer. */
static void put_i64(uint8_t *data, uint64_t position, int64_t n, uint64_t size, int little) {
  int_twos twos;
  twos.small = (uint64_t)n;
  twos.limbs = &twos.small;
  twos.length = 1;
  twos.fill = n < 0 ? ~(uint64_t)0 : 0;
  twos.owned = NULL;
  put_int(data, position, &twos, size, little);
}

gleam_value gleam_rt_bits_put_int(gleam_value bits, uint64_t cursor, gleam_value value,
                                  int64_t size, uint64_t flags) {
  if (size > 0) {
    int_twos twos;
    int_twos_of(value, &twos);
    put_int(flat_data(bits), cursor, &twos, (uint64_t)size, flags & BITS_LITTLE);
    int_twos_free(&twos);
  }
  return GLEAM_NIL;
}

/* The position of the bit of weight 2^index of an integer of `size` bits
 * at `position` (see `put_int`). */
static uint64_t int_bit_position(uint64_t position, uint64_t size, uint64_t index, int little) {
  if (!little) {
    return position + size - 1 - index;
  }
  uint64_t whole = size / 8;
  uint64_t byte = index / 8;
  if (byte < whole) {
    return position + byte * 8 + 7 - index % 8;
  }
  return position + whole * 8 + size % 8 - 1 - index % 8;
}

/* The `size` (at most 64) bits at `position` as an unsigned integer. */
static uint64_t get_uint(const uint8_t *data, uint64_t position, unsigned size, int little) {
  if (!little) {
    return get_bits(data, position, size);
  }
  uint64_t value = 0;
  unsigned whole = size / 8;
  for (unsigned i = 0; i < whole; i++) {
    value |= get_bits(data, position + 8 * i, 8) << (8 * i);
  }
  unsigned rest = size % 8;
  if (rest != 0) {
    value |= get_bits(data, position + 8 * whole, rest) << (8 * whole);
  }
  return value;
}

/* The Int of `size` bits at `offset`: a BIGINT when it is outside the fixnum
 * range. */
gleam_value gleam_rt_bits_read_int(gleam_value bits, uint64_t offset, uint64_t size,
                                   uint64_t flags) {
  const uint8_t *data = bits_data(bits);
  uint64_t position = bits_start(bits) + offset;
  int little = flags & BITS_LITTLE;
  int is_signed = (flags & BITS_SIGNED) != 0;
  if (size == 0) {
    return gleam_int(0);
  }
  if (size <= 64) {
    uint64_t value = get_uint(data, position, (unsigned)size, little);
    if (!is_signed) {
      return value > (uint64_t)GLEAM_FIXNUM_MAX ? gleam_rt_int_from_u64(value)
                                                : gleam_int((int64_t)value);
    }
    if (size < 64 && (value >> (size - 1)) & 1) {
      value |= ~(uint64_t)0 << size;
    }
    return gleam_int((int64_t)value);
  }
  /* Wider: collect the two's complement in limbs, sign extended. */
  size_t count = (size_t)((size + 63) / 64);
  uint64_t *limbs = int_limbs(count);
  for (uint64_t index = 0; index < size; index++) {
    uint64_t at = int_bit_position(position, size, index, little);
    uint64_t bit = (data[at >> 3] >> (7 - (at & 7))) & 1;
    limbs[index / 64] |= bit << (index % 64);
  }
  int negative = is_signed && ((limbs[(size - 1) / 64] >> ((size - 1) % 64)) & 1);
  if (negative && size % 64 != 0) {
    limbs[count - 1] |= ~(uint64_t)0 << (size % 64);
  }
  gleam_value result = int_from_twos(limbs, count, negative);
  free(limbs);
  return result;
}

/* --- Floats ------------------------------------------------------------- */

/* The IEEE 754 half precision bits nearest to `x` (ties to even). */
static uint64_t f64_to_f16(double x) {
  uint64_t bits;
  memcpy(&bits, &x, sizeof(bits));
  uint64_t sign = (bits >> 48) & 0x8000;
  int64_t exponent = (int64_t)((bits >> 52) & 0x7FF);
  uint64_t mantissa = bits & (((uint64_t)1 << 52) - 1);
  if (exponent == 0x7FF) {
    return sign | 0x7C00 | (mantissa != 0 ? 0x200 : 0);
  }
  int64_t half_exponent = exponent - 1023 + 15;
  if (half_exponent >= 31) {
    return sign | 0x7C00;
  }
  uint64_t significand, base;
  unsigned shift;
  if (half_exponent <= 0) {
    if (exponent == 0) {
      return sign;
    }
    shift = 42 + (unsigned)(1 - half_exponent);
    if (shift > 63) {
      return sign;
    }
    significand = mantissa | ((uint64_t)1 << 52);
    base = 0;
  } else {
    shift = 42;
    significand = mantissa;
    base = (uint64_t)half_exponent << 10;
  }
  uint64_t half = significand >> shift;
  uint64_t rest = significand & (((uint64_t)1 << shift) - 1);
  uint64_t halfway = (uint64_t)1 << (shift - 1);
  if (rest > halfway || (rest == halfway && (half & 1))) {
    half++;
  }
  uint64_t result = base + half;
  return result >= 0x7C00 ? (sign | 0x7C00) : (sign | result);
}

static double f16_to_f64(uint64_t bits) {
  double sign = (bits & 0x8000) ? -1.0 : 1.0;
  int exponent = (int)(bits >> 10) & 0x1F;
  double mantissa = (double)(bits & 0x3FF);
  if (exponent == 0) {
    return sign * ldexp(mantissa, -24);
  }
  if (exponent == 31) {
    return mantissa == 0 ? sign * INFINITY : NAN;
  }
  return sign * ldexp(1024.0 + mantissa, exponent - 25);
}

/* `value` is an unboxed Float: the bits of the double. */
gleam_value gleam_rt_bits_put_float(gleam_value bits, uint64_t cursor, uint64_t value,
                                    int64_t size, uint64_t flags) {
  double x;
  memcpy(&x, &value, sizeof(x));
  uint64_t raw;
  if (size == 16) {
    raw = f64_to_f16(x);
  } else if (size == 32) {
    float single = (float)x;
    uint32_t single_bits;
    memcpy(&single_bits, &single, sizeof(single_bits));
    raw = single_bits;
  } else {
    memcpy(&raw, &x, sizeof(raw));
  }
  put_i64(flat_data(bits), cursor, (int64_t)raw, (uint64_t)size, flags & BITS_LITTLE);
  return GLEAM_NIL;
}

/* Whether `size` is a float size, and if so the float of `size` bits. */
static int read_float(gleam_value bits, uint64_t offset, uint64_t size, uint64_t flags,
                      double *result) {
  if (size != 16 && size != 32 && size != 64) {
    return 0;
  }
  uint64_t raw =
      get_uint(bits_data(bits), bits_start(bits) + offset, (unsigned)size, flags & BITS_LITTLE);
  if (size == 16) {
    *result = f16_to_f64(raw);
  } else if (size == 32) {
    uint32_t single_bits = (uint32_t)raw;
    float single;
    memcpy(&single, &single_bits, sizeof(single));
    *result = single;
  } else {
    memcpy(result, &raw, sizeof(*result));
  }
  return 1;
}

/* Returns an unboxed Float: the bits of the double. */
uint64_t gleam_rt_bits_read_float(gleam_value bits, uint64_t offset, uint64_t size,
                                  uint64_t flags) {
  double x = 0.0;
  (void)read_float(bits, offset, size, flags, &x);
  uint64_t result;
  memcpy(&result, &x, sizeof(result));
  return result;
}

gleam_value gleam_rt_bits_is_finite_float(gleam_value bits, uint64_t offset, uint64_t size,
                                          uint64_t flags) {
  double x;
  if (!read_float(bits, offset, size, flags, &x)) {
    return GLEAM_FALSE;
  }
  return gleam_bool(isfinite(x));
}

/* --- Bits, strings and code points --------------------------------------- */

gleam_value gleam_rt_bits_put_bits(gleam_value bits, uint64_t cursor, gleam_value source,
                                   uint64_t count) {
  copy_bits(flat_data(bits), cursor, bits_data(source), bits_start(source), count);
  return GLEAM_NIL;
}

gleam_value gleam_rt_bits_put_bytes(gleam_value bits, uint64_t cursor, uint64_t bytes,
                                    uint64_t count) {
  copy_bits(flat_data(bits), cursor, (const uint8_t *)(uintptr_t)bytes, 0, count);
  return GLEAM_NIL;
}

/* The bits of a code point in an encoding. */
static uint64_t codepoint_bits(uint32_t codepoint, unsigned encoding) {
  switch (encoding) {
  case 0:
    return codepoint < 0x80 ? 8 : codepoint < 0x800 ? 16 : codepoint < 0x10000 ? 24 : 32;
  case 1:
    return codepoint < 0x10000 ? 16 : 32;
  default:
    return 32;
  }
}

/* Writes a code point, returning its number of bits. */
static uint64_t put_codepoint(uint8_t *data, uint64_t position, uint32_t codepoint,
                              uint64_t flags) {
  int little = flags & BITS_LITTLE;
  switch (BITS_ENCODING(flags)) {
  case 0:
    if (codepoint < 0x80) {
      put_bits(data, position, codepoint, 8);
      return 8;
    } else if (codepoint < 0x800) {
      put_bits(data, position, 0xC0 | (codepoint >> 6), 8);
      put_bits(data, position + 8, 0x80 | (codepoint & 0x3F), 8);
      return 16;
    } else if (codepoint < 0x10000) {
      put_bits(data, position, 0xE0 | (codepoint >> 12), 8);
      put_bits(data, position + 8, 0x80 | ((codepoint >> 6) & 0x3F), 8);
      put_bits(data, position + 16, 0x80 | (codepoint & 0x3F), 8);
      return 24;
    }
    put_bits(data, position, 0xF0 | (codepoint >> 18), 8);
    put_bits(data, position + 8, 0x80 | ((codepoint >> 12) & 0x3F), 8);
    put_bits(data, position + 16, 0x80 | ((codepoint >> 6) & 0x3F), 8);
    put_bits(data, position + 24, 0x80 | (codepoint & 0x3F), 8);
    return 32;
  case 1:
    if (codepoint < 0x10000) {
      put_i64(data, position, codepoint, 16, little);
      return 16;
    }
    codepoint -= 0x10000;
    put_i64(data, position, 0xD800 | (codepoint >> 10), 16, little);
    put_i64(data, position + 16, 0xDC00 | (codepoint & 0x3FF), 16, little);
    return 32;
  default:
    put_i64(data, position, codepoint, 32, little);
    return 32;
  }
}

/* Decodes the UTF-8 code point at `*at` of a valid UTF-8 string. */
static uint32_t next_codepoint(const unsigned char *text, size_t *at) {
  uint32_t first = text[*at];
  size_t length = first < 0x80 ? 1 : first < 0xE0 ? 2 : first < 0xF0 ? 3 : 4;
  uint32_t codepoint = length == 1   ? first
                       : length == 2 ? first & 0x1F
                       : length == 3 ? first & 0x0F
                                     : first & 0x07;
  for (size_t i = 1; i < length; i++) {
    codepoint = (codepoint << 6) | (text[*at + i] & 0x3F);
  }
  *at += length;
  return codepoint;
}

uint64_t gleam_rt_bits_string_size(gleam_value string, uint64_t flags) {
  const unsigned char *text = (const unsigned char *)gleam_string_data(string);
  size_t length = gleam_string_length(string);
  unsigned encoding = BITS_ENCODING(flags);
  if (encoding == 0) {
    return (uint64_t)length * 8;
  }
  uint64_t bits = 0;
  for (size_t at = 0; at < length;) {
    bits += codepoint_bits(next_codepoint(text, &at), encoding);
  }
  return bits;
}

gleam_value gleam_rt_bits_put_string(gleam_value bits, uint64_t cursor, gleam_value string,
                                     uint64_t flags) {
  const unsigned char *text = (const unsigned char *)gleam_string_data(string);
  size_t length = gleam_string_length(string);
  if (BITS_ENCODING(flags) == 0) {
    copy_bits(flat_data(bits), cursor, text, 0, (uint64_t)length * 8);
    return GLEAM_NIL;
  }
  for (size_t at = 0; at < length;) {
    cursor += put_codepoint(flat_data(bits), cursor, next_codepoint(text, &at), flags);
  }
  return GLEAM_NIL;
}

uint64_t gleam_rt_bits_codepoint_size(gleam_value codepoint, uint64_t flags) {
  return codepoint_bits((uint32_t)gleam_int_value(codepoint), BITS_ENCODING(flags));
}

gleam_value gleam_rt_bits_put_codepoint(gleam_value bits, uint64_t cursor, gleam_value codepoint,
                                        uint64_t flags) {
  (void)put_codepoint(flat_data(bits), cursor, (uint32_t)gleam_int_value(codepoint), flags);
  return GLEAM_NIL;
}

/* --- Code points in patterns --------------------------------------------- */

/* The code point in the encoding of `flags` starting at bit `offset` of
 * `bits`, with its number of bits in `*length`, which is 0 when no valid one
 * starts there: Erlang's `utf8`, `utf16` and `utf32` segments reject too few
 * bits, overlong UTF-8, surrogates, values above U+10FFFF and unpaired UTF-16
 * surrogates. */
static uint32_t decode_codepoint(gleam_value bits, uint64_t offset, uint64_t flags,
                                 uint64_t *length) {
  const uint8_t *data = bits_data(bits);
  uint64_t start = bits_start(bits) + offset;
  uint64_t remaining = gleam_bits_length(bits) - offset;
  int little = flags & BITS_LITTLE;
  *length = 0;
  switch (BITS_ENCODING(flags)) {
  case 0: {
    if (remaining < 8) {
      return 0;
    }
    uint32_t first = (uint32_t)get_bits(data, start, 8);
    unsigned count;
    uint32_t codepoint, min;
    if (first < 0x80) {
      *length = 8;
      return first;
    } else if (first >= 0xC2 && first <= 0xDF) {
      count = 2, codepoint = first & 0x1F, min = 0x80;
    } else if (first >= 0xE0 && first <= 0xEF) {
      count = 3, codepoint = first & 0x0F, min = 0x800;
    } else if (first >= 0xF0 && first <= 0xF4) {
      count = 4, codepoint = first & 0x07, min = 0x10000;
    } else {
      return 0;
    }
    if (remaining < 8 * (uint64_t)count) {
      return 0;
    }
    for (unsigned i = 1; i < count; i++) {
      uint32_t byte = (uint32_t)get_bits(data, start + 8 * i, 8);
      if ((byte & 0xC0) != 0x80) {
        return 0;
      }
      codepoint = (codepoint << 6) | (byte & 0x3F);
    }
    if (codepoint < min || codepoint > 0x10FFFF || (codepoint >= 0xD800 && codepoint <= 0xDFFF)) {
      return 0;
    }
    *length = 8 * (uint64_t)count;
    return codepoint;
  }
  case 1: {
    if (remaining < 16) {
      return 0;
    }
    uint32_t high = (uint32_t)get_uint(data, start, 16, little);
    if (high < 0xD800 || high > 0xDFFF) {
      *length = 16;
      return high;
    }
    if (high > 0xDBFF || remaining < 32) {
      return 0;
    }
    uint32_t low = (uint32_t)get_uint(data, start + 16, 16, little);
    if (low < 0xDC00 || low > 0xDFFF) {
      return 0;
    }
    *length = 32;
    return (((high & 0x3FF) << 10) | (low & 0x3FF)) + 0x10000;
  }
  default: {
    if (remaining < 32) {
      return 0;
    }
    uint32_t codepoint = (uint32_t)get_uint(data, start, 32, little);
    if (codepoint > 0x10FFFF || (codepoint >= 0xD800 && codepoint <= 0xDFFF)) {
      return 0;
    }
    *length = 32;
    return codepoint;
  }
  }
}

gleam_value gleam_rt_bits_codepoint_length(gleam_value bits, uint64_t offset, uint64_t flags) {
  uint64_t length;
  (void)decode_codepoint(bits, offset, flags, &length);
  return gleam_int((int64_t)length);
}

gleam_value gleam_rt_bits_read_codepoint(gleam_value bits, uint64_t offset, uint64_t flags) {
  uint64_t length;
  return gleam_int((int64_t)decode_codepoint(bits, offset, flags, &length));
}
