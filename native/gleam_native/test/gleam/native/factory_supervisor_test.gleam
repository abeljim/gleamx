import gleam/list
import gleam/native/actor
import gleam/native/factory_supervisor as factory
import gleam/native/process.{type Subject}
import gleam/native/supervision
import gleam/native/supervisor_test.{
  Ended, began, ended, nothing_more, start_child, start_from_parent,
}
import gleam/native/tcp
import gleam/string

pub fn start_child_test() {
  let events = process.new_subject()
  let assert Ok(actor.Started(data: factory, ..)) =
    factory.worker_child(start_child(_, events))
    |> factory.start
  let assert Ok(actor.Started(pid: a, ..)) = factory.start_child(factory, "a")
  assert began(events, "a") == a
  let assert Ok(actor.Started(pid: b, ..)) = factory.start_child(factory, "b")
  assert began(events, "b") == b

  // Permanent children are restarted, with the same argument.
  process.kill(a)
  let _ = began(events, "a")
  process.send_exit(b)
  ended(events, "b")
  let _ = began(events, "b")
  nothing_more(events)
}

pub fn temporary_test() {
  let events = process.new_subject()
  let assert Ok(actor.Started(data: factory, ..)) =
    factory.worker_child(start_child(_, events))
    |> factory.restart_strategy(supervision.Temporary)
    |> factory.start
  let assert Ok(actor.Started(pid: a, ..)) = factory.start_child(factory, "a")
  let _ = began(events, "a")
  process.kill(a)
  nothing_more(events)
}

pub fn start_failure_test() {
  let assert Ok(actor.Started(data: factory, ..)) =
    factory.worker_child(fn(reason) {
      actor.new_with_initialiser(within: 100, run: fn(_) { Error(reason) })
      |> actor.start
    })
    |> factory.start
  let assert Error(actor.InitFailed("no")) = factory.start_child(factory, "no")
}

pub fn named_test() {
  let events = process.new_subject()
  let name = process.new_name()
  let assert Ok(_) =
    factory.worker_child(start_child(_, events))
    |> factory.named(name)
    |> factory.start
  let assert Ok(_) = factory.start_child(factory.get_by_name(name), "a")
  let _ = began(events, "a")
}

/// Its children are stopped when its parent exits.
pub fn shutdown_test() {
  let events = process.new_subject()
  let #(parent, pid) =
    start_from_parent(fn() {
      let assert Ok(actor.Started(pid:, data: factory)) =
        factory.worker_child(start_child(_, events))
        |> factory.start
      let assert Ok(_) = factory.start_child(factory, "a")
      let assert Ok(_) = factory.start_child(factory, "b")
      pid
    })
  let _ = began(events, "a")
  let _ = began(events, "b")
  let monitor = process.monitor(pid)
  process.kill(parent)
  let ended = [next_ended(events), next_ended(events)]
  assert list.sort(ended, string.compare) == ["a", "b"]
  let assert Ok(process.Killed) =
    process.new_selector()
    |> process.select_specific_monitor(monitor, fn(down) { down.reason })
    |> process.selector_receive(1000)
}

fn next_ended(events) -> String {
  let assert Ok(Ended(label)) = process.receive(events, 1000)
  label
}

/// A TCP server: each connection is handled by a temporary child, given
/// its socket. The connections close when the server stops.
pub fn supervised_connections_test() {
  let assert Ok(listener) = tcp.listen(on: "127.0.0.1", port: 0)
  let port = tcp.listener_port(listener)
  let #(server, _) =
    start_from_parent(fn() {
      let assert Ok(actor.Started(data: handlers, ..)) =
        factory.worker_child(start_handler)
        |> factory.restart_strategy(supervision.Temporary)
        |> factory.start
      process.spawn(fn() { accept_loop(listener, handlers) })
    })
  let assert Ok(first) = tcp.connect(to: "127.0.0.1", port:, within: 1000)
  let assert Ok(second) = tcp.connect(to: "127.0.0.1", port:, within: 1000)
  let assert Ok(Nil) = tcp.send(first, <<"one":utf8>>)
  let assert Ok(Nil) = tcp.send(second, <<"two":utf8>>)
  let assert Ok(<<"one":utf8>>) = tcp.receive_exact(first, 3, 1000)
  let assert Ok(<<"two":utf8>>) = tcp.receive_exact(second, 3, 1000)
  process.kill(server)
  let assert Error(tcp.Closed) = tcp.receive(first, within: 1000)
  let assert Error(tcp.Closed) = tcp.receive(second, within: 1000)
  tcp.close(first)
  tcp.close(second)
  tcp.close_listener(listener)
}

fn accept_loop(
  listener: tcp.ListenSocket,
  handlers: factory.Supervisor(tcp.Socket, Subject(Nil)),
) -> Nil {
  let assert Ok(socket) = tcp.accept_forever(listener)
  let assert Ok(actor.Started(pid:, data: serve)) =
    factory.start_child(handlers, socket)
  let assert Ok(Nil) = tcp.give(socket, pid)
  // It echoes once it has the socket: it could close it before otherwise.
  process.send(serve, Nil)
  accept_loop(listener, handlers)
}

fn start_handler(
  socket: tcp.Socket,
) -> Result(actor.Started(Subject(Nil)), actor.StartError) {
  actor.new(socket)
  |> actor.on_message(fn(socket, _serve) {
    echo_loop(socket)
    actor.stop()
  })
  |> actor.start
}

fn echo_loop(socket: tcp.Socket) -> Nil {
  case tcp.receive_forever(socket) {
    Ok(bytes) -> {
      let assert Ok(Nil) = tcp.send(socket, bytes)
      echo_loop(socket)
    }
    Error(_) -> tcp.close(socket)
  }
}
