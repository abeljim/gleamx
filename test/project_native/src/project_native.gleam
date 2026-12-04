@external(native, "./ffi.c", "print")
fn print(text: String) -> Nil

pub fn main() -> Nil {
  print("Hello, from the native target!\n")
}
