import exec_io

pub fn main() -> Nil {
  exec_io.println("Hello, world!")
  exec_io.println(exec_io.int(42) <> " " <> exec_io.float(1.5))
  exec_io.println(exec_io.ints([1, 2, 3]))
}
