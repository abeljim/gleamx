//// Parallelism: 64 processes computing at once (`fib`), then sending their
//// results back. Compare `GLEAM_RT_SCHEDULERS=1` with the default, a
//// scheduler per core.

import gleam/int
import gleam/io
import gleam/native/process.{type Subject}

const workers = 64

pub fn main() {
  let parent = process.new_subject()
  int.range(from: 0, to: workers, with: Nil, run: fn(_, _) {
    process.spawn(fn() { process.send(parent, fib(27)) })
    Nil
  })
  io.println(int.to_string(sum(parent, workers, 0)))
}

fn sum(inbox: Subject(Int), n: Int, total: Int) -> Int {
  case n {
    0 -> total
    _ -> sum(inbox, n - 1, total + process.receive_forever(inbox))
  }
}

fn fib(n: Int) -> Int {
  case n < 2 {
    True -> n
    False -> fib(n - 1) + fib(n - 2)
  }
}
