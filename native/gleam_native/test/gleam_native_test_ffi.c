/* Externals of the tests. */
#include "gleam_rt.h"

/* The message of the panic `f` raises: its exit reason is
 * Abnormal(message). */
gleam_value gleam_native_test_assert_panic(gleam_value f) {
  gleam_value reason;
  if (gleam_rt_catch_panic_closure(gleam_dup(f), &reason)) {
    gleam_drop(reason);
    gleam_rt_panic(GLEAM_PANIC_PANIC, "gleam_native_test_ffi", 21, "assert_panic", 12, 0,
                   gleam_string("expected a panic"));
  }
  gleam_value message = gleam_dup(gleam_field(reason, 0));
  gleam_drop(reason);
  return message;
}
