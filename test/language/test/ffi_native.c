/* Native externals of the language tests (see ffi.gleam). Externals borrow
 * their arguments and return owned values. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>

#include "gleam_rt.h"

gleam_value print(gleam_value string) {
  fwrite(gleam_string_data(string), 1, gleam_string_length(string), stdout);
  fflush(stdout);
  return GLEAM_NIL;
}

gleam_value append(gleam_value a, gleam_value b) {
  size_t a_length = gleam_string_length(a);
  size_t b_length = gleam_string_length(b);
  char *bytes = malloc(a_length + b_length + 1);
  if (bytes == NULL) {
    abort();
  }
  memcpy(bytes, gleam_string_data(a), a_length);
  memcpy(bytes + a_length, gleam_string_data(b), b_length);
  gleam_value result = gleam_string_new(bytes, a_length + b_length);
  free(bytes);
  return result;
}

/* The value's type is not known here, so this prints from the word alone. */
gleam_value to_string(gleam_value value) { return gleam_inspect_untyped(value); }

gleam_value file_exists(gleam_value path) {
  size_t length = gleam_string_length(path);
  char *c_path = malloc(length + 1);
  if (c_path == NULL) {
    abort();
  }
  memcpy(c_path, gleam_string_data(path), length);
  c_path[length] = '\0';
  struct stat info;
  int exists = stat(c_path, &info) == 0 && S_ISREG(info.st_mode);
  free(c_path);
  return gleam_bool(exists);
}

gleam_value halt(gleam_value code) {
  fflush(stdout);
  exit((int)gleam_int_value(code));
}

gleam_value to_dynamic(gleam_value value) { return gleam_dup(value); }

gleam_value to_codepoint(gleam_value value) { return value; }
