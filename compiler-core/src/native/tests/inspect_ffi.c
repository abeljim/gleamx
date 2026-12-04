/* C externals for the inspection tests (native/tests/inspect.rs). They
 * borrow their arguments and return owned values, like every external. */
#include "gleam_rt.h"

/* A bit array of `bit_length` bits, the bytes taken from a list of Ints. */
gleam_value inspect_ffi_bits(gleam_value bytes, gleam_value bit_length) {
  uint64_t bits = (uint64_t)gleam_int_value(bit_length);
  size_t byte_count = (size_t)((bits + 7) / 8);
  gleam_value result = gleam_bits_alloc(bits);
  uint8_t *data = gleam_bits_bytes(result);
  for (size_t i = 0; i < byte_count; i++) {
    data[i] = (uint8_t)gleam_int_value(gleam_list_head(bytes));
    bytes = gleam_list_tail(bytes);
  }
  /* The bits after the end of the last byte must be zero. */
  if (bits % 8 != 0) {
    data[byte_count - 1] &= (uint8_t)(0xFFu << (8 - bits % 8));
  }
  return result;
}

gleam_value inspect_ffi_untyped(gleam_value value) { return gleam_inspect_untyped(value); }

/* A dict of the pairs of a list, later ones replacing earlier ones. */
gleam_value inspect_ffi_dict(gleam_value entries) {
  gleam_value dict = gleam_rt_dict_new();
  for (; entries != GLEAM_EMPTY_LIST; entries = gleam_list_tail(entries)) {
    gleam_value pair = gleam_list_head(entries);
    gleam_value next =
        gleam_rt_dict_insert(dict, gleam_dup(gleam_field(pair, 0)), gleam_dup(gleam_field(pair, 1)));
    gleam_drop(dict);
    dict = next;
  }
  return dict;
}
