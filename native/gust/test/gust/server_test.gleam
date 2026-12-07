import gleam/bit_array
import gleam/bytes_tree
import gleam/int
import gleam/list
import gleam/native/file
import gleam/native/process.{type Subject}
import gleam/native/tcp
import gleam/option.{None, Some}
import gust
import gust/tls

/// An echo server on a free port of the loopback interface.
fn echo_server() -> gust.Server {
  let assert Ok(started) =
    gust.new(fn(_) { #(Nil, None) }, fn(state, message, connection) {
      let assert gust.Packet(bytes) = message
      let assert Ok(Nil) =
        gust.send(connection, bytes_tree.from_bit_array(bytes))
      gust.continue(state)
    })
    |> gust.bind("127.0.0.1")
    |> gust.start(on: 0)
  started.data
}

fn connect(server: gust.Server) -> tcp.Socket {
  let assert Ok(socket) =
    tcp.connect(to: "127.0.0.1", port: server.port, within: 1000)
  socket
}

/// Receives exactly `count` bytes.
fn receive_bytes(socket: tcp.Socket, count: Int) -> BitArray {
  let assert Ok(bytes) = tcp.receive_exact(socket, count, 5000)
  bytes
}

pub fn echo_test() {
  let server = echo_server()
  let socket = connect(server)
  let assert Ok(Nil) = tcp.send(socket, <<"hello":utf8>>)
  let assert <<"hello":utf8>> = receive_bytes(socket, 5)
  let assert Ok(Nil) = tcp.send(socket, <<"again":utf8>>)
  let assert <<"again":utf8>> = receive_bytes(socket, 5)
  tcp.close(socket)
}

pub fn many_clients_test() {
  let server = echo_server()
  let parent = process.new_subject()
  int.range(from: 1, to: 101, with: Nil, run: fn(_, i) {
    process.spawn(fn() {
      let socket = connect(server)
      let message = <<{ "client " <> int.to_string(i) }:utf8>>
      list.each(list.repeat(message, 10), fn(message) {
        let assert Ok(Nil) = tcp.send(socket, message)
        let echoed = receive_bytes(socket, bit_array.byte_size(message))
        let assert True = echoed == message
      })
      tcp.close(socket)
      process.send(parent, Nil)
    })
    Nil
  })
  list.each(list.repeat(Nil, 100), fn(_) {
    let assert Ok(Nil) = process.receive(parent, 10_000)
  })
}

type Event {
  Started(Subject(String))
  Got(BitArray)
  Closed(Int)
}

/// Connections get the messages sent to their subject, and the bytes that
/// come, and are told when the other side closes.
pub fn user_messages_test() {
  let parent = process.new_subject()
  let assert Ok(started) =
    gust.new(
      fn(connection) {
        process.send(parent, Started(gust.subject(connection)))
        #(0, None)
      },
      fn(count, message, connection) {
        case message {
          gust.User(text) -> {
            let assert Ok(Nil) =
              gust.send(connection, bytes_tree.from_string(text))
            Nil
          }
          gust.Packet(bytes) -> process.send(parent, Got(bytes))
        }
        gust.continue(count + 1)
      },
    )
    |> gust.with_close(fn(count) { process.send(parent, Closed(count)) })
    |> gust.bind("127.0.0.1")
    |> gust.start(on: 0)
  let socket = connect(started.data)
  let assert Ok(Started(subject)) = process.receive(parent, 1000)
  process.send(subject, "from a message")
  let assert <<"from a message":utf8>> = receive_bytes(socket, 14)
  let assert Ok(Nil) = tcp.send(socket, <<"from the socket":utf8>>)
  let assert Ok(Got(<<"from the socket":utf8>>)) = process.receive(parent, 1000)
  tcp.close(socket)
  let assert Ok(Closed(2)) = process.receive(parent, 1000)
  Nil
}

