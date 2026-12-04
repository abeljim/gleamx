/* Native externals of gleam/string, gleam/string_tree and gleam/uri.
 *
 * The reference is the Erlang target: OTP's `string` functions on binaries
 * and gleam_stdlib.erl. Strings are UTF-8 STRING objects, and code units are
 * bytes, as on Erlang. Graphemes and case mappings come from
 * gleam_stdlib_unicode.c, which follows OTP 28's unicode_util.
 *
 * A StringTree is, as on Erlang (where it is iodata), a String or a list of
 * StringTrees: `from_string`, `from_strings` and `concat` are the identity,
 * and `append_tree` is O(1). Converting a tree walks it with an explicit
 * stack, so trees nested to any depth (a long chain of `append`s) are fine.
 *
 * Externals borrow their arguments and return owned values. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "gleam_rt.h"
#include "gleam_stdlib_unicode.h"

/* --- Helpers ------------------------------------------------------------ */

static void out_of_memory(void) {
  fputs("error: out of memory\n", stderr);
  abort();
}

static void *checked_realloc(void *pointer, size_t count, size_t size) {
  if (size != 0 && count > SIZE_MAX / size) {
    out_of_memory();
  }
  void *result = realloc(pointer, count * size);
  if (result == NULL && count * size != 0) {
    out_of_memory();
  }
  return result;
}

static const uint8_t *bytes_of(gleam_value string) {
  return (const uint8_t *)gleam_string_data(string);
}

/* A new String of `length` bytes, to be written through `*data` before it
 * is used. */
static gleam_value string_alloc(size_t length, uint8_t **data) {
  gleam_header *header =
      gleam_object_alloc(GLEAM_KIND_STRING, 0, 0, sizeof(uint64_t) + length + 1);
  uint64_t length64 = length;
  memcpy(header + 1, &length64, sizeof(uint64_t));
  *data = (uint8_t *)(header + 1) + sizeof(uint64_t);
  (*data)[length] = 0;
  return gleam_from_pointer(header);
}

/* Bytes [from, to) of `string` (borrowed): the string itself when that is
 * all of it, else a copy. */
static gleam_value substring(gleam_value string, size_t from, size_t to) {
  if (from == 0 && to == gleam_string_length(string)) {
    return gleam_dup(string);
  }
  return gleam_string_new(gleam_string_data(string) + from, to - from);
}

/* A growable array of values (owned or borrowed, as its user says). */
typedef struct {
  gleam_value *items;
  size_t length;
  size_t capacity;
} value_array;

static void value_array_push(value_array *array, gleam_value value) {
  if (array->length == array->capacity) {
    array->capacity = array->capacity == 0 ? 16 : array->capacity * 2;
    array->items = checked_realloc(array->items, array->capacity, sizeof(gleam_value));
  }
  array->items[array->length++] = value;
}

/* The list of the values of `array` (owned, moved into the list), in order;
 * frees the array. */
static gleam_value value_array_to_list(value_array *array) {
  gleam_value list = gleam_list_empty();
  for (size_t i = array->length; i > 0; i--) {
    list = gleam_list_cons(array->items[i - 1], list);
  }
  free(array->items);
  array->items = NULL;
  array->length = array->capacity = 0;
  return list;
}

/* A growable byte buffer. */
typedef struct {
  uint8_t *data;
  size_t length;
  size_t capacity;
} byte_buffer;

static void buffer_reserve(byte_buffer *buffer, size_t extra) {
  if (extra > SIZE_MAX - buffer->length) {
    out_of_memory();
  }
  if (buffer->length + extra > buffer->capacity) {
    size_t capacity = buffer->capacity == 0 ? 64 : buffer->capacity;
    while (capacity < buffer->length + extra) {
      capacity = capacity > SIZE_MAX / 2 ? buffer->length + extra : capacity * 2;
    }
    buffer->data = checked_realloc(buffer->data, capacity, 1);
    buffer->capacity = capacity;
  }
}

static void buffer_append(byte_buffer *buffer, const void *bytes, size_t length) {
  buffer_reserve(buffer, length);
  if (length != 0) {
    memcpy(buffer->data + buffer->length, bytes, length);
  }
  buffer->length += length;
}

static void buffer_push(byte_buffer *buffer, uint8_t byte) { buffer_append(buffer, &byte, 1); }

/* A String holding the buffer's bytes; frees the buffer. */
static gleam_value buffer_to_string(byte_buffer *buffer) {
  gleam_value string = gleam_string_new((const char *)buffer->data, buffer->length);
  free(buffer->data);
  buffer->data = NULL;
  buffer->length = buffer->capacity = 0;
  return string;
}

