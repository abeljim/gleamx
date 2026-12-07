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

#include <fcntl.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

/* Drops the file at `path` (a String) from the page cache, as far as the
 * system lets it: reading it then waits for the disk. Returns Nil. */
gleam_value gleam_native_test_evict(gleam_value path) {
  size_t length = gleam_string_length(path);
  char *c_path = (char *)malloc(length + 1);
  if (c_path == NULL) {
    abort();
  }
  memcpy(c_path, gleam_string_data(path), length);
  c_path[length] = '\0';
  int fd = open(c_path, O_RDONLY);
  free(c_path);
  if (fd >= 0) {
    fdatasync(fd);
#if defined(POSIX_FADV_DONTNEED)
    posix_fadvise(fd, 0, 0, POSIX_FADV_DONTNEED);
#endif
    close(fd);
  }
  return GLEAM_NIL;
}
