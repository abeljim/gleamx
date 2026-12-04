import exec_io

pub const name = "beta"

const offset = 200

fn helper(x: Int) -> Int {
  x * offset
}

pub fn run(x: Int) -> String {
  name <> ":" <> int(helper(x))
}

pub fn closure() -> fn(Int) -> String {
  fn(x) { name <> ":" <> int(helper(x + 1)) }
}

// The same private name as in `alpha`, implemented differently.
fn int(value: Int) -> String {
  "#" <> exec_io.int(value)
}
