//// gleeunit's `main`, for this native-only package: runs every public
//// function whose name ends in `_test` in the test modules, each in a
//// process of its own (see `gleeunit_ffi.c`).

pub fn main() -> Nil {
  do_main()
}

@external(native, "./gleeunit_ffi.c", "gleeunit_native_main")
fn do_main() -> Nil