/* An Int argument as a count: negative Ints are 0, and Ints too large for
 * an int64_t are INT64_MAX (more than any string holds). */
static int64_t int_arg(gleam_value value) {
  int fits;
  int64_t n = gleam_int_to_i64(value, &fits);
  if (!fits) {
    return gleam_bigint_negative(value) ? INT64_MIN : INT64_MAX;
  }
  return n;
}

/* --- String trees ------------------------------------------------------- */

/* The non-empty strings of a tree (borrowed from it), in order, and their
 * concatenation. */
typedef struct {
  value_array leaves;
  size_t *starts;      /* leaves.length + 1 offsets: where each leaf starts */
  const uint8_t *data; /* the concatenation of the leaves */
  size_t length;
  uint8_t *owned;      /* `data`, when it had to be allocated */
} flat_tree;

/* Flattens `tree` (borrowed, and borrowed by the result until
 * `flat_tree_free`). With fewer than two leaves nothing is copied. */
static void flat_tree_init(flat_tree *flat, gleam_value tree) {
  memset(flat, 0, sizeof *flat);
  value_array stack = {0};
  value_array_push(&stack, tree);
  size_t length = 0;
  while (stack.length != 0) {
    gleam_value node = stack.items[--stack.length];
    if (gleam_is_immediate(node)) {
      continue; /* [] */
    }
    if (gleam_header_of(node)->kind == GLEAM_KIND_STRING) {
      size_t leaf_length = gleam_string_length(node);
      if (leaf_length != 0) {
        value_array_push(&flat->leaves, node);
        length += leaf_length;
      }
      continue;
    }
    /* A list cell: its head comes before its tail. */
    value_array_push(&stack, gleam_list_tail(node));
    value_array_push(&stack, gleam_list_head(node));
  }
  free(stack.items);

  size_t count = flat->leaves.length;
  flat->starts = checked_realloc(NULL, count + 1, sizeof(size_t));
  flat->length = length;
  if (count == 0) {
    flat->data = (const uint8_t *)"";
  } else if (count == 1) {
    flat->data = bytes_of(flat->leaves.items[0]);
  } else {
    flat->owned = checked_realloc(NULL, length, 1);
    flat->data = flat->owned;
  }
  size_t offset = 0;
  for (size_t i = 0; i < count; i++) {
    gleam_value leaf = flat->leaves.items[i];
    flat->starts[i] = offset;
    if (flat->owned != NULL) {
      memcpy(flat->owned + offset, gleam_string_data(leaf), gleam_string_length(leaf));
    }
    offset += gleam_string_length(leaf);
  }
  flat->starts[count] = offset;
}

static void flat_tree_free(flat_tree *flat) {
  free(flat->leaves.items);
  free(flat->starts);
  free(flat->owned);
}

/* The tree's content as a String. */
static gleam_value flat_tree_string(const flat_tree *flat) {
  if (flat->leaves.length == 1) {
    return gleam_dup(flat->leaves.items[0]);
  }
  return gleam_string_new((const char *)flat->data, flat->length);
}

/* Bytes [from, to) of the tree, as a StringTree keeping the tree's
 * structure like Erlang's `string:split` does: the part of one leaf is a
 * String (the leaf itself when it is all of it), and parts of several
 * leaves are the list of those parts. `*leaf` is a cursor: the first leaf
 * that may overlap, for parts taken in order. */
static gleam_value flat_tree_part(const flat_tree *flat, size_t from, size_t to, size_t *leaf) {
  size_t count = flat->leaves.length;
  while (*leaf < count && flat->starts[*leaf + 1] <= from) {
    (*leaf)++;
  }
  value_array parts = {0};
  for (size_t i = *leaf; i < count && flat->starts[i] < to; i++) {
    size_t start = flat->starts[i];
    size_t end = flat->starts[i + 1];
    size_t part_from = from > start ? from : start;
    size_t part_to = to < end ? to : end;
    if (part_from < part_to) {
      value_array_push(&parts,
                       substring(flat->leaves.items[i], part_from - start, part_to - start));
    }
  }
  if (parts.length == 0) {
    free(parts.items);
    return gleam_string_new("", 0);
  }
  if (parts.length == 1) {
    gleam_value part = parts.items[0];
    free(parts.items);
    return part;
  }
  return value_array_to_list(&parts);
}

/* --- Searching ---------------------------------------------------------- */

/* The first occurrence of `pattern` (`m` > 0 bytes) in `s[from..n)` that
 * `string:find`/`split` accept, or -1: the pattern's last code point must be
 * a whole grapheme cluster there, so "e" is not found in "e\u{301}", nor
 * "\r" in "\r\n" (but "\n" is). */