/// A selector given by `on_init` is used.
pub fn selector_test() {
  let parent = process.new_subject()
  let assert Ok(started) =
    gust.new(
      fn(_) {
        let other = process.new_subject()
        process.send(parent, other)
        #(Nil, Some(process.new_selector() |> process.select(other)))
      },
      fn(state, message, connection) {
        let assert gust.User(bytes) = message
        let assert Ok(Nil) =
          gust.send(connection, bytes_tree.from_bit_array(bytes))
        gust.continue(state)
      },
    )
    |> gust.bind("127.0.0.1")
    |> gust.start(on: 0)
  let socket = connect(started.data)
  let assert Ok(other) = process.receive(parent, 1000)
  process.send(other, <<"selected":utf8>>)
  let assert <<"selected":utf8>> = receive_bytes(socket, 8)
  tcp.close(socket)
}

/// Stopping closes the connection; a connection panicking does not stop the
/// server.
pub fn stop_test() {
  let assert Ok(started) =
    gust.new(fn(_) { #(Nil, None) }, fn(_, message, _) {
      case message {
        gust.Packet(<<"stop":utf8>>) -> gust.stop()
        gust.Packet(<<"abnormal":utf8>>) -> gust.stop_abnormal("asked to")
        _ -> panic as "on purpose"
      }
    })
    |> gust.bind("127.0.0.1")
    |> gust.start(on: 0)
  list.each(["stop", "abnormal", "panic"], fn(text) {
    let socket = connect(started.data)
    let assert Ok(Nil) = tcp.send(socket, <<text:utf8>>)
    let assert Error(tcp.Closed) = tcp.receive(socket, 1000)
    tcp.close(socket)
  })
  let assert True = process.is_alive(started.pid)
}

/// A received part of a message is received in the loop.
pub fn receive_test() {
  let assert Ok(started) =
    gust.new(fn(_) { #(Nil, None) }, fn(state, message, connection) {
      let assert gust.Packet(<<size, rest:bits>>) = message
      let rest = receive_rest(connection, size, rest)
      let assert Ok(Nil) =
        gust.send(connection, bytes_tree.from_bit_array(rest))
      gust.continue(state)
    })
    |> gust.bind("127.0.0.1")
    |> gust.start(on: 0)
  let socket = connect(started.data)
  let assert Ok(Nil) = tcp.send(socket, <<6, "ab":utf8>>)
  process.sleep(10)
  let assert Ok(Nil) = tcp.send(socket, <<"cd":utf8>>)
  process.sleep(10)
  let assert Ok(Nil) = tcp.send(socket, <<"ef":utf8>>)
  let assert <<"abcdef":utf8>> = receive_bytes(socket, 6)
  // And the loop goes on.
  let assert Ok(Nil) = tcp.send(socket, <<1, "g":utf8>>)
  let assert <<"g":utf8>> = receive_bytes(socket, 1)
  tcp.close(socket)
}

fn receive_rest(
  connection: gust.Connection(a),
  size: Int,
  got: BitArray,
) -> BitArray {
  case bit_array.byte_size(got) >= size {
    True -> got
    False -> {
      let assert Ok(bytes) = gust.receive(connection, within: 1000)
      receive_rest(connection, size, bit_array.append(got, bytes))
    }
  }
}

pub fn client_info_test() {
  let parent = process.new_subject()
  let assert Ok(started) =
    gust.new(
      fn(connection) {
        process.send(parent, gust.get_client_info(connection))
        #(Nil, None)
      },
      fn(state, _, _) { gust.continue(state) },
    )
    |> gust.bind("127.0.0.1")
    |> gust.start(on: 0)
  let socket = connect(started.data)
  let assert Ok(Ok(gust.ClientInfo(address: "127.0.0.1", port:))) =
    process.receive(parent, 1000)
  let assert True = port > 0
  tcp.close(socket)
}

