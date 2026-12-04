pub const name = "alpha"

const offset = 100

fn helper(x: Int) -> Int {
  x + offset
}

pub fn run(x: Int) -> String {
  name <> ":" <> int(helper(x))
}

pub fn closure() -> fn(Int) -> String {
  fn(x) { name <> ":" <> int(helper(x * 2)) }
}

@external(erlang, "exec_ffi", "int_to_string")
@external(native, "./exec_ffi.c", "exec_int_to_string")
fn int(value: Int) -> String
