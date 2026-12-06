/* Native versions of the tests' Erlang externals. */
#include "gleam_rt.h"

/* lists:duplicate(N, Elem). */
gleam_value gleam_erlang_test_duplicate(gleam_value n, gleam_value element) {
  gleam_value list = gleam_list_empty();
  for (int64_t i = gleam_int_value(n); i > 0; i--) {
    list = gleam_list_cons(gleam_dup(element), list);
  }
  return list;
}

/* erlang:send(Pid, Message). */
gleam_value gleam_erlang_test_send(gleam_value pid, gleam_value message) {
  gleam_rt_send(pid, gleam_dup(message));
  return GLEAM_NIL;
}

/* gleam_erlang_test_ffi:assert_gleam_panic(F): the message of the panic F
 * raises. */
gleam_value gleam_erlang_test_assert_panic(gleam_value f) {
  gleam_value reason;
  if (gleam_rt_catch_panic_closure(gleam_dup(f), &reason)) {
    gleam_drop(reason);
    gleam_rt_panic(GLEAM_PANIC_PANIC, "gleam_erlang_test_ffi", 21, "assert_gleam_panic", 18, 0,
                   gleam_string("expected a panic"));
  }
  gleam_value message = gleam_dup(gleam_rt_dict_get(reason, gleam_rt_atom("message", 7)));
  gleam_drop(reason);
  return message;
}

gleam_value gleam_erlang_test_identity(gleam_value value) { return gleam_dup(value); }
