/* `gleam/bit_array` externals, with the semantics of the Erlang target's
 * (`binary:part`, `list_to_bitstring`, `base64`, `binary:encode_hex`, ...).
 * Arguments are borrowed, results owned. See "Bit arrays" in
 * docs/native-backend.md for the layout. */
#include "gleam_rt.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static void *checked_malloc(size_t size) {
  void *memory = malloc(size == 0 ? 1 : size);
  if (memory == NULL) {
    fputs("error: out of memory\n", stderr);
    abort();
  }
  return memory;
}

/* The bytes of a bit array, padded with zero bits to whole bytes, in
 * `(length + 7) / 8` contiguous bytes: its own data when it is byte aligned
 * and a whole number of bytes, else a copy in `*copy` (to free; NULL
 * otherwise). */
static const uint8_t *padded_bytes(gleam_value bits, uint8_t **copy) {
  uint64_t length = gleam_bits_length(bits);
  *copy = NULL;
  if (gleam_bits_offset(bits) == 0 && length % 8 == 0) {
    return gleam_bits_data(bits);
  }
  size_t count = (size_t)((length + 7) / 8);
  uint8_t *bytes = checked_malloc(count);
  for (size_t i = 0; i < count; i++) {
    bytes[i] = gleam_bits_byte(bits, i);
  }
  *copy = bytes;
  return bytes;
}

/* Strings of at most this many bytes are copied by `from_string`, like
 * short slices (`gleam_rt_bits_slice`). */
#define FROM_STRING_COPY_MAX_BYTES 64

/* The UTF-8 bytes of a string. Constant time for a long string: a slice
 * object (count 1) whose bytes are the string's, holding a reference to the
 * STRING (see "Bit arrays" in docs/native-backend.md). */
gleam_value gleam_stdlib_bit_array_from_string(gleam_value string) {
  size_t length = gleam_string_length(string);
  const uint8_t *data = (const uint8_t *)gleam_string_data(string);
  if (length <= FROM_STRING_COPY_MAX_BYTES) {
    return gleam_bits_new(data, (uint64_t)length * 8);
  }
  gleam_header *slice = gleam_object_alloc(GLEAM_KIND_BITS, 0, 1, 24);
  uint64_t bit_length = (uint64_t)length * 8;
  gleam_value owner = gleam_dup(string);
  memcpy((char *)slice + 8, &bit_length, sizeof(bit_length));
  memcpy((char *)slice + 16, &data, sizeof(data));
  memcpy((char *)slice + 24, &owner, sizeof(owner));
  return gleam_from_pointer(slice);
}

/* The bytes of a bit array of valid UTF-8 as a String: the string itself
 * when the bit array is `from_string` of all of it, else a copy. */
gleam_value gleam_stdlib_bit_array_unsafe_to_string(gleam_value bits) {
  gleam_header *header = gleam_header_of(bits);
  uint64_t length = gleam_bits_length(bits) / 8;
  if (header->count == 1) {
    gleam_value owner;
    memcpy(&owner, (char *)header + 24, sizeof(owner));
    if (gleam_header_of(owner)->kind == GLEAM_KIND_STRING &&
        gleam_bits_data(bits) == (const uint8_t *)gleam_string_data(owner) &&
        length == gleam_string_length(owner)) {
      return gleam_dup(owner);
    }
  }
  uint8_t *copy;
  const uint8_t *bytes = padded_bytes(bits, &copy);
  gleam_value string = gleam_string_new((const char *)bytes, (size_t)length);
  free(copy);
  return string;
}

gleam_value gleam_stdlib_bit_array_bit_size(gleam_value bits) {
  return gleam_rt_int_from_u64(gleam_bits_length(bits));
}

/* Erlang's `byte_size`: partial bytes count. */
gleam_value gleam_stdlib_bit_array_byte_size(gleam_value bits) {
  return gleam_rt_int_from_u64((gleam_bits_length(bits) + 7) / 8);
}

/* `binary:part(Bits, Position, Length)` in bytes: a negative length takes
 * the bytes before the position. Only for whole bytes. Constant time: a
 * long slice shares the bytes (`gleam_rt_bits_slice`). */
gleam_value gleam_stdlib_bit_array_slice(gleam_value bits, gleam_value position,
                                         gleam_value length) {
  uint64_t bit_length = gleam_bits_length(bits);
  int position_fits, length_fits;
  int64_t start = gleam_int_to_i64(position, &position_fits);
  int64_t count = gleam_int_to_i64(length, &length_fits);
  /* Bit array lengths are far below 2^63 bytes. */
  int64_t size = (int64_t)(bit_length / 8);
  if (bit_length % 8 != 0 || !position_fits || !length_fits || start < 0 || start > size) {
    return gleam_error(GLEAM_NIL);
  }
  if (count >= 0) {
    if (count > size - start) {
      return gleam_error(GLEAM_NIL);
    }
  } else {
    if (count < -start) {
      return gleam_error(GLEAM_NIL);
    }
    start += count;
    count = -count;
  }
  return gleam_ok(gleam_rt_bits_slice(bits, (uint64_t)start * 8, (uint64_t)count * 8));
}

