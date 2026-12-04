//// `main` returning a heap value: the entry drops it.

import exec_io

pub type Result2 {
  Result2(values: List(String), closure: fn() -> String)
}

pub fn main() -> Result2 {
  exec_io.println("returning")
  let suffix = "!"
  Result2(["a" <> suffix, "b"], fn() { "c" <> suffix })
}
