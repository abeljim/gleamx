/* gleam/dynamic and gleam/dynamic/decode on the native target.
 *
 * A `Dynamic` is any value's word, so its type is only known as far as the
 * representation tells (see "Dynamic" in docs/native-backend.md): an
 * immediate is an Int, but also `True` (3), `False`, `Nil` and `[]` (all 1)
 * or a constructor without fields; a FIELDS object of tag 1 with 2 fields
 * is a list cell; other FIELDS objects are tuples (records are tuples on
 * Erlang too), and so are RAW_FIELDS objects, records with unboxed Float
 * fields, whose Floats are read as new Float objects. `dynamic.nil()` is the
 * runtime's distinct Dynamic nil.
 * These functions follow the Erlang target's `gleam_stdlib.erl` as closely
 * as that allows.
 *
 * Externals borrow their arguments and return owned values. */
#include "gleam_rt.h"

#include <stdlib.h>

static int object_kind(gleam_value value, uint8_t kind) {
  return !gleam_is_immediate(value) && gleam_header_of(value)->kind == kind;
}

static int is_list_cell(gleam_value value) {
  return object_kind(value, GLEAM_KIND_FIELDS) && gleam_header_of(value)->tag == 1 &&
         gleam_header_of(value)->count == 2;
}

/* A FIELDS object other than a list cell or a Dynamic atom, or a
 * RAW_FIELDS object: a tuple or a record. Read its fields with
 * `gleam_field_value`. */
static int is_tuple(gleam_value value) {
  return gleam_is_fields(value) && !is_list_cell(value) && !gleam_is_dynamic_atom(value);
}

static int is_int(gleam_value value) {
  return gleam_is_immediate(value) || object_kind(value, GLEAM_KIND_INT);
}

static int is_byte_aligned_bits(gleam_value value) {
  return object_kind(value, GLEAM_KIND_BITS) && gleam_bits_length(value) % 8 == 0;
}

/* Whether `length` bytes are valid UTF-8 (no overlong forms, surrogates or
 * code points above U+10FFFF). */
static int valid_utf8(const uint8_t *bytes, size_t length) {
  size_t i = 0;
  while (i < length) {
    uint8_t first = bytes[i];
    size_t size;
    uint32_t code_point, minimum;
    if (first < 0x80) {
      i++;
      continue;
    } else if ((first & 0xE0) == 0xC0) {
      size = 2, code_point = first & 0x1Fu, minimum = 0x80;
    } else if ((first & 0xF0) == 0xE0) {
      size = 3, code_point = first & 0x0Fu, minimum = 0x800;
    } else if ((first & 0xF8) == 0xF0) {
      size = 4, code_point = first & 0x07u, minimum = 0x10000;
    } else {
      return 0;
    }
    if (length - i < size) {
      return 0;
    }
    for (size_t j = 1; j < size; j++) {
      if ((bytes[i + j] & 0xC0) != 0x80) {
        return 0;
      }
      code_point = code_point << 6 | (bytes[i + j] & 0x3Fu);
    }
    if (code_point < minimum || code_point > 0x10FFFF ||
        (code_point >= 0xD800 && code_point <= 0xDFFF)) {
      return 0;
    }
    i += size;
  }
  return 1;
}

/* The bytes of a byte-aligned bit array, as a new String if they are
 * UTF-8, else 0. */
static gleam_value bits_to_string(gleam_value bits) {
  size_t length = (size_t)(gleam_bits_length(bits) / 8);
  uint8_t *bytes = (uint8_t *)malloc(length == 0 ? 1 : length);
  if (bytes == NULL) {
    abort();
  }
  for (size_t i = 0; i < length; i++) {
    bytes[i] = gleam_bits_byte(bits, i);
  }
  gleam_value string =
      valid_utf8(bytes, length) ? gleam_string_new((const char *)bytes, length) : 0;
  free(bytes);
  return string;
}