static ptrdiff_t find_pattern(const uint8_t *s, size_t n, const uint8_t *pattern, size_t m,
                              size_t from) {
  size_t last = m - 1;
  while (last > 0 && (pattern[last] & 0xC0) == 0x80) {
    last--;
  }
  size_t i = from;
  while (m <= n && i <= n - m) {
    const uint8_t *hit = memchr(s + i, pattern[0], n - m - i + 1);
    if (hit == NULL) {
      return -1;
    }
    i = (size_t)(hit - s);
    if (memcmp(s + i, pattern, m) == 0 &&
        gleam_stdlib_unicode_grapheme_end(s, n, i + last) == i + m) {
      return (ptrdiff_t)i;
    }
    size_t length;
    (void)gleam_stdlib_unicode_decode(s, n, i, &length);
    i += length;
  }
  return -1;
}

/* `string:split(Tree, Pattern, all)` (or `leading`, when `once`): the
 * parts as StringTrees, or the tree itself when the pattern is empty or not
 * found. */
static gleam_value split_tree(gleam_value tree, gleam_value pattern, int once) {
  size_t m = gleam_string_length(pattern);
  if (m == 0) {
    return gleam_list_cons(gleam_dup(tree), gleam_list_empty());
  }
  flat_tree flat;
  flat_tree_init(&flat, tree);
  value_array parts = {0};
  size_t from = 0;
  size_t leaf = 0;
  for (;;) {
    ptrdiff_t at = find_pattern(flat.data, flat.length, bytes_of(pattern), m, from);
    if (at < 0) {
      break;
    }
    value_array_push(&parts, flat_tree_part(&flat, from, (size_t)at, &leaf));
    from = (size_t)at + m;
    if (once) {
      break;
    }
  }
  if (parts.length == 0) {
    flat_tree_free(&flat);
    return gleam_list_cons(gleam_dup(tree), gleam_list_empty());
  }
  value_array_push(&parts, flat_tree_part(&flat, from, flat.length, &leaf));
  flat_tree_free(&flat);
  return value_array_to_list(&parts);
}

/* --- Graphemes and case ------------------------------------------------- */

/* The list of the grapheme clusters of `s[0..n)`, as Strings. */
static gleam_value graphemes(const uint8_t *s, size_t n) {
  value_array clusters = {0};
  size_t i = 0;
  while (i < n) {
    size_t j = gleam_stdlib_unicode_grapheme_end(s, n, i);
    value_array_push(&clusters, gleam_string_new((const char *)s + i, j - i));
    i = j;
  }
  return value_array_to_list(&clusters);
}

/* `string:uppercase` or `lowercase` of `s[0..n)`: `original` itself (when
 * not 0) if nothing changes, else a new String. */
static gleam_value change_case(const uint8_t *s, size_t n, gleam_value original, int upper) {
  size_t (*map)(uint32_t, uint32_t *) =
      upper ? gleam_stdlib_unicode_uppercase : gleam_stdlib_unicode_lowercase;
  /* First the length of the result. */
  size_t length = 0;
  int changed = 0;
  for (size_t i = 0; i < n;) {
    size_t cp_length;
    uint32_t cp = gleam_stdlib_unicode_decode(s, n, i, &cp_length);
    i += cp_length;
    if (cp >= GLEAM_STDLIB_UNICODE_INVALID) {
      length += 1;
      continue;
    }
    uint32_t mapped[3];
    size_t count = map(cp, mapped);
    if (count != 1 || mapped[0] != cp) {
      changed = 1;
    }
    for (size_t k = 0; k < count; k++) {
      uint8_t encoded[4];
      length += gleam_stdlib_unicode_encode(mapped[k], encoded);
    }
  }
  if (!changed && original != 0) {
    return gleam_dup(original);
  }
  uint8_t *out;
  gleam_value result = string_alloc(length, &out);
  for (size_t i = 0; i < n;) {
    size_t cp_length;
    uint32_t cp = gleam_stdlib_unicode_decode(s, n, i, &cp_length);
    if (cp >= GLEAM_STDLIB_UNICODE_INVALID) {
      *out++ = s[i];
      i += 1;
      continue;
    }
    i += cp_length;
    uint32_t mapped[3];
    size_t count = map(cp, mapped);
    for (size_t k = 0; k < count; k++) {
      out += gleam_stdlib_unicode_encode(mapped[k], out);
    }
  }
  return result;
}

