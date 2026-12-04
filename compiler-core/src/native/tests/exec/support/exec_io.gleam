//// Output helpers for the native execution tests (`native/tests/exec.rs`).
//// Every case can `import exec_io`. The externals are implemented in C
//// (`exec_ffi.c`), in Erlang (`exec_ffi.erl`, for `regenerate.sh`) and in
//// the NIR interpreter (`exec.rs`), with the same output on all three.

@external(erlang, "exec_ffi", "print")
@external(native, "./exec_ffi.c", "exec_print")
pub fn print(text: String) -> Nil

pub fn println(text: String) -> Nil {
  print(text <> "\n")
}

/// The decimal digits of an Int.
@external(erlang, "exec_ffi", "int_to_string")
@external(native, "./exec_ffi.c", "exec_int_to_string")
pub fn int(value: Int) -> String

/// A Float with 6 digits after the point, like C's `%.6f`.
@external(erlang, "exec_ffi", "float_to_string")
@external(native, "./exec_ffi.c", "exec_float_to_string")
pub fn float(value: Float) -> String

/// A Float with all its digits, like C's `%.16e`.
@external(erlang, "exec_ffi", "float_exact")
@external(native, "./exec_ffi.c", "exec_float_exact")
pub fn float_exact(value: Float) -> String

/// Its argument, through an external: externals borrow their arguments and
/// return owned values.
@external(erlang, "exec_ffi", "identity")
@external(native, "./exec_ffi.c", "exec_identity")
pub fn identity(value: a) -> a

pub fn bool(value: Bool) -> String {
  case value {
    True -> "True"
    False -> "False"
  }
}

/// `[1, 2, 3]`
pub fn ints(values: List(Int)) -> String {
  list(values, int)
}

/// `[a, b, c]`, each element shown with `show`.
pub fn list(values: List(a), show: fn(a) -> String) -> String {
  "[" <> join(values, show, "") <> "]"
}

fn join(values: List(a), show: fn(a) -> String, acc: String) -> String {
  case values {
    [] -> acc
    [value] -> acc <> show(value)
    [value, ..rest] -> join(rest, show, acc <> show(value) <> ", ")
  }
}