pub fn address_in_use_test() {
  let server = echo_server()
  let assert Error(_) =
    gust.new(fn(_) { #(Nil, None) }, fn(state, _, _) { gust.continue(state) })
    |> gust.bind("127.0.0.1")
    |> gust.start(on: server.port)
}

/// When the process that started a server exits, the server and its
/// connections stop.
pub fn parent_exit_test() {
  let parent = process.new_subject()
  let starter =
    process.spawn_unlinked(fn() {
      process.send(parent, echo_server())
      process.sleep_forever()
    })
  let assert Ok(server) = process.receive(parent, 1000)
  let socket = connect(server)
  let assert Ok(Nil) = tcp.send(socket, <<1>>)
  let assert <<1>> = receive_bytes(socket, 1)
  let monitor = process.monitor(server.pid)
  process.kill(starter)
  let selector =
    process.new_selector()
    |> process.select_specific_monitor(monitor, fn(d) { d })
  let assert Ok(_) = process.selector_receive(selector, 1000)
  let assert Error(tcp.Closed) = tcp.receive(socket, 1000)
  tcp.close(socket)
  let assert Error(_) =
    tcp.connect(to: "127.0.0.1", port: server.port, within: 1000)
}

pub fn tls_test() {
  let assert Ok(started) =
    gust.new(fn(_) { #(Nil, None) }, fn(state, message, connection) {
      let assert gust.Packet(bytes) = message
      let protocol = case gust.protocol(connection) {
        Ok(protocol) -> <<protocol:utf8, " ":utf8>>
        Error(Nil) -> <<>>
      }
      let assert Ok(Nil) =
        gust.send(
          connection,
          bytes_tree.from_bit_array(bit_array.append(protocol, bytes)),
        )
      gust.continue(state)
    })
    |> gust.bind("127.0.0.1")
    |> gust.with_tls(
      certificates: "test/certificates/server.pem",
      key: "test/certificates/server.key",
    )
    |> gust.with_protocols(["http/1.1"])
    |> gust.start(on: 0)
  let assert Ok(context) =
    tls.client_context(
      verify: tls.VerifyWith("test/certificates/ca.pem"),
      protocols: ["http/1.1"],
    )
  let socket = connect(started.data)
  let assert Ok(socket) =
    tls.connect(context, socket, server_name: "localhost", within: 5000)
  let assert Ok(Nil) = tls.send(socket, <<"secret":utf8>>)
  let assert Ok(<<"http/1.1 secret":utf8>>) = tls.receive(socket, 5000)
  tls.close(socket)
  // A plain TCP client gets nowhere.
  let socket = connect(started.data)
  let assert Ok(Nil) = tcp.send(socket, <<"GET / HTTP/1.1\r\n\r\n":utf8>>)
  let assert Error(tcp.Closed) = tcp.receive(socket, 5000)
  tcp.close(socket)
}

pub fn tls_files_test() {
  let assert Error(_) =
    gust.new(fn(_) { #(Nil, None) }, fn(state, _, _) { gust.continue(state) })
    |> gust.with_tls(certificates: "missing.pem", key: "missing.key")
    |> gust.start(on: 0)
}

/// A connection sends a file when asked for it.
pub fn send_file_test() {
  let path = "build/server_send_file_test"
  let bytes =
    int.range(from: 0, to: 300_000, with: [], run: fn(bytes, i) {
      [<<{ i % 249 }>>, ..bytes]
    })
    |> list.reverse
    |> bit_array.concat
  let assert Ok(Nil) = file.write_file(path, bytes)
  let assert Ok(started) =
    gust.new(fn(_) { #(Nil, None) }, fn(state, message, connection) {
      let assert gust.Packet(<<offset:32, count:32>>) = message
      let assert Ok(source) = file.open(path)
      let assert Ok(Nil) =
        gust.send_file(connection, source, at: offset, bytes: count)
      file.close(source)
      gust.continue(state)
    })
    |> gust.bind("127.0.0.1")
    |> gust.start(on: 0)
  let socket = connect(started.data)
  let assert Ok(Nil) = tcp.send(socket, <<0:32, 300_000:32>>)
  assert receive_bytes(socket, 300_000) == bytes
  let assert Ok(Nil) = tcp.send(socket, <<1234:32, 5:32>>)
  let assert Ok(expected) = bit_array.slice(bytes, 1234, 5)
  assert receive_bytes(socket, 5) == expected
  tcp.close(socket)
  let assert Ok(Nil) = file.delete(path)
}
