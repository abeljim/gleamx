/* C externals for the native codegen tests (native/tests/llvm.rs). They
 * borrow their arguments and return owned values, like every external. */
#include "gleam_rt.h"

#include <stdio.h>

gleam_value test_print_int(gleam_value value) {
  printf("%lld\n", (long long)gleam_int_value(value));
  return gleam_nil();
}

gleam_value test_print_float(gleam_value value) {
  printf("%g\n", gleam_float_value(value));
  return gleam_nil();
}

gleam_value test_print_string(gleam_value value) {
  fwrite(gleam_string_data(value), 1, gleam_string_length(value), stdout);
  putchar('\n');
  return gleam_nil();
}

gleam_value test_print_bool(gleam_value value) {
  puts(gleam_bool_value(value) ? "True" : "False");
  return gleam_nil();
}

gleam_value test_string_from_c(void) { return gleam_string("from C"); }

gleam_value test_float_from_c(void) { return gleam_float(0.5); }

/* The length of a list, without recursion. */
gleam_value test_list_length(gleam_value list) {
  int64_t length = 0;
  while (!gleam_list_is_empty(list)) {
    length++;
    list = gleam_list_tail(list);
  }
  return gleam_int(length);
}

/* The sum of a list of Ints. */
gleam_value test_list_sum(gleam_value list) {
  int64_t sum = 0;
  for (; !gleam_list_is_empty(list); list = gleam_list_tail(list)) {
    sum += gleam_int_value(gleam_list_head(list));
  }
  return gleam_int(sum);
}

/* [1, 2, ..., n] */
gleam_value test_make_list(gleam_value n) {
  gleam_value list = gleam_list_empty();
  for (int64_t i = gleam_int_value(n); i > 0; i--) {
    list = gleam_list_cons(gleam_int(i), list);
  }
  return list;
}

/* #(a, b): the arguments are borrowed, so the tuple takes new references. */
gleam_value test_make_pair(gleam_value a, gleam_value b) {
  return gleam_tuple2(gleam_dup(a), gleam_dup(b));
}

/* Ok(value) */
gleam_value test_ok(gleam_value value) { return gleam_ok(gleam_dup(value)); }

/* Error(n * 10) */
gleam_value test_error_times_ten(gleam_value n) {
  return gleam_error(gleam_int(gleam_int_value(n) * 10));
}

/* The tag of any value. */
gleam_value test_tag(gleam_value value) { return gleam_int(gleam_tag(value)); }

/* The argument itself (a new reference): makes a UtfCodepoint of an Int. */
gleam_value test_identity(gleam_value value) { return gleam_dup(value); }
