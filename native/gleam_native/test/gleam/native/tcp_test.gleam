import gleam/bit_array
import gleam/int
import gleam/list
import gleam/native/process
import gleam/native/tcp.{type ListenSocket, type Socket}
import gleam/result

/// A listener on a free port of the loopback interface.
fn listener() -> #(ListenSocket, Int) {
  let assert Ok(listener) = tcp.listen(on: "127.0.0.1", port: 0)
  #(listener, tcp.listener_port(listener))
}

/// Serves `listener` in a new process: each connection gets a process of its
/// own, given its socket, echoing what it receives.
fn echo_server(listener: ListenSocket) -> process.Pid {
  process.spawn_unlinked(fn() { accept_loop(listener) })
}

fn accept_loop(listener: ListenSocket) -> Nil {
  case tcp.accept_forever(listener) {
    Ok(socket) -> {
      let assert Ok(_) = start_with(socket, echo_loop)
      accept_loop(listener)
    }
    Error(_) -> Nil
  }
}

/// Starts a process running `run` with `socket`, once it is given the
/// socket: processes run in parallel, and it could be done with the socket
/// before it is given otherwise.
pub fn start_with(
  socket: Socket,
  run: fn(Socket) -> Nil,
) -> Result(process.Pid, Nil) {
  let reply = process.new_subject()
  let pid =
    process.spawn_unlinked(fn() {
      let given = process.new_subject()
      process.send(reply, given)
      case process.receive_forever(given) {
        True -> run(socket)
        False -> Nil
      }
    })
  let given = process.receive_forever(reply)
  let result = tcp.give(socket, pid)
  process.send(given, result == Ok(Nil))
  result |> result.map(fn(_) { pid })
}

fn echo_loop(socket: Socket) -> Nil {
  case tcp.receive_forever(socket) {
    Ok(bytes) -> {
      let assert Ok(Nil) = tcp.send(socket, bytes)
      echo_loop(socket)
    }
    Error(_) -> tcp.close(socket)
  }
}

pub fn echo_test() {
  let #(listener, port) = listener()
  let server = echo_server(listener)
  let assert Ok(socket) = tcp.connect(to: "127.0.0.1", port:, within: 1000)
  let assert Ok(Nil) = tcp.send(socket, <<"hello":utf8>>)
  let assert Ok(<<"hello":utf8>>) = tcp.receive_exact(socket, 5, 1000)
  let assert Ok(Nil) = tcp.send(socket, <<"again":utf8>>)
  let assert Ok(<<"again":utf8>>) = tcp.receive_exact(socket, 5, 1000)
  tcp.close(socket)
  process.kill(server)
}

/// Many clients at once, each in its own process.
pub fn many_clients_test() {
  let #(listener, port) = listener()
  let server = echo_server(listener)
  let parent = process.new_subject()
  let clients = 200
  int.range(from: 0, to: clients, with: Nil, run: fn(_, i) {
    process.spawn(fn() {
      let assert Ok(socket) = tcp.connect(to: "127.0.0.1", port:, within: 5000)
      let message = <<i:32>>
      let assert Ok(Nil) = tcp.send(socket, message)
      let assert Ok(echoed) = tcp.receive_exact(socket, 4, 5000)
      process.send(parent, echoed == message)
      tcp.close(socket)
    })
    Nil
  })
  let results =
    list.repeat(Nil, clients)
    |> list.map(fn(_) {
      let assert Ok(ok) = process.receive(parent, 10_000)
      ok
    })
  assert list.all(results, fn(ok) { ok })
  process.kill(server)
}

/// More than the system's buffers hold: sending waits for room while
/// another process of the same side receives.
pub fn large_transfer_test() {
  let #(listener, port) = listener()
  let server = echo_server(listener)
  let assert Ok(socket) = tcp.connect(to: "127.0.0.1", port:, within: 1000)
  let size = 4_000_000
  let data = bit_array.concat(list.repeat(<<0, 1, 2, 3, 4, 5, 6, 7>>, size / 8))
  let parent = process.new_subject()
  process.spawn(fn() {
    process.send(parent, tcp.receive_exact(socket, size, 10_000))
  })
  let assert Ok(Nil) = tcp.send(socket, data)
  let assert Ok(Ok(received)) = process.receive(parent, 10_000)
  assert received == data
  tcp.close(socket)
  process.kill(server)
}

