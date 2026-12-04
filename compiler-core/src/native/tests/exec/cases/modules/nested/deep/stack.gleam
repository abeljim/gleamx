import exec_io

pub const default_size = 0

pub opaque type Stack(a) {
  Stack(items: List(a), size: Int)
}

pub fn new() -> Stack(a) {
  Stack([], default_size)
}

pub fn push(stack: Stack(a), item: a) -> Stack(a) {
  Stack(items: [item, ..stack.items], size: stack.size + 1)
}

pub fn pop(stack: Stack(a)) -> Result(#(a, Stack(a)), Nil) {
  case stack.items {
    [] -> Error(Nil)
    [top, ..rest] -> Ok(#(top, Stack(..stack, items: rest, size: stack.size - 1)))
  }
}

pub fn size(stack: Stack(a)) -> Int {
  stack.size
}

pub fn to_list(stack: Stack(a)) -> List(a) {
  stack.items
}

pub fn describe(stack: Stack(Int)) -> String {
  "Stack of " <> exec_io.int(stack.size) <> ": " <> exec_io.ints(stack.items)
}