/* Whether `s[i..j)` is one of `unicode_util:whitespace()`'s clusters. */
static int is_whitespace(const uint8_t *s, size_t i, size_t j) {
  if (j - i == 2 && s[i] == '\r' && s[i + 1] == '\n') {
    return 1;
  }
  size_t length;
  uint32_t cp = gleam_stdlib_unicode_decode(s, j, i, &length);
  if (i + length != j) {
    return 0;
  }
  switch (cp) {
  case 9: case 10: case 11: case 12: case 13: case 32: case 133:
  case 8206: case 8207: case 8232: case 8233:
    return 1;
  default:
    return 0;
  }
}

/* The end of the run of whitespace clusters starting at `i`. */
static size_t skip_whitespace(const uint8_t *s, size_t n, size_t i) {
  while (i < n) {
    size_t j = gleam_stdlib_unicode_grapheme_end(s, n, i);
    if (!is_whitespace(s, i, j)) {
      break;
    }
    i = j;
  }
  return i;
}

/* Where `string:trim(S, trailing)` cuts `s[0..n)`. Like OTP, it looks for a
 * code point starting a whitespace cluster, checks the cluster starting
 * there, and keeps going after it until a run of whitespace reaches the
 * end. */
static size_t trailing_whitespace_start(const uint8_t *s, size_t n) {
  size_t i = 0;
  while (i < n) {
    size_t length;
    uint32_t cp = gleam_stdlib_unicode_decode(s, n, i, &length);
    int may_start = (cp >= 9 && cp <= 13) || cp == 32 || cp == 133 || cp == 8206 ||
                    cp == 8207 || cp == 8232 || cp == 8233;
    if (!may_start) {
      i += length;
      continue;
    }
    size_t j = gleam_stdlib_unicode_grapheme_end(s, n, i);
    if (!is_whitespace(s, i, j)) {
      i = j;
      continue;
    }
    size_t end = skip_whitespace(s, n, j);
    if (end == n) {
      return i;
    }
    i = end;
  }
  return n;
}

/* --- gleam/string ------------------------------------------------------- */

gleam_value gleam_stdlib_string_byte_size(gleam_value string) {
  return gleam_int((int64_t)gleam_string_length(string));
}

gleam_value gleam_stdlib_string_code_unit_size(gleam_value string) {
  return gleam_int((int64_t)gleam_string_length(string));
}

gleam_value gleam_stdlib_string_length(gleam_value string) {
  const uint8_t *s = bytes_of(string);
  size_t n = gleam_string_length(string);
  int64_t count = 0;
  for (size_t i = 0; i < n; i = gleam_stdlib_unicode_grapheme_end(s, n, i)) {
    count++;
  }
  return gleam_int(count);
}

gleam_value gleam_stdlib_string_lowercase(gleam_value string) {
  return change_case(bytes_of(string), gleam_string_length(string), string, 0);
}

gleam_value gleam_stdlib_string_uppercase(gleam_value string) {
  return change_case(bytes_of(string), gleam_string_length(string), string, 1);
}

/* Byte-wise, like Erlang's comparison of binaries. */
gleam_value gleam_stdlib_string_less_than(gleam_value a, gleam_value b) {
  size_t a_length = gleam_string_length(a);
  size_t b_length = gleam_string_length(b);
  size_t common = a_length < b_length ? a_length : b_length;
  int order = common == 0 ? 0 : memcmp(gleam_string_data(a), gleam_string_data(b), common);
  return gleam_bool(order < 0 || (order == 0 && a_length < b_length));
}

/* `string:slice(String, Index, Length)`: `length` grapheme clusters from
 * the `index`th. */
gleam_value gleam_stdlib_string_grapheme_slice(gleam_value string, gleam_value index,
                                               gleam_value length) {
  const uint8_t *s = bytes_of(string);
  size_t n = gleam_string_length(string);
  int64_t skip = int_arg(index);
  int64_t take = int_arg(length);
  size_t from = 0;
  for (; skip > 0 && from < n; skip--) {
    from = gleam_stdlib_unicode_grapheme_end(s, n, from);
  }
  size_t to = from;
  for (; take > 0 && to < n; take--) {
    to = gleam_stdlib_unicode_grapheme_end(s, n, to);
  }
  return substring(string, from, to);
}

/* `binary:part(Bin, Pos, Len)`, which fails when the part is not within the
 * binary. */
