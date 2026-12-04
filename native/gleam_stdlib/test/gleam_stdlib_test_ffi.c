/* Native externals of the standard library's tests. */
#include "gleam_rt.h"

gleam_value gleam_stdlib_test_identity(gleam_value value) { return gleam_dup(value); }