pub fn timeout_test() {
  let #(listener, port) = listener()
  let assert Error(tcp.Timeout) = tcp.accept(listener, within: 10)
  let assert Ok(client) = tcp.connect(to: "127.0.0.1", port:, within: 1000)
  let assert Ok(server_side) = tcp.accept(listener, within: 1000)
  let assert Error(tcp.Timeout) = tcp.receive(client, within: 10)
  let assert Error(tcp.Timeout) = tcp.receive_exact(server_side, 1, 0)
  tcp.close(client)
  tcp.close(server_side)
  tcp.close_listener(listener)
}

pub fn connection_refused_test() {
  let #(listener, port) = listener()
  tcp.close_listener(listener)
  let assert Error(tcp.ConnectionRefused) =
    tcp.connect(to: "127.0.0.1", port:, within: 1000)
}

pub fn address_in_use_test() {
  let #(listener, port) = listener()
  let assert Error(tcp.AddressInUse) = tcp.listen(on: "127.0.0.1", port:)
  tcp.close_listener(listener)
}

pub fn host_lookup_test() {
  let #(listener, port) = listener()
  let assert Ok(socket) = tcp.connect(to: "localhost", port:, within: 5000)
  tcp.close(socket)
  tcp.close_listener(listener)
  let assert Error(tcp.HostNotFound) =
    tcp.connect(to: "no-such-host.invalid", port:, within: 5000)
}

/// The other side closing, or shutting down, ends what this side receives.
pub fn closed_by_peer_test() {
  let #(listener, port) = listener()
  let assert Ok(client) = tcp.connect(to: "127.0.0.1", port:, within: 1000)
  let assert Ok(server_side) = tcp.accept(listener, within: 1000)
  let assert Ok(Nil) = tcp.send(server_side, <<"bye":utf8>>)
  let assert Ok(Nil) = tcp.shutdown(server_side)
  let assert Ok(<<"bye":utf8>>) = tcp.receive_exact(client, 3, 1000)
  let assert Error(tcp.Closed) = tcp.receive(client, within: 1000)
  tcp.close(server_side)
  tcp.close(client)
  let assert Error(tcp.Closed) = tcp.send(client, <<1>>)
  tcp.close_listener(listener)
}

/// A process's sockets close when it exits, unless it gave them away.
pub fn sockets_close_with_their_process_test() {
  let #(listener, port) = listener()
  process.spawn_unlinked(fn() {
    let assert Ok(_socket) = tcp.connect(to: "127.0.0.1", port:, within: 1000)
    Nil
  })
  let assert Ok(server_side) = tcp.accept(listener, within: 1000)
  let assert Error(tcp.Closed) = tcp.receive(server_side, within: 1000)
  tcp.close(server_side)

  let parent = process.new_subject()
  process.spawn_unlinked(fn() {
    let assert Ok(socket) = tcp.connect(to: "127.0.0.1", port:, within: 1000)
    let keeper = process.spawn_unlinked(process.sleep_forever)
    let assert Ok(Nil) = tcp.give(socket, keeper)
    process.send(parent, keeper)
  })
  let assert Ok(keeper) = process.receive(parent, 1000)
  let assert Ok(server_side) = tcp.accept(listener, within: 1000)
  let assert Error(tcp.Timeout) = tcp.receive(server_side, within: 20)
  process.kill(keeper)
  let assert Error(tcp.Closed) = tcp.receive(server_side, within: 1000)
  tcp.close(server_side)
  tcp.close_listener(listener)
}

/// Closing a socket wakes the process waiting to receive from it.
pub fn close_wakes_receiver_test() {
  let #(listener, port) = listener()
  let assert Ok(client) = tcp.connect(to: "127.0.0.1", port:, within: 1000)
  let parent = process.new_subject()
  process.spawn(fn() { process.send(parent, tcp.receive_forever(client)) })
  process.sleep(10)
  tcp.close(client)
  let assert Ok(Error(tcp.Closed)) = process.receive(parent, 1000)
  tcp.close_listener(listener)
}

type Event {
  Readable
  Told(String)
}