static gleam_value code_unit_slice(gleam_value string, gleam_value index, gleam_value length,
                                   const char *module, const char *function) {
  int64_t n = (int64_t)gleam_string_length(string);
  int64_t from = int_arg(index);
  int64_t count = int_arg(length);
  int valid = from >= 0 && from <= n;
  if (valid && count < 0) {
    /* A negative length counts back from `from`. */
    valid = count >= -from;
    if (valid) {
      from += count;
      count = -count;
    }
  }
  if (!valid || count > n - from) {
    gleam_value message = gleam_string("binary:part: the part is outside the string");
    gleam_rt_panic(GLEAM_PANIC_PANIC, module, strlen(module), function, strlen(function), 0,
                   message);
  }
  return substring(string, (size_t)from, (size_t)(from + count));
}

gleam_value gleam_stdlib_string_unsafe_code_unit_slice(gleam_value string, gleam_value index,
                                                       gleam_value length) {
  return code_unit_slice(string, index, length, "gleam/string", "unsafe_code_unit_slice");
}

/* `string:find(String, Substring)`, or the string when it is not found. */
gleam_value gleam_stdlib_string_crop(gleam_value string, gleam_value substring_) {
  size_t m = gleam_string_length(substring_);
  if (m == 0) {
    return gleam_dup(string);
  }
  ptrdiff_t at = find_pattern(bytes_of(string), gleam_string_length(string),
                              bytes_of(substring_), m, 0);
  if (at < 0) {
    return gleam_dup(string);
  }
  return substring(string, (size_t)at, gleam_string_length(string));
}

gleam_value gleam_stdlib_string_contains(gleam_value haystack, gleam_value needle) {
  size_t m = gleam_string_length(needle);
  return gleam_bool(m == 0 || find_pattern(bytes_of(haystack), gleam_string_length(haystack),
                                           bytes_of(needle), m, 0) >= 0);
}

gleam_value gleam_stdlib_string_starts_with(gleam_value string, gleam_value prefix) {
  size_t m = gleam_string_length(prefix);
  return gleam_bool(m <= gleam_string_length(string) &&
                    (m == 0 || memcmp(gleam_string_data(string), gleam_string_data(prefix), m) == 0));
}

gleam_value gleam_stdlib_string_ends_with(gleam_value string, gleam_value suffix) {
  size_t n = gleam_string_length(string);
  size_t m = gleam_string_length(suffix);
  return gleam_bool(m <= n &&
                    (m == 0 || memcmp(gleam_string_data(string) + n - m, gleam_string_data(suffix), m) == 0));
}

gleam_value gleam_stdlib_string_remove_prefix(gleam_value string, gleam_value prefix) {
  size_t m = gleam_string_length(prefix);
  if (m == 0 || !gleam_bool_value(gleam_stdlib_string_starts_with(string, prefix))) {
    return gleam_dup(string);
  }
  return substring(string, m, gleam_string_length(string));
}

gleam_value gleam_stdlib_string_remove_suffix(gleam_value string, gleam_value suffix) {
  size_t m = gleam_string_length(suffix);
  if (m == 0 || !gleam_bool_value(gleam_stdlib_string_ends_with(string, suffix))) {
    return gleam_dup(string);
  }
  return substring(string, 0, gleam_string_length(string) - m);
}

/* `string:split(String, Pattern, all)`; the direction is always `All`. */
gleam_value gleam_stdlib_string_erl_split(gleam_value string, gleam_value pattern,
                                          gleam_value direction) {
  (void)direction;
  return split_tree(string, pattern, 0);
}

/* `string:split(String, Pattern)`: [String] or [Before, After]. */
gleam_value gleam_stdlib_string_erl_split_once(gleam_value string, gleam_value pattern) {
  return split_tree(string, pattern, 1);
}

/* `string:trim(String, Direction)`: `Leading` (tag 0) or `Trailing`. */
gleam_value gleam_stdlib_string_erl_trim(gleam_value string, gleam_value direction) {
  const uint8_t *s = bytes_of(string);
  size_t n = gleam_string_length(string);
  if (gleam_tag(direction) == 0) {
    return substring(string, skip_whitespace(s, n, 0), n);
  }
  return substring(string, 0, trailing_whitespace_start(s, n));
}

gleam_value gleam_stdlib_string_pop_grapheme(gleam_value string) {
  size_t n = gleam_string_length(string);
  if (n == 0) {
    return gleam_error(GLEAM_NIL);
  }
  size_t end = gleam_stdlib_unicode_grapheme_end(bytes_of(string), n, 0);
  return gleam_ok(gleam_tuple2(substring(string, 0, end), substring(string, end, n)));
}

gleam_value gleam_stdlib_string_to_graphemes(gleam_value string) {
  return graphemes(bytes_of(string), gleam_string_length(string));
}

