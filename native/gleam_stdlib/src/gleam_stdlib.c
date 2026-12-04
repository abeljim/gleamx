#include "gleam_rt.h"

gleam_value gleam_stdlib_identity(gleam_value value) { return gleam_dup(value); }

gleam_value gleam_stdlib_io_print(gleam_value a0) {
  gleam_rt_panic(GLEAM_PANIC_TODO, "src/gleam/io.gleam", 18, "gleam_stdlib_io_print", 21, 0, gleam_string("native gleam_stdlib_io_print is not implemented"));
}

gleam_value gleam_stdlib_io_print_error(gleam_value a0) {
  gleam_rt_panic(GLEAM_PANIC_TODO, "src/gleam/io.gleam", 18, "gleam_stdlib_io_print_error", 27, 0, gleam_string("native gleam_stdlib_io_print_error is not implemented"));
}

gleam_value gleam_stdlib_io_println(gleam_value a0) {
  gleam_rt_panic(GLEAM_PANIC_TODO, "src/gleam/io.gleam", 18, "gleam_stdlib_io_println", 23, 0, gleam_string("native gleam_stdlib_io_println is not implemented"));
}

gleam_value gleam_stdlib_io_println_error(gleam_value a0) {
  gleam_rt_panic(GLEAM_PANIC_TODO, "src/gleam/io.gleam", 18, "gleam_stdlib_io_println_error", 29, 0, gleam_string("native gleam_stdlib_io_println_error is not implemented"));
}
