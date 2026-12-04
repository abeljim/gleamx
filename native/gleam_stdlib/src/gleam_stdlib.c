#include <stdio.h>

#include "gleam_rt.h"

gleam_value gleam_stdlib_identity(gleam_value value) { return gleam_dup(value); }

/* gleam/io. stdout stays buffered (the runtime flushes it before writing
 * to stderr itself, for panics and `echo`, and at exit); writing to stderr
 * flushes stdout first, so that the two interleave as written. */

static void write_string(FILE *stream, gleam_value string, int newline) {
  if (stream == stderr) {
    fflush(stdout);
  }
  fwrite(gleam_string_data(string), 1, gleam_string_length(string), stream);
  if (newline) {
    fputc('\n', stream);
  }
  if (stream == stderr) {
    fflush(stderr);
  }
}

gleam_value gleam_stdlib_io_print(gleam_value string) {
  write_string(stdout, string, 0);
  return GLEAM_NIL;
}

gleam_value gleam_stdlib_io_print_error(gleam_value string) {
  write_string(stderr, string, 0);
  return GLEAM_NIL;
}

gleam_value gleam_stdlib_io_println(gleam_value string) {
  write_string(stdout, string, 1);
  return GLEAM_NIL;
}

gleam_value gleam_stdlib_io_println_error(gleam_value string) {
  write_string(stderr, string, 1);
  return GLEAM_NIL;
}