/* Like the Erlang target's loop over `<<cp:utf8_codepoint, rest:bytes>>`,
 * this stops at the first byte that does not start a valid code point. */
gleam_value gleam_stdlib_string_to_utf_codepoints(gleam_value string) {
  const uint8_t *s = bytes_of(string);
  size_t n = gleam_string_length(string);
  value_array codepoints = {0};
  for (size_t i = 0; i < n;) {
    size_t length;
    uint32_t cp = gleam_stdlib_unicode_decode(s, n, i, &length);
    if (cp >= GLEAM_STDLIB_UNICODE_INVALID) {
      break;
    }
    value_array_push(&codepoints, gleam_int(cp));
    i += length;
  }
  return value_array_to_list(&codepoints);
}

gleam_value gleam_stdlib_string_from_utf_codepoints(gleam_value codepoints) {
  size_t length = 0;
  for (gleam_value list = codepoints; !gleam_list_is_empty(list); list = gleam_list_tail(list)) {
    uint8_t encoded[4];
    length += gleam_stdlib_unicode_encode((uint32_t)gleam_int_value(gleam_list_head(list)), encoded);
  }
  uint8_t *out;
  gleam_value result = string_alloc(length, &out);
  for (gleam_value list = codepoints; !gleam_list_is_empty(list); list = gleam_list_tail(list)) {
    out += gleam_stdlib_unicode_encode((uint32_t)gleam_int_value(gleam_list_head(list)), out);
  }
  return result;
}

/* `string.inspect` used as a function value: only the word is known. */
gleam_value gleam_stdlib_string_do_inspect(gleam_value term) { return gleam_inspect_untyped(term); }

/* --- gleam/string_tree -------------------------------------------------- */

gleam_value gleam_stdlib_string_tree_append_tree(gleam_value tree, gleam_value suffix) {
  return gleam_list_cons(gleam_dup(tree),
                         gleam_list_cons(gleam_dup(suffix), gleam_list_empty()));
}

static int is_string(gleam_value tree) {
  return !gleam_is_immediate(tree) && gleam_header_of(tree)->kind == GLEAM_KIND_STRING;
}

gleam_value gleam_stdlib_string_tree_to_string(gleam_value tree) {
  if (is_string(tree)) {
    return gleam_dup(tree);
  }
  flat_tree flat;
  flat_tree_init(&flat, tree);
  gleam_value string = flat_tree_string(&flat);
  flat_tree_free(&flat);
  return string;
}

gleam_value gleam_stdlib_string_tree_byte_size(gleam_value tree) {
  if (is_string(tree)) {
    return gleam_int((int64_t)gleam_string_length(tree));
  }
  flat_tree flat;
  flat_tree_init(&flat, tree);
  size_t length = flat.length;
  flat_tree_free(&flat);
  return gleam_int((int64_t)length);
}

static gleam_value tree_change_case(gleam_value tree, int upper) {
  flat_tree flat;
  flat_tree_init(&flat, tree);
  gleam_value original = flat.leaves.length == 1 ? flat.leaves.items[0] : 0;
  gleam_value result = change_case(flat.data, flat.length, original, upper);
  flat_tree_free(&flat);
  return result;
}

gleam_value gleam_stdlib_string_tree_lowercase(gleam_value tree) { return tree_change_case(tree, 0); }

gleam_value gleam_stdlib_string_tree_uppercase(gleam_value tree) { return tree_change_case(tree, 1); }

gleam_value gleam_stdlib_string_tree_do_to_graphemes(gleam_value string) {
  return graphemes(bytes_of(string), gleam_string_length(string));
}

gleam_value gleam_stdlib_string_tree_erl_split(gleam_value tree, gleam_value pattern,
                                               gleam_value direction) {
  (void)direction;
  return split_tree(tree, pattern, 0);
}

/* `string:replace(Tree, Pattern, Substitute, all)`, as a String. */
gleam_value gleam_stdlib_string_tree_replace(gleam_value tree, gleam_value pattern,
                                             gleam_value substitute) {
  size_t m = gleam_string_length(pattern);
  if (m == 0) {
    return gleam_dup(tree);
  }
  flat_tree flat;
  flat_tree_init(&flat, tree);
  byte_buffer out = {0};
  size_t from = 0;
  for (;;) {
    ptrdiff_t at = find_pattern(flat.data, flat.length, bytes_of(pattern), m, from);
    if (at < 0) {
      break;
    }
    buffer_append(&out, flat.data + from, (size_t)at - from);
    buffer_append(&out, gleam_string_data(substitute), gleam_string_length(substitute));
    from = (size_t)at + m;
  }
  gleam_value result;
  if (from == 0) {
    result = flat_tree_string(&flat);
    free(out.data);
  } else {
    buffer_append(&out, flat.data + from, flat.length - from);
    result = buffer_to_string(&out);
  }
  flat_tree_free(&flat);
  return result;
}

