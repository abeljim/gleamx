//// TCP: clients sending 64 bytes to an echo server and waiting for them back,
//// over the loopback interface.

import gleam/int
import gleam/io
import gleam/list
import gleam/native/process
import gleam/native/tcp.{type ListenSocket, type Socket}

const clients = 50

const round_trips = 2000

pub fn main() {
  let assert Ok(listener) = tcp.listen(on: "127.0.0.1", port: 0)
  let port = tcp.listener_port(listener)
  process.spawn_unlinked(fn() { accept_loop(listener) })
  let parent = process.new_subject()
  list.repeat(Nil, clients)
  |> list.each(fn(_) {
    process.spawn(fn() {
      let assert Ok(socket) = tcp.connect(to: "127.0.0.1", port:, within: 5000)
      process.send(parent, client(socket, round_trips, 0))
    })
  })
  let total =
    list.repeat(Nil, clients)
    |> list.fold(0, fn(total, _) { total + process.receive_forever(parent) })
  io.println(int.to_string(total))
}

fn client(socket: Socket, left: Int, done: Int) -> Int {
  case left {
    0 -> done
    _ -> {
      let message = <<left:size(512)>>
      let assert Ok(Nil) = tcp.send(socket, message)
      let assert Ok(echoed) = tcp.receive_exact(socket, 64, 5000)
      let assert True = echoed == message
      client(socket, left - 1, done + 1)
    }
  }
}

fn accept_loop(listener: ListenSocket) -> Nil {
  let assert Ok(socket) = tcp.accept_forever(listener)
  let handler = process.spawn_unlinked(fn() { echo_loop(socket) })
  let assert Ok(Nil) = tcp.give(socket, handler)
  accept_loop(listener)
}

fn echo_loop(socket: Socket) -> Nil {
  case tcp.receive_forever(socket) {
    Ok(bytes) -> {
      let assert Ok(Nil) = tcp.send(socket, bytes)
      echo_loop(socket)
    }
    Error(_) -> Nil
  }
}
