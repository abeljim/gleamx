/* The native externals of gale: parsing HTTP/1.1 request heads, finding
 * line ends, unmasking WebSocket frames and the WebSocket handshake's
 * accept key (SHA-1, with OpenSSL's libcrypto). Arguments are borrowed
 * and results owned. */
#include "gleam_rt.h"

#include <stdlib.h>
#include <string.h>

#include <openssl/evp.h>

/* The bytes of a bit array of whole bytes: its own, or a copy (in
 * `*copy`, to free) if they are not aligned. NULL if it is not whole
 * bytes. */
static const uint8_t *bytes_of(gleam_value bits, size_t *size, uint8_t **copy) {
  uint64_t length = gleam_bits_length(bits);
  *copy = NULL;
  if (length % 8 != 0) {
    return NULL;
  }
  *size = (size_t)(length / 8);
  if (gleam_bits_offset(bits) == 0) {
    return gleam_bits_data(bits);
  }
  *copy = (uint8_t *)malloc(*size == 0 ? 1 : *size);
  if (*copy == NULL) {
    abort();
  }
  for (size_t i = 0; i < *size; i++) {
    (*copy)[i] = gleam_bits_byte(bits, i);
  }
  return *copy;
}

/* --- Request heads: gale/internal/http.Parsed --------------------------------------- */

/* Parsed(method, target, minor_version, headers, size) (tag 0, 5 fields),
 * Incomplete (1), Malformed (2), TooLarge (3). */
#define INCOMPLETE gleam_nullary(1)
#define MALFORMED gleam_nullary(2)
#define TOO_LARGE gleam_nullary(3)

