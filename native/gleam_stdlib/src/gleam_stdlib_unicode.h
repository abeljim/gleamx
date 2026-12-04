/* Unicode support of the native gleam_stdlib: UTF-8, grapheme clusters and
 * case mapping, following OTP 28's unicode_util (Unicode 16.0.0), which the
 * Erlang target uses. Private to the standard library's C files. */
#ifndef GLEAM_STDLIB_UNICODE_H
#define GLEAM_STDLIB_UNICODE_H

#include <stddef.h>
#include <stdint.h>

/* What `gleam_stdlib_unicode_decode` returns for a byte that does not start
 * a valid UTF-8 sequence (plus the byte): above every code point. */
#define GLEAM_STDLIB_UNICODE_INVALID 0x110000u

/* The code point whose UTF-8 encoding starts at `s[i]` (`i < n`), and its
 * length in bytes in `*length`. A byte that does not start a valid
 * sequence (overlong, surrogate, above U+10FFFF, truncated) decodes as
 * GLEAM_STDLIB_UNICODE_INVALID + byte, of length 1. */
uint32_t gleam_stdlib_unicode_decode(const uint8_t *s, size_t n, size_t i, size_t *length);

/* Writes the UTF-8 encoding of `cp` (at most U+10FFFF) to `out`, returning
 * its length (1 to 4). */
size_t gleam_stdlib_unicode_encode(uint32_t cp, uint8_t out[4]);

/* Whether `s[0..n)` is valid UTF-8 (no surrogates, overlong forms or code
 * points above U+10FFFF). */
int gleam_stdlib_unicode_valid(const uint8_t *s, size_t n);

/* The end of the extended grapheme cluster starting at `s[i]` (`i < n`),
 * as `unicode_util:gc/1` splits it: "\r\n" is one cluster. Bytes that are
 * not valid UTF-8 are clusters of their own. */
size_t gleam_stdlib_unicode_grapheme_end(const uint8_t *s, size_t n, size_t i);

/* The full uppercase and lowercase mappings of `cp` (`unicode_util:uppercase`
 * and `lowercase`): writes 1 to 3 code points to `out` and returns how many. */
size_t gleam_stdlib_unicode_uppercase(uint32_t cp, uint32_t out[3]);
size_t gleam_stdlib_unicode_lowercase(uint32_t cp, uint32_t out[3]);

#endif