/* gleam_stdlib:classify_dynamic. */
static const char *classify(gleam_value data) {
  if (gleam_is_dynamic_nil(data)) {
    return "Nil";
  }
  if (gleam_is_dynamic_bool(data)) {
    return "Bool";
  }
  if (is_int(data)) {
    return "Int";
  }
  switch (gleam_header_of(data)->kind) {
  case GLEAM_KIND_FLOAT:
    return "Float";
  case GLEAM_KIND_STRING:
    return "String";
  case GLEAM_KIND_BITS:
    /* A binary is a String on Erlang, whatever its bytes. */
    return gleam_bits_length(data) % 8 == 0 ? "String" : "BitArray";
  case GLEAM_KIND_DICT:
    return "Dict";
  case GLEAM_KIND_CLOSURE:
    return "Function";
  case GLEAM_KIND_FIELDS:
    return is_list_cell(data) ? "List" : "Array";
  case GLEAM_KIND_RAW_FIELDS:
    return "Array";
  default:
    return "Unknown";
  }
}

gleam_value gleam_stdlib_dynamic_classify(gleam_value data) { return gleam_string(classify(data)); }

gleam_value gleam_stdlib_dynamic_nil(void) { return gleam_dynamic_nil(); }

gleam_value gleam_stdlib_dynamic_bool(gleam_value b) { return gleam_dynamic_bool(gleam_bool_value(b)); }

/* erlang:list_to_tuple. An object has at most GLEAM_MAX_FIELDS fields. */
gleam_value gleam_stdlib_dynamic_array(gleam_value list) {
  size_t count = 0;
  for (gleam_value cell = list; cell != GLEAM_EMPTY_LIST; cell = gleam_list_tail(cell)) {
    count++;
  }
  if (count == 0) {
    return gleam_nullary(0); /* #() */
  }
  if (count > GLEAM_MAX_FIELDS) {
    gleam_rt_panic(GLEAM_PANIC_PANIC, "gleam/dynamic", 13, "array", 5, 0,
                   gleam_string("dynamic.array: a native tuple has at most 255 elements"));
  }
  gleam_value tuple = gleam_object_new(0, (uint8_t)count);
  size_t i = 0;
  for (gleam_value cell = list; cell != GLEAM_EMPTY_LIST; cell = gleam_list_tail(cell)) {
    gleam_set_field(tuple, i++, gleam_dup(gleam_list_head(cell)));
  }
  return tuple;
}

/* --- gleam/dynamic/decode ---------------------------------------------- */

/* decode.decode_error(expected, data): `[DecodeError(expected,
 * classify(data), [])]`. DecodeError is the only constructor of its type
 * (tag 0). */
static gleam_value decode_error(const char *expected, gleam_value data) {
  gleam_value error = gleam_object_new(0, 3);
  gleam_set_field(error, 0, gleam_string(expected));
  gleam_set_field(error, 1, gleam_string(classify(data)));
  gleam_set_field(error, 2, GLEAM_EMPTY_LIST);
  return gleam_list_cons(error, GLEAM_EMPTY_LIST);
}

/* `#(value, [])` (owned value). */
static gleam_value decoded(gleam_value value) { return gleam_tuple2(value, GLEAM_EMPTY_LIST); }

/* `dynamic.bool(_)`, or the word of a Bool (as in a record's fields). */
gleam_value gleam_stdlib_dynamic_decode_is_bool(gleam_value data) {
  return gleam_bool(gleam_is_dynamic_bool(data) || data == GLEAM_TRUE || data == GLEAM_FALSE);
}

/* The Bool of data that `is_bool` accepts. */
gleam_value gleam_stdlib_dynamic_decode_bool_value(gleam_value data) {
  if (gleam_is_dynamic_bool(data)) {
    return gleam_bool(gleam_header_of(data)->tag == GLEAM_DYNAMIC_TRUE);
  }
  return data;
}

gleam_value gleam_stdlib_dynamic_decode_is_int(gleam_value data) { return gleam_bool(is_int(data)); }