/* The length of the valid UTF-8 sequence at `bytes`, or 0: like Erlang, no
 * overlong encodings, surrogates or code points above U+10FFFF. */
static size_t utf8_sequence(const uint8_t *bytes, size_t length) {
  uint8_t first = bytes[0];
  size_t size;
  uint32_t value, minimum;
  if (first < 0x80) {
    return 1;
  } else if ((first & 0xE0) == 0xC0) {
    size = 2;
    value = first & 0x1Fu;
    minimum = 0x80;
  } else if ((first & 0xF0) == 0xE0) {
    size = 3;
    value = first & 0x0Fu;
    minimum = 0x800;
  } else if ((first & 0xF8) == 0xF0) {
    size = 4;
    value = first & 0x07u;
    minimum = 0x10000;
  } else {
    return 0;
  }
  if (size > length) {
    return 0;
  }
  for (size_t i = 1; i < size; i++) {
    if ((bytes[i] & 0xC0) != 0x80) {
      return 0;
    }
    value = (value << 6) | (bytes[i] & 0x3Fu);
  }
  if (value < minimum || value > 0x10FFFF || (value >= 0xD800 && value <= 0xDFFF)) {
    return 0;
  }
  return size;
}

/* Whether a bit array of whole bytes is valid UTF-8 (`false` for a partial
 * byte, as on Erlang). */
gleam_value gleam_stdlib_bit_array_is_utf8(gleam_value bits) {
  if (gleam_bits_length(bits) % 8 != 0) {
    return GLEAM_FALSE;
  }
  uint8_t *copy;
  const uint8_t *bytes = padded_bytes(bits, &copy);
  size_t length = (size_t)(gleam_bits_length(bits) / 8);
  int valid = 1;
  for (size_t i = 0; i < length;) {
    if (bytes[i] < 0x80) {
      i++;
      continue;
    }
    size_t size = utf8_sequence(bytes + i, length - i);
    if (size == 0) {
      valid = 0;
      break;
    }
    i += size;
  }
  free(copy);
  return gleam_bool(valid);
}

/* `list_to_bitstring`: the bit arrays of a list one after the other, at any
 * bit lengths. */
gleam_value gleam_stdlib_bit_array_concat(gleam_value list) {
  uint64_t total = 0;
  for (gleam_value cell = list; !gleam_list_is_empty(cell); cell = gleam_list_tail(cell)) {
    total += gleam_bits_length(gleam_list_head(cell));
  }
  if (!gleam_list_is_empty(list) && gleam_list_is_empty(gleam_list_tail(list))) {
    return gleam_dup(gleam_list_head(list));
  }
  gleam_value result = gleam_bits_alloc(total);
  uint64_t cursor = 0;
  for (gleam_value cell = list; !gleam_list_is_empty(cell); cell = gleam_list_tail(cell)) {
    gleam_value bits = gleam_list_head(cell);
    uint64_t length = gleam_bits_length(bits);
    gleam_rt_bits_put_bits(result, cursor, bits, length);
    cursor += length;
  }
  return result;
}

static const char base64_alphabet[] =
    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/* `base64:encode(Bytes, #{padding => Padding})` of the bit array padded
 * with zero bits to whole bytes. */
gleam_value gleam_stdlib_bit_array_base64_encode(gleam_value bits, gleam_value padding) {
  uint8_t *copy;
  const uint8_t *bytes = padded_bytes(bits, &copy);
  size_t length = (size_t)((gleam_bits_length(bits) + 7) / 8);
  char *text = checked_malloc((length + 2) / 3 * 4);
  size_t at = 0;
  size_t i = 0;
  for (; i + 3 <= length; i += 3) {
    uint32_t group = (uint32_t)bytes[i] << 16 | (uint32_t)bytes[i + 1] << 8 | bytes[i + 2];
    text[at++] = base64_alphabet[group >> 18];
    text[at++] = base64_alphabet[(group >> 12) & 63];
    text[at++] = base64_alphabet[(group >> 6) & 63];
    text[at++] = base64_alphabet[group & 63];
  }
  if (i < length) {
    int two = i + 1 < length;
    uint32_t group = (uint32_t)bytes[i] << 16 | (two ? (uint32_t)bytes[i + 1] << 8 : 0);
    text[at++] = base64_alphabet[group >> 18];
    text[at++] = base64_alphabet[(group >> 12) & 63];
    if (two) {
      text[at++] = base64_alphabet[(group >> 6) & 63];
    }
    if (gleam_bool_value(padding)) {
      text[at++] = '=';
      if (!two) {
        text[at++] = '=';
      }
    }
  }
  free(copy);
  gleam_value string = gleam_string_new(text, at);
  free(text);
  return string;
}

/* Values of base 64 characters: 0 to 63, or one of these. */
enum { BASE64_BAD = 64, BASE64_SPACE = 65, BASE64_PAD = 66 };

