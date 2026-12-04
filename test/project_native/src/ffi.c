#include <stdio.h>
#include <string.h>

#include "gleam_rt.h"

/* A String is a pointer to a STRING object: an 8-byte header, the uint64_t
 * byte length, then the UTF-8 bytes (see docs/native-backend.md). Externals
 * borrow their arguments and return an owned value. */
gleam_value print(gleam_value text) {
  const unsigned char *object = (const unsigned char *)(uintptr_t)text;
  uint64_t length;
  memcpy(&length, object + 8, sizeof length);
  fwrite(object + 16, 1, length, stdout);
  fflush(stdout);
  /* Nil is constructor tag 0 as an immediate: (0 << 1) | 1. */
  return 1;
}