gleam_value gleam_stdlib_dynamic_decode_is_float(gleam_value data) {
  return gleam_bool(object_kind(data, GLEAM_KIND_FLOAT));
}

/* erlang:is_bitstring: Strings are bit arrays on Erlang. */
gleam_value gleam_stdlib_dynamic_decode_is_bit_array(gleam_value data) {
  return gleam_bool(object_kind(data, GLEAM_KIND_BITS) || object_kind(data, GLEAM_KIND_STRING));
}

/* gleam_stdlib:is_null: Erlang's nil, null and undefined atoms. */
gleam_value gleam_stdlib_dynamic_decode_is_null(gleam_value data) {
  return gleam_bool(gleam_is_dynamic_nil(data));
}

/* Strings and bit arrays are both binaries on Erlang, but not on native:
 * a byte-aligned bit array of UTF-8 decodes as a new String. */
gleam_value gleam_stdlib_dynamic_decode_decode_string(gleam_value data) {
  if (object_kind(data, GLEAM_KIND_STRING)) {
    return decoded(gleam_dup(data));
  }
  if (is_byte_aligned_bits(data)) {
    gleam_value string = bits_to_string(data);
    if (string != 0) {
      return decoded(string);
    }
  }
  return gleam_tuple2(gleam_string(""), decode_error("String", data));
}

/* A String decodes as a bit array of its bytes. */
gleam_value gleam_stdlib_dynamic_decode_decode_bit_array(gleam_value data) {
  if (object_kind(data, GLEAM_KIND_BITS)) {
    return decoded(gleam_dup(data));
  }
  if (object_kind(data, GLEAM_KIND_STRING)) {
    return decoded(gleam_bits_new((const uint8_t *)gleam_string_data(data),
                                  8 * (uint64_t)gleam_string_length(data)));
  }
  return gleam_tuple2(gleam_bits_alloc(0), decode_error("BitArray", data));
}

/* gleam_stdlib:key_to_string. */
gleam_value gleam_stdlib_dynamic_decode_key_to_string(gleam_value key) {
  if (is_int(key) || object_kind(key, GLEAM_KIND_FLOAT)) {
    /* Like integer_to_binary and float_to_binary(Float, [short]). */
    return gleam_inspect_untyped(key);
  }
  if (object_kind(key, GLEAM_KIND_STRING)) {
    return gleam_dup(key);
  }
  if (is_byte_aligned_bits(key)) {
    gleam_value string = bits_to_string(key);
    if (string != 0) {
      return string;
    }
  }
  const char *class = classify(key);
  size_t length = strlen(class);
  char text[32];
  text[0] = '<';
  memcpy(text + 1, class, length);
  text[length + 1] = '>';
  return gleam_string_new(text, length + 2);
}

/* The Lookup constructors, by tag. */
enum { LOOKUP_FOUND = 0, LOOKUP_MISSING = 1, LOOKUP_INVALID_INDEX = 2, LOOKUP_INVALID_KEY = 3 };

/* `Found(value)` (owned value). */
static gleam_value found(gleam_value value) {
  gleam_value lookup = gleam_object_new(LOOKUP_FOUND, 1);
  gleam_set_field(lookup, 0, value);
  return lookup;
}

/* gleam_stdlib:lookup_field: an Int indexes the first 8 elements of a list
 * and any field of a tuple (record fields count from 0, where Erlang's
 * index 0 is a record's constructor), any key indexes a dict. */