static unsigned base64_value(unsigned char c) {
  if (c >= 'A' && c <= 'Z') {
    return c - 'A';
  }
  if (c >= 'a' && c <= 'z') {
    return c - 'a' + 26u;
  }
  if (c >= '0' && c <= '9') {
    return c - '0' + 52u;
  }
  switch (c) {
  case '+':
    return 62;
  case '/':
    return 63;
  case '=':
    return BASE64_PAD;
  case ' ':
  case '\t':
  case '\r':
  case '\n':
    return BASE64_SPACE;
  default:
    return BASE64_BAD;
  }
}

/* `base64:decode/1`: the standard alphabet, whitespace (space, tab, CR, LF)
 * ignored anywhere, groups of four characters, the last of which may end in
 * `==` or `=` (then only whitespace may follow); the unused bits of a
 * padded group are ignored. */
gleam_value gleam_stdlib_bit_array_decode64(gleam_value string) {
  const unsigned char *text = (const unsigned char *)gleam_string_data(string);
  size_t length = gleam_string_length(string);
  uint8_t *bytes = checked_malloc(length / 4 * 3 + 3);
  size_t at = 0;
  unsigned group[4];
  unsigned filled = 0;
  int finished = 0; /* a padded group was read */
  int valid = 1;
  for (size_t i = 0; i < length && valid; i++) {
    unsigned value = base64_value(text[i]);
    if (value == BASE64_SPACE) {
      continue;
    }
    if (finished || value == BASE64_BAD) {
      valid = 0;
      break;
    }
    if (value == BASE64_PAD) {
      /* `=` only as the fourth character, or the third and fourth. */
      if (filled < 2) {
        valid = 0;
        break;
      }
    } else if (filled == 3 && group[2] == BASE64_PAD) {
      valid = 0; /* `xx=y` */
      break;
    }
    group[filled++] = value;
    if (filled < 4) {
      continue;
    }
    filled = 0;
    uint32_t bits = group[0] << 18 | group[1] << 12;
    bytes[at++] = (uint8_t)(bits >> 16);
    if (group[3] == BASE64_PAD) {
      if (group[2] != BASE64_PAD) {
        bits |= group[2] << 6;
        bytes[at++] = (uint8_t)(bits >> 8);
      }
      finished = 1;
    } else {
      bits |= group[2] << 6 | group[3];
      bytes[at++] = (uint8_t)(bits >> 8);
      bytes[at++] = (uint8_t)bits;
    }
  }
  gleam_value result = valid && filled == 0 ? gleam_ok(gleam_bits_new(bytes, (uint64_t)at * 8))
                                            : gleam_error(GLEAM_NIL);
  free(bytes);
  return result;
}

/* `binary:encode_hex`: uppercase, of the bit array padded to whole bytes. */
gleam_value gleam_stdlib_bit_array_base16_encode(gleam_value bits) {
  static const char digits[] = "0123456789ABCDEF";
  uint8_t *copy;
  const uint8_t *bytes = padded_bytes(bits, &copy);
  size_t length = (size_t)((gleam_bits_length(bits) + 7) / 8);
  char *text = checked_malloc(length * 2);
  for (size_t i = 0; i < length; i++) {
    text[2 * i] = digits[bytes[i] >> 4];
    text[2 * i + 1] = digits[bytes[i] & 15];
  }
  free(copy);
  gleam_value string = gleam_string_new(text, length * 2);
  free(text);
  return string;
}

static int hex_value(unsigned char c) {
  if (c >= '0' && c <= '9') {
    return c - '0';
  }
  if (c >= 'A' && c <= 'F') {
    return c - 'A' + 10;
  }
  if (c >= 'a' && c <= 'f') {
    return c - 'a' + 10;
  }
  return -1;
}

/* `binary:decode_hex`: pairs of hexadecimal digits in either case. */
gleam_value gleam_stdlib_bit_array_base16_decode(gleam_value string) {
  const unsigned char *text = (const unsigned char *)gleam_string_data(string);
  size_t length = gleam_string_length(string);
  if (length % 2 != 0) {
    return gleam_error(GLEAM_NIL);
  }
  gleam_value bits = gleam_bits_alloc((uint64_t)length / 2 * 8);
  uint8_t *bytes = gleam_bits_bytes(bits);
  for (size_t i = 0; i < length; i += 2) {
    int high = hex_value(text[i]);
    int low = hex_value(text[i + 1]);
    if (high < 0 || low < 0) {
      gleam_drop(bits);
      return gleam_error(GLEAM_NIL);
    }
    bytes[i / 2] = (uint8_t)(high << 4 | low);
  }
  return gleam_ok(bits);
}

/* `<<Int:Size>> = Bits, {Int, Size}`: the bits as an unsigned big endian
 * Int, and their number. */
gleam_value gleam_stdlib_bit_array_bit_array_to_int_and_size(gleam_value bits) {
  uint64_t length = gleam_bits_length(bits);
  return gleam_tuple2(gleam_rt_bits_read_int(bits, 0, length, 0), gleam_rt_int_from_u64(length));
}