/// A process waits for its socket and its messages at once.
pub fn notify_readable_test() {
  let #(listener, port) = listener()
  let assert Ok(client) = tcp.connect(to: "127.0.0.1", port:, within: 1000)
  let assert Ok(server_side) = tcp.accept(listener, within: 1000)
  let readable = process.new_subject()
  let told = process.new_subject()
  let selector =
    process.new_selector()
    |> process.select_map(readable, fn(_) { Readable })
    |> process.select_map(told, Told)
  let assert Ok(Nil) = tcp.notify_readable(server_side, readable)
  // Nothing to receive yet: other messages come first.
  process.send(told, "first")
  let assert Ok(Told("first")) = process.selector_receive(selector, 1000)
  let assert Error(Nil) = process.selector_receive(selector, 20)
  let assert Ok(Nil) = tcp.send(client, <<"bytes":utf8>>)
  let assert Ok(Readable) = process.selector_receive(selector, 1000)
  let assert Ok(<<"bytes":utf8>>) = tcp.receive(server_side, within: 0)
  // Bytes sent before asking are notified at once.
  let assert Ok(Nil) = tcp.send(client, <<"more":utf8>>)
  process.sleep(10)
  let assert Ok(Nil) = tcp.notify_readable(server_side, readable)
  let assert Ok(Readable) = process.selector_receive(selector, 1000)
  let assert Ok(<<"more":utf8>>) = tcp.receive(server_side, within: 0)
  // The peer closing is notified too.
  let assert Ok(Nil) = tcp.notify_readable(server_side, readable)
  tcp.close(client)
  let assert Ok(Readable) = process.selector_receive(selector, 1000)
  let assert Error(tcp.Closed) = tcp.receive(server_side, within: 0)
  tcp.close(server_side)
  tcp.close_listener(listener)
}

/// A request is cancelled by asking again: one message comes.
pub fn notify_readable_again_test() {
  let #(listener, port) = listener()
  let assert Ok(client) = tcp.connect(to: "127.0.0.1", port:, within: 1000)
  let assert Ok(server_side) = tcp.accept(listener, within: 1000)
  let first = process.new_subject()
  let second = process.new_subject()
  let assert Ok(Nil) = tcp.notify_readable(server_side, first)
  let assert Ok(Nil) = tcp.notify_readable(server_side, second)
  let assert Ok(Nil) = tcp.send(client, <<1>>)
  let assert Ok(Nil) = process.receive(second, 1000)
  let assert Error(Nil) = process.receive(first, 20)
  // Bytes left to receive are notified at once.
  let assert Ok(Nil) = tcp.notify_readable(server_side, first)
  let assert Ok(Nil) = process.receive(first, 1000)
  let assert Ok(<<1>>) = tcp.receive(server_side, within: 0)
  // Another process cannot ask while one waits.
  let assert Ok(Nil) = tcp.notify_readable(server_side, first)
  let parent = process.new_subject()
  process.spawn(fn() {
    process.send(
      parent,
      tcp.notify_readable(server_side, process.new_subject()),
    )
  })
  let assert Ok(Error(tcp.Failed(_))) = process.receive(parent, 1000)
  let assert Error(Nil) = process.receive(first, 20)
  tcp.close(client)
  tcp.close(server_side)
  tcp.close_listener(listener)
}

pub fn peer_address_test() {
  let #(listener, port) = listener()
  let assert Ok(client) = tcp.connect(to: "127.0.0.1", port:, within: 1000)
  let assert Ok(server_side) = tcp.accept(listener, within: 1000)
  let assert Ok(#("127.0.0.1", client_port)) = tcp.peer_address(server_side)
  let assert Ok(#("127.0.0.1", server_port)) = tcp.peer_address(client)
  let assert True = server_port == port
  let assert True = client_port != port
  tcp.close(client)
  tcp.close(server_side)
  let assert Error(tcp.Closed) = tcp.peer_address(server_side)
  tcp.close_listener(listener)
}

pub fn notify_acceptable_test() {
  let #(listener, port) = listener()
  let acceptable = process.new_subject()
  let assert Ok(Nil) = tcp.notify_acceptable(listener, acceptable)
  let assert Error(Nil) = process.receive(acceptable, 20)
  let assert Ok(client) = tcp.connect(to: "127.0.0.1", port:, within: 1000)
  let assert Ok(Nil) = process.receive(acceptable, 1000)
  let assert Ok(server_side) = tcp.accept(listener, within: 0)
  let assert Error(tcp.Timeout) = tcp.accept(listener, within: 0)
  tcp.close(client)
  tcp.close(server_side)
  tcp.close_listener(listener)
}