/* `string:equal(A, B)`: the same characters, whatever the structure. */
gleam_value gleam_stdlib_string_tree_is_equal(gleam_value a, gleam_value b) {
  flat_tree flat_a;
  flat_tree flat_b;
  flat_tree_init(&flat_a, a);
  flat_tree_init(&flat_b, b);
  int equal = flat_a.length == flat_b.length &&
              (flat_a.length == 0 || memcmp(flat_a.data, flat_b.data, flat_a.length) == 0);
  flat_tree_free(&flat_a);
  flat_tree_free(&flat_b);
  return gleam_bool(equal);
}

/* `string:is_empty(Tree)`. */
gleam_value gleam_stdlib_string_tree_is_empty(gleam_value tree) {
  if (is_string(tree)) {
    return gleam_bool(gleam_string_length(tree) == 0);
  }
  flat_tree flat;
  flat_tree_init(&flat, tree);
  int empty = flat.length == 0;
  flat_tree_free(&flat);
  return gleam_bool(empty);
}

/* --- gleam/uri ---------------------------------------------------------- */

/* #(first byte, the rest), or #(0, string) for "". */
gleam_value gleam_stdlib_uri_pop_codeunit(gleam_value string) {
  size_t n = gleam_string_length(string);
  if (n == 0) {
    return gleam_tuple2(gleam_int(0), gleam_dup(string));
  }
  return gleam_tuple2(gleam_int(bytes_of(string)[0]), substring(string, 1, n));
}

gleam_value gleam_stdlib_uri_codeunit_slice(gleam_value string, gleam_value index,
                                            gleam_value length) {
  return code_unit_slice(string, index, length, "gleam/uri", "codeunit_slice");
}

static int hex_value(uint8_t c) {
  if (c >= '0' && c <= '9') {
    return c - '0';
  }
  if (c >= 'a' && c <= 'f') {
    return c - 'a' + 10;
  }
  if (c >= 'A' && c <= 'F') {
    return c - 'A' + 10;
  }
  return -1;
}

/* Unreserved characters and sub-delimiters except those with a meaning in
 * a query, as gleam_stdlib.erl's `percent_ok`. */
