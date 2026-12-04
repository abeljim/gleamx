/* C externals for the native codegen tests (native/tests/llvm.rs). They
 * borrow their arguments and return owned values, like every external. */
#include "gleam_rt.h"

#include <stdio.h>

gleam_value test_print_int(gleam_value value) {
  gleam_value digits = gleam_rt_int_to_string(value);
  printf("%.*s\n", (int)gleam_string_length(digits), gleam_string_data(digits));
  gleam_drop(digits);
  return gleam_nil();
}

static void print_int_line(gleam_value value, const char *what, int flag) {
  gleam_value digits = gleam_rt_int_to_string(value);
  printf("%.*s %s %d\n", (int)gleam_string_length(digits), gleam_string_data(digits), what, flag);
  gleam_drop(digits);
}

/* Checks the Int helpers of gleam_rt.h, printing what they return, and
 * returns `big + 1`. */
gleam_value test_int_helpers(gleam_value big) {
  gleam_value max = gleam_int(INT64_MAX);
  gleam_value min = gleam_int(INT64_MIN);
  int fits;
  int64_t value = gleam_int_to_i64(max, &fits);
  print_int_line(max, "fits", fits && value == INT64_MAX);
  value = gleam_int_to_i64(min, &fits);
  print_int_line(min, "fits", fits && value == INT64_MIN && gleam_int_fits_i64(min));
  gleam_value fixnum = gleam_int(GLEAM_FIXNUM_MAX);
  gleam_value not_fixnum = gleam_int(GLEAM_FIXNUM_MAX + 1);
  print_int_line(fixnum, "fixnum", gleam_int_is_fixnum(fixnum));
  print_int_line(not_fixnum, "fixnum", gleam_int_is_fixnum(not_fixnum));
  gleam_value digits = gleam_rt_int_to_string(big);
  printf("%.*s fits %d low %lld\n", (int)gleam_string_length(digits), gleam_string_data(digits),
         gleam_int_fits_i64(big), (long long)gleam_int_value(big));
  gleam_value parsed = gleam_rt_int_from_string(gleam_string_data(digits), gleam_string_length(digits));
  gleam_value small = gleam_rt_int_from_string("+42", 3);
  printf("from_string %d %d %d\n", gleam_rt_int_compare(parsed, big) == 0,
         small == gleam_int(42), gleam_rt_int_from_string("4x", 2) == 0);
  gleam_drop(digits);
  gleam_drop(parsed);
  gleam_drop(max);
  gleam_drop(min);
  gleam_drop(not_fixnum);
  gleam_value one = gleam_int(1);
  return gleam_rt_int_add(big, one);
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

/* Calls the closure `f` twice with `a` and `b`, printing the Int results. */
gleam_value test_call2(gleam_value f, gleam_value a, gleam_value b) {
  for (int i = 0; i < 2; i++) {
    gleam_value result = gleam_rt_call2(gleam_dup(f), gleam_dup(a), gleam_dup(b));
    test_print_int(result);
    gleam_drop(result);
  }
  return gleam_nil();
}

/* Runs every function of `gleam_rt_tests`, catching panics. */
gleam_value test_run_tests(void) {
  for (const gleam_rt_test *test = gleam_rt_tests; test->module != NULL; test++) {
    gleam_value result;
    if (gleam_rt_catch_panic(test->run, &result)) {
      gleam_value text = gleam_inspect_untyped(result);
      printf("%s.%s returned %.*s\n", test->module, test->function,
             (int)gleam_string_length(text), gleam_string_data(text));
      gleam_drop(text);
      gleam_drop(result);
    } else {
      printf("%s.%s panicked\n", test->module, test->function);
    }
    fflush(stdout);
  }
  return gleam_nil();
}