gleam_value gleam_stdlib_dynamic_decode_lookup_field(gleam_value data, gleam_value key) {
  int fits = 0;
  int64_t index = is_int(key) ? gleam_int_to_i64(key, &fits) : 0;
  int int_key = is_int(key);
  if (int_key && fits && index >= 0 && index < 8 && is_list_cell(data)) {
    gleam_value cell = data;
    for (int64_t i = 0; i < index && is_list_cell(cell); i++) {
      cell = gleam_list_tail(cell);
    }
    if (is_list_cell(cell)) {
      return found(gleam_dup(gleam_list_head(cell)));
    }
    return gleam_nullary(LOOKUP_INVALID_INDEX);
  }
  if (int_key && is_tuple(data)) {
    if (fits && index >= 0 && index < gleam_header_of(data)->count) {
      return found(gleam_field_value(data, (size_t)index));
    }
    return gleam_nullary(LOOKUP_MISSING);
  }
  if (gleam_is_dict(data)) {
    gleam_value value = gleam_rt_dict_get(data, key);
    return value == 0 ? gleam_nullary(LOOKUP_MISSING) : found(gleam_dup(value));
  }
  return gleam_nullary(int_key ? LOOKUP_INVALID_INDEX : LOOKUP_INVALID_KEY);
}

/* gleam_stdlib:decode_list: a list or a tuple, each element decoded with
 * `decode(element) -> #(value, errors)`; the first errors are prefixed
 * with the element's index by `prefix_errors(index, errors)`. */
gleam_value gleam_stdlib_dynamic_decode_decode_list(gleam_value data, gleam_value decode,
                                                    gleam_value prefix_errors) {
  int tuple = is_tuple(data);
  if (!tuple && !is_list_cell(data) && data != GLEAM_EMPTY_LIST) {
    return gleam_tuple2(GLEAM_EMPTY_LIST, decode_error("List", data));
  }
  size_t count = tuple ? gleam_header_of(data)->count : 0;
  gleam_value reversed = GLEAM_EMPTY_LIST;
  gleam_value cell = data;
  for (size_t index = 0; tuple ? index < count : is_list_cell(cell); index++) {
    gleam_value element =
        tuple ? gleam_field_value(data, index) : gleam_dup(gleam_list_head(cell));
    if (!tuple) {
      cell = gleam_list_tail(cell);
    }
    gleam_value result = gleam_rt_call1(gleam_dup(decode), element);
    gleam_value errors = gleam_field(result, 1);
    if (errors != GLEAM_EMPTY_LIST) {
      gleam_value prefix = gleam_rt_int_to_string(gleam_int((int64_t)index));
      gleam_value prefixed = gleam_rt_call2(gleam_dup(prefix_errors), prefix, gleam_dup(errors));
      gleam_drop(result);
      gleam_drop(reversed);
      return gleam_tuple2(GLEAM_EMPTY_LIST, prefixed);
    }
    reversed = gleam_list_cons(gleam_dup(gleam_field(result, 0)), reversed);
    gleam_drop(result);
  }
  gleam_value list = GLEAM_EMPTY_LIST;
  for (gleam_value c = reversed; c != GLEAM_EMPTY_LIST; c = gleam_list_tail(c)) {
    list = gleam_list_cons(gleam_dup(gleam_list_head(c)), list);
  }
  gleam_drop(reversed);
  return decoded(list);
}

/* gleam_stdlib:decode_dict: the entries of a dict, in iteration order,
 * passed to `decode(acc, key, value) -> #(acc, errors)` until one fails. */
gleam_value gleam_stdlib_dynamic_decode_decode_dict(gleam_value data, gleam_value decode) {
  if (!gleam_is_dict(data)) {
    return gleam_tuple2(gleam_rt_dict_new(), decode_error("Dict", data));
  }
  gleam_value acc = gleam_rt_dict_new();
  gleam_dict_iter iter;
  gleam_value key, value;
  gleam_rt_dict_iter_start(&iter, data);
  while (gleam_rt_dict_iter_next(&iter, &key, &value)) {
    gleam_value result = gleam_rt_call3(gleam_dup(decode), acc, gleam_dup(key), gleam_dup(value));
    if (gleam_field(result, 1) != GLEAM_EMPTY_LIST) {
      return result;
    }
    acc = gleam_dup(gleam_field(result, 0));
    gleam_drop(result);
  }
  return decoded(acc);
}
