#include <stdio.h>

#include "gleam_rt.h"

/* Externals borrow their arguments and return an owned value. */
gleam_value print(gleam_value text) {
  fwrite(gleam_string_data(text), 1, gleam_string_length(text), stdout);
  fflush(stdout);
  return GLEAM_NIL;
}
