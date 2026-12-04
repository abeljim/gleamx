/* C externals of `exec_io.gleam`, for the native execution tests. They
 * borrow their arguments and return owned values. */
#include "gleam_rt.h"

#include <stdio.h>
#include <stdlib.h>

gleam_value exec_print(gleam_value text) {
  fwrite(gleam_string_data(text), 1, gleam_string_length(text), stdout);
  return gleam_nil();
}

gleam_value exec_int_to_string(gleam_value value) {
  char buffer[32];
  int length = snprintf(buffer, sizeof buffer, "%lld", (long long)gleam_int_value(value));
  return gleam_string_new(buffer, (size_t)length);
}

static gleam_value format_float(const char *format, gleam_value value) {
  double x = gleam_float_value(value);
  int length = snprintf(NULL, 0, format, x);
  char *buffer = malloc((size_t)length + 1);
  if (buffer == NULL) {
    abort();
  }
  snprintf(buffer, (size_t)length + 1, format, x);
  gleam_value string = gleam_string_new(buffer, (size_t)length);
  free(buffer);
  return string;
}

gleam_value exec_float_to_string(gleam_value value) { return format_float("%.6f", value); }

gleam_value exec_float_exact(gleam_value value) { return format_float("%.16e", value); }

gleam_value exec_identity(gleam_value value) { return gleam_dup(value); }
