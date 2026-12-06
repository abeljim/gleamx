//// Messages: two processes sending an Int back and forth.

import gleam/int
import gleam/io
import gleam/native/process.{type Subject}

const rounds = 500_000

pub fn main() {
  let parent = process.new_subject()
  let pid =
    process.spawn_unlinked(fn() {
      let inbox = process.new_subject()
      process.send(parent, inbox)
      pong(inbox)
    })
  let assert Ok(child) = process.receive(parent, 5000)
  io.println(int.to_string(ping(child, process.new_subject(), 0)))
  process.kill(pid)
}

fn pong(inbox: Subject(#(Int, Subject(Int)))) -> Nil {
  let #(n, reply) = process.receive_forever(inbox)
  process.send(reply, n + 1)
  pong(inbox)
}

fn ping(
  child: Subject(#(Int, Subject(Int))),
  inbox: Subject(Int),
  n: Int,
) -> Int {
  case n >= rounds {
    True -> n
    False -> {
      process.send(child, #(n, inbox))
      ping(child, inbox, process.receive_forever(inbox))
    }
  }
}
