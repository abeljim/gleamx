//// Processes: spawning many short-lived ones, each sending a message back.

import gleam/int
import gleam/io
import gleam/native/process.{type Subject}

const count = 200_000

pub fn main() {
  let parent = process.new_subject()
  spawn_all(parent, count)
  io.println(int.to_string(sum(parent, count, 0)))
}

fn spawn_all(parent: Subject(Int), n: Int) -> Nil {
  case n {
    0 -> Nil
    _ -> {
      process.spawn(fn() { process.send(parent, n) })
      spawn_all(parent, n - 1)
    }
  }
}

fn sum(inbox: Subject(Int), n: Int, total: Int) -> Int {
  case n {
    0 -> total
    _ -> sum(inbox, n - 1, total + process.receive_forever(inbox))
  }
}
