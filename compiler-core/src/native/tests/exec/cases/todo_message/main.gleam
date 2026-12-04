import exec_io.{println}

pub type Op {
  Add
  Sub
  Mul
}

fn run(op: Op, a: Int, b: Int) -> Int {
  case op {
    Add -> a + b
    Sub -> a - b
    Mul -> todo as "multiplication"
  }
}

pub fn main() -> Nil {
  println(exec_io.int(run(Add, 1, 2)))
  println(exec_io.int(run(Sub, 1, 2)))
  println(exec_io.int(run(Mul, 1, 2)))
}