/* RFC 9110's token characters. */
static int is_token(uint8_t c) {
  if ((c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9')) {
    return 1;
  }
  return c != 0 && strchr("!#$%&'*+-.^_`|~", c) != NULL;
}

/* A field value's characters: visible ones, spaces, tabs and obs-text. */
static int is_value(uint8_t c) { return c == '\t' || (c >= ' ' && c != 0x7f); }

/* The end of the line starting at `at` (its '\r' or '\n') in data[0 ..
 * size), and the start of the next one in `*next`: -1 if there is no line
 * end yet. A line ends with CRLF, or LF alone. */
static long line_end(const uint8_t *data, size_t size, size_t at, size_t *next) {
  const uint8_t *lf = (const uint8_t *)memchr(data + at, '\n', size - at);
  if (lf == NULL) {
    return -1;
  }
  size_t end = (size_t)(lf - data);
  *next = end + 1;
  return (long)(end > at && data[end - 1] == '\r' ? end - 1 : end);
}

/* parse_head(data, max): the request head at the start of `data`, at most
 * `max` bytes long. */
gleam_value gale_parse_head(gleam_value bits, gleam_value max_size) {
  size_t size;
  uint8_t *copy;
  const uint8_t *data = bytes_of(bits, &size, &copy);
  if (data == NULL) {
    return MALFORMED;
  }
  size_t max = (size_t)gleam_int_value(max_size);
  size_t limit = size < max ? size : max;
  gleam_value result = 0;
  size_t at = 0, next;
  long end;

  /* Empty lines before the request line are ignored (RFC 9112 2.2). */
  for (;;) {
    end = line_end(data, limit, at, &next);
    if (end < 0 || (size_t)end != at) {
      break;
    }
    at = next;
  }
  if (end < 0) {
    result = size >= max ? TOO_LARGE : INCOMPLETE;
    goto done;
  }

  /* The request line: method SP target SP HTTP/1.x */
  size_t line = at, line_stop = (size_t)end;
  size_t method_end = line;
  while (method_end < line_stop && is_token(data[method_end])) {
    method_end++;
  }
  if (method_end == line || method_end >= line_stop || data[method_end] != ' ') {
    result = MALFORMED;
    goto done;
  }
  size_t target = method_end + 1, target_end = target;
  while (target_end < line_stop && data[target_end] > ' ' && data[target_end] != 0x7f) {
    target_end++;
  }
  if (target_end == target || line_stop - target_end != 9 || data[target_end] != ' ' ||
      memcmp(data + target_end + 1, "HTTP/1.", 7) != 0 || data[target_end + 8] < '0' ||
      data[target_end + 8] > '9') {
    result = MALFORMED;
    goto done;
  }
  int minor = data[target_end + 8] - '0';
  at = next;

  /* The header fields, until an empty line. */
  gleam_value fields[256];
  size_t field_count = 0;
  for (;;) {
    end = line_end(data, limit, at, &next);
    if (end < 0) {
      for (size_t i = 0; i < field_count; i++) {
        gleam_drop(fields[i]);
      }
      result = size >= max ? TOO_LARGE : INCOMPLETE;
      goto done;
    }
    if ((size_t)end == at) {
      at = next;
      break;
    }
    size_t name = at, name_end = at, stop = (size_t)end;
    while (name_end < stop && is_token(data[name_end])) {
      name_end++;
    }
    if (name_end == name || name_end >= stop || data[name_end] != ':' ||
        field_count == sizeof fields / sizeof fields[0]) {
      for (size_t i = 0; i < field_count; i++) {
        gleam_drop(fields[i]);
      }
      result = field_count == sizeof fields / sizeof fields[0] ? TOO_LARGE : MALFORMED;
      goto done;
    }
    size_t value = name_end + 1, value_end = stop;
    while (value < value_end && (data[value] == ' ' || data[value] == '\t')) {
      value++;
    }
    while (value_end > value && (data[value_end - 1] == ' ' || data[value_end - 1] == '\t')) {
      value_end--;
    }
    for (size_t i = value; i < value_end; i++) {
      if (!is_value(data[i])) {
        for (size_t j = 0; j < field_count; j++) {
          gleam_drop(fields[j]);
        }
        result = MALFORMED;
        goto done;
      }
    }
    char lower[256];
    size_t name_length = name_end - name;
    gleam_value name_string;
    if (name_length <= sizeof lower) {
      for (size_t i = 0; i < name_length; i++) {
        uint8_t c = data[name + i];
        lower[i] = (char)(c >= 'A' && c <= 'Z' ? c + 32 : c);
      }
      name_string = gleam_string_new(lower, name_length);
    } else {
      char *long_name = (char *)malloc(name_length);
      if (long_name == NULL) {
        abort();
      }
      for (size_t i = 0; i < name_length; i++) {
        uint8_t c = data[name + i];
        long_name[i] = (char)(c >= 'A' && c <= 'Z' ? c + 32 : c);
      }
      name_string = gleam_string_new(long_name, name_length);
      free(long_name);
    }
    fields[field_count++] = gleam_tuple2(
        name_string, gleam_string_new((const char *)data + value, value_end - value));
    at = next;
  }

  gleam_value headers = gleam_list_empty();
  for (size_t i = field_count; i > 0; i--) {
    headers = gleam_list_cons(fields[i - 1], headers);
  }
  result = gleam_object_new(0, 5);
  gleam_set_field(result, 0, gleam_string_new((const char *)data + line, method_end - line));
  gleam_set_field(result, 1, gleam_string_new((const char *)data + target, target_end - target));
  gleam_set_field(result, 2, gleam_int(minor));
  gleam_set_field(result, 3, headers);
  gleam_set_field(result, 4, gleam_int((int64_t)at));

done:
  free(copy);
  return result;
}

/* find_line_end(data, from): the index of the first CRLF at or after
 * `from`, or -1. */
gleam_value gale_find_crlf(gleam_value bits, gleam_value from) {
  size_t size;
  uint8_t *copy;
  const uint8_t *data = bytes_of(bits, &size, &copy);
  int64_t result = -1;
  size_t start = (size_t)gleam_int_value(from);
  if (data != NULL && start < size) {
    for (const uint8_t *p = data + start;
         (p = (const uint8_t *)memchr(p, '\r', size - (size_t)(p - data))) != NULL; p++) {
      if ((size_t)(p - data) + 1 < size && p[1] == '\n') {
        result = (int64_t)(p - data);
        break;
      }
    }
  }
  free(copy);
  return gleam_int(result);
}

/* --- WebSockets ------------------------------------------------------------------------ */

/* unmask(payload, key): the payload XORed with the 32-bit masking key,
 * repeated. */
gleam_value gale_unmask(gleam_value bits, gleam_value mask) {
  size_t size;
  uint8_t *copy;
  const uint8_t *data = bytes_of(bits, &size, &copy);
  if (data == NULL) {
    return gleam_dup(bits);
  }
  uint32_t key = (uint32_t)gleam_int_value(mask);
  uint8_t k[4] = {(uint8_t)(key >> 24), (uint8_t)(key >> 16), (uint8_t)(key >> 8), (uint8_t)key};
  gleam_value result = gleam_bits_alloc((uint64_t)size * 8);
  uint8_t *out = gleam_bits_bytes(result);
  size_t i = 0;
  uint32_t word;
  memcpy(&word, k, 4);
  uint64_t wide = (uint64_t)word << 32 | word;
  for (; i + 8 <= size; i += 8) {
    uint64_t chunk;
    memcpy(&chunk, data + i, 8);
    chunk ^= wide;
    memcpy(out + i, &chunk, 8);
  }
  for (; i < size; i++) {
    out[i] = data[i] ^ k[i % 4];
  }
  free(copy);
  return result;
}

/* accept_key(key): the Sec-WebSocket-Accept of a Sec-WebSocket-Key:
 * base64(SHA-1(key ++ the protocol's GUID)). */
gleam_value gale_accept_key(gleam_value key) {
  static const char guid[] = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
  size_t key_length = gleam_string_length(key);
  size_t length = key_length + sizeof guid - 1;
  unsigned char *input = (unsigned char *)malloc(length);
  if (input == NULL) {
    abort();
  }
  memcpy(input, gleam_string_data(key), key_length);
  memcpy(input + key_length, guid, sizeof guid - 1);
  unsigned char digest[EVP_MAX_MD_SIZE];
  unsigned digest_length = 0;
  if (EVP_Digest(input, length, digest, &digest_length, EVP_sha1(), NULL) != 1) {
    abort();
  }
  free(input);
  unsigned char encoded[64];
  int encoded_length = EVP_EncodeBlock(encoded, digest, (int)digest_length);
  return gleam_string_new((const char *)encoded, (size_t)encoded_length);
}
