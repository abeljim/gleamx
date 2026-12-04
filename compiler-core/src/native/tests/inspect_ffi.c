/* C externals for the inspection tests (native/tests/inspect.rs). They
 * borrow their arguments and return owned values, like every external. */
#include "gleam_rt.h"

/* A bit array of `bit_length` bits, the bytes taken from a list of Ints. */
gleam_value inspect_ffi_bits(gleam_value bytes, gleam_value bit_length) {
  uint64_t bits = (uint64_t)gleam_int_value(bit_length);
  size_t byte_count = (size_t)((bits + 7) / 8);
  gleam_header *header =
      gleam_object_alloc(GLEAM_KIND_BITS, 0, 0, sizeof(uint64_t) + byte_count);
  memcpy(header + 1, &bits, sizeof(uint64_t));
  unsigned char *data = (unsigned char *)(header + 1) + sizeof(uint64_t);
  for (size_t i = 0; i < byte_count; i++) {
    data[i] = (unsigned char)gleam_int_value(gleam_list_head(bytes));
    bytes = gleam_list_tail(bytes);
  }
  return gleam_from_pointer(header);
}

gleam_value inspect_ffi_untyped(gleam_value value) { return gleam_inspect_untyped(value); }