static int percent_ok(uint8_t c) {
  return (c >= '0' && c <= '9') || (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') ||
         strchr("!$'()*+-._~", c) != NULL;
}

gleam_value gleam_stdlib_uri_percent_encode(gleam_value string) {
  static const char digits[] = "0123456789ABCDEF";
  const uint8_t *s = bytes_of(string);
  size_t n = gleam_string_length(string);
  size_t length = 0;
  for (size_t i = 0; i < n; i++) {
    length += s[i] != 0 && percent_ok(s[i]) ? 1 : 3;
  }
  if (length == n) {
    return gleam_dup(string);
  }
  uint8_t *out;
  gleam_value result = string_alloc(length, &out);
  for (size_t i = 0; i < n; i++) {
    if (s[i] != 0 && percent_ok(s[i])) {
      *out++ = s[i];
    } else {
      *out++ = '%';
      *out++ = (uint8_t)digits[s[i] >> 4];
      *out++ = (uint8_t)digits[s[i] & 0x0F];
    }
  }
  return result;
}

/* gleam_stdlib.erl's `percent_decode`: "%" and two hex digits is a byte,
 * "%" followed by fewer than two bytes is itself, and the result must be
 * UTF-8. */
gleam_value gleam_stdlib_uri_percent_decode(gleam_value string) {
  const uint8_t *s = bytes_of(string);
  size_t n = gleam_string_length(string);
  byte_buffer out = {0};
  buffer_reserve(&out, n);
  for (size_t i = 0; i < n; i++) {
    if (s[i] == '%' && n - i > 2) {
      int high = hex_value(s[i + 1]);
      int low = hex_value(s[i + 2]);
      if (high < 0 || low < 0) {
        free(out.data);
        return gleam_error(GLEAM_NIL);
      }
      buffer_push(&out, (uint8_t)(high * 16 + low));
      i += 2;
    } else {
      buffer_push(&out, s[i]);
    }
  }
  if (!gleam_stdlib_unicode_valid(out.data, out.length)) {
    free(out.data);
    return gleam_error(GLEAM_NIL);
  }
  return gleam_ok(buffer_to_string(&out));
}

/* `uri_string`'s form_urldecode then base10_decode: "+" is a space,
 * "%XX" a byte ("%" followed by fewer than two bytes is itself, by any other
 * two an error), the input must be UTF-8, then "&#N;" is code point N and
 * the result must be UTF-8. Returns 0 (not a value) on error. */
static gleam_value form_urldecode(const uint8_t *s, size_t n) {
  byte_buffer bytes = {0};
  buffer_reserve(&bytes, n);
  for (size_t i = 0; i < n;) {
    if (s[i] == '+') {
      buffer_push(&bytes, ' ');
      i++;
    } else if (s[i] == '%' && n - i > 2) {
      int high = hex_value(s[i + 1]);
      int low = hex_value(s[i + 2]);
      if (high < 0 || low < 0) {
        free(bytes.data);
        return 0;
      }
      buffer_push(&bytes, (uint8_t)(high * 16 + low));
      i += 3;
    } else {
      size_t length;
      if (gleam_stdlib_unicode_decode(s, n, i, &length) >= GLEAM_STDLIB_UNICODE_INVALID) {
        free(bytes.data);
        return 0;
      }
      buffer_append(&bytes, s + i, length);
      i += length;
    }
  }
  /* base10_decode */
  byte_buffer out = {0};
  buffer_reserve(&out, bytes.length);
  const uint8_t *b = bytes.data;
  size_t m = bytes.length;
  for (size_t i = 0; i < m;) {
    if (m - i >= 2 && b[i] == '&' && b[i + 1] == '#') {
      /* Erlang raises for a reference that is not ended by ";" or is not
       * a code point; here it is an error like other bad input. */
      uint32_t cp = 0;
      i += 2;
      while (i < m && b[i] >= '0' && b[i] <= '9') {
        cp = cp > 0x10FFFF ? cp : cp * 10 + (uint32_t)(b[i] - '0');
        i++;
      }
      if (i == m || b[i] != ';' || cp > 0x10FFFF || (cp >= 0xD800 && cp <= 0xDFFF)) {
        free(bytes.data);
        free(out.data);
        return 0;
      }
      i++;
      uint8_t encoded[4];
      buffer_append(&out, encoded, gleam_stdlib_unicode_encode(cp, encoded));
      continue;
    }
    size_t length;
    if (gleam_stdlib_unicode_decode(b, m, i, &length) >= GLEAM_STDLIB_UNICODE_INVALID) {
      free(bytes.data);
      free(out.data);
      return 0;
    }
    buffer_append(&out, b + i, length);
    i += length;
  }
  free(bytes.data);
  return buffer_to_string(&out);
}

/* A pair of the query, `uri_string:dissect_query/1`'s, with a key without
 * "=" given the value "" like gleam_stdlib.erl does. Returns 0 on error. */
static gleam_value query_pair(const uint8_t *s, size_t key_from, size_t key_to,
                              size_t value_from, size_t value_to, int has_value) {
  gleam_value key = form_urldecode(s + key_from, key_to - key_from);
  if (key == 0) {
    return 0;
  }
  gleam_value value = has_value ? form_urldecode(s + value_from, value_to - value_from)
                                : gleam_string_new("", 0);
  if (value == 0) {
    gleam_drop(key);
    return 0;
  }
  return gleam_tuple2(key, value);
}

/* `uri_string:dissect_query/1`: pairs separated by "&" (except that "&#"
 * in a key is part of it), keys and values separated by the first "=". */
gleam_value gleam_stdlib_uri_parse_query(gleam_value query) {
  const uint8_t *s = bytes_of(query);
  size_t n = gleam_string_length(query);
  value_array pairs = {0};
  size_t i = 0;
  while (n != 0) {
    size_t key_from = i;
    while (i < n && s[i] != '=' && !(s[i] == '&' && !(i + 1 < n && s[i + 1] == '#'))) {
      i += s[i] == '&' ? 2 : 1;
    }
    size_t key_to = i < n ? i : n;
    int has_value = i < n && s[i] == '=';
    size_t value_from = i + 1;
    if (has_value) {
      i++;
      while (i < n && s[i] != '&') {
        i++;
      }
    }
    gleam_value pair = query_pair(s, key_from, key_to, value_from, i, has_value);
    if (pair == 0) {
      for (size_t k = 0; k < pairs.length; k++) {
        gleam_drop(pairs.items[k]);
      }
      free(pairs.items);
      return gleam_error(GLEAM_NIL);
    }
    value_array_push(&pairs, pair);
    if (i >= n) {
      break;
    }
    i++; /* the "&" */
  }
  return gleam_ok(value_array_to_list(&pairs));
}
