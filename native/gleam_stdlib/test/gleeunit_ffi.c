/* The native test runner of gleeunit: runs every public function whose name
 * ends in `_test` in the test modules (the compiler lists them in
 * `gleam_rt_tests`), catching panics. Command line arguments, if any, limit
 * the run to the modules whose names contain one of them. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "gleam_rt.h"

/* Panics are reported by the runtime as they happen, so the reporting module
 * gets no panic values or files to read on this target. */
gleam_value gleeunit_native_error_nil(gleam_value ignored) {
  (void)ignored;
  return gleam_error(GLEAM_NIL);
}

static int ends_with(const char *string, const char *suffix) {
  size_t length = strlen(string);
  size_t suffix_length = strlen(suffix);
  return length >= suffix_length && strcmp(string + length - suffix_length, suffix) == 0;
}

static int selected(const char *module) {
  int argc = gleam_rt_argc();
  char **argv = gleam_rt_argv();
  if (argc <= 1) {
    return 1;
  }
  for (int i = 1; i < argc; i++) {
    if (strstr(module, argv[i]) != NULL) {
      return 1;
    }
  }
  return 0;
}

gleam_value gleeunit_native_main(void) {
  long passed = 0;
  long failed = 0;
  for (const gleam_rt_test *test = gleam_rt_tests; test->module != NULL; test++) {
    if (!ends_with(test->function, "_test") || !selected(test->module)) {
      continue;
    }
    gleam_value result;
    if (gleam_rt_catch_panic(test->run, &result)) {
      gleam_drop(result);
      passed++;
      fputs("\033[32m.\033[39m", stdout);
    } else {
      failed++;
      fflush(stdout);
      fprintf(stderr, "\033[31mFailed: %s.%s\033[39m\n\n", test->module, test->function);
    }
    fflush(stdout);
  }
  if (passed + failed == 0) {
    puts("\nNo tests found!");
    exit(1);
  }
  if (failed == 0) {
    printf("\n\033[32m%ld tests, no failures\033[39m\n", passed);
    return GLEAM_NIL;
  }
  printf("\n\033[31m%ld tests, %ld failures\033[39m\n", passed + failed, failed);
  fflush(stdout);
  exit(1);
}
