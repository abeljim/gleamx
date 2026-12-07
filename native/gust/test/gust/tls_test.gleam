import gleam/bit_array
import gleam/int
import gleam/list
import gleam/native/file
import gleam/native/process
import gleam/native/tcp
import gleam/string
import gust/tls

const certificates = "test/certificates/server.pem"

const key = "test/certificates/server.key"

const authority = "test/certificates/ca.pem"

fn server_context(protocols: List(String)) -> tls.Context {
  let assert Ok(context) = tls.server_context(certificates:, key:, protocols:)
  context
}

fn client_context(protocols: List(String)) -> tls.Context {
  let assert Ok(context) =
    tls.client_context(verify: tls.VerifyWith(authority), protocols:)
  context
}

/// A TLS listener on a free port: each connection's handshake and `run`
/// are done by a process of its own (which closes the connection when it
/// returns). Returns the port.
fn serve(context: tls.Context, run: fn(tls.Socket) -> Nil) -> Int {
  let assert Ok(listener) = tcp.listen(on: "127.0.0.1", port: 0)
  let port = tcp.listener_port(listener)
  process.spawn(fn() { accept_loop(listener, context, run) })
  port
}

fn accept_loop(
  listener: tcp.ListenSocket,
  context: tls.Context,
  run: fn(tls.Socket) -> Nil,
) -> Nil {
  // Until the test's process exits, closing the listener.
  case tcp.accept_forever(listener) {
    Ok(socket) -> {
      let pid =
        process.spawn(fn() {
          case tls.accept(context, socket, within: 5000) {
            Ok(socket) -> {
              run(socket)
              tls.close(socket)
            }
            Error(_) -> tcp.close(socket)
          }
        })
      let _ = tcp.give(socket, pid)
      accept_loop(listener, context, run)
    }
    Error(_) -> Nil
  }
}

fn echo_back(socket: tls.Socket) -> Nil {
  case tls.receive_forever(socket) {
    Ok(bytes) -> {
      let assert Ok(Nil) = tls.send(socket, bytes)
      echo_back(socket)
    }
    Error(_) -> Nil
  }
}

fn connect(
  port: Int,
  context: tls.Context,
  name: String,
) -> Result(tls.Socket, tls.TlsError) {
  let assert Ok(socket) = tcp.connect(to: "127.0.0.1", port:, within: 1000)
  tls.connect(context, socket, server_name: name, within: 5000)
}

/// Receives exactly `count` bytes.
fn receive_bytes(socket: tls.Socket, count: Int, got: BitArray) -> BitArray {
  case bit_array.byte_size(got) >= count {
    True -> got
    False -> {
      let assert Ok(bytes) = tls.receive(socket, within: 5000)
      receive_bytes(socket, count, bit_array.append(got, bytes))
    }
  }
}

pub fn echo_test() {
  let port = serve(server_context([]), echo_back)
  let assert Ok(socket) = connect(port, client_context([]), "localhost")
  let assert Ok(Nil) = tls.send(socket, <<"hello":utf8>>)
  let assert <<"hello":utf8>> = receive_bytes(socket, 5, <<>>)
  let assert Ok(Nil) = tls.send(socket, <<"again":utf8>>)
  let assert <<"again":utf8>> = receive_bytes(socket, 5, <<>>)
  let assert Ok(#("127.0.0.1", _)) = tls.peer_address(socket)
  tls.close(socket)
}

/// The server's certificate is for "localhost" and 127.0.0.1.
pub fn address_name_test() {
  let port = serve(server_context([]), echo_back)
  let assert Ok(socket) = connect(port, client_context([]), "127.0.0.1")
  tls.close(socket)
}

pub fn wrong_name_test() {
  let port = serve(server_context([]), echo_back)
  let assert Error(tls.Failed(reason)) =
    connect(port, client_context([]), "example.com")
  let assert True = string.starts_with(reason, "certificate verify failed")
}

/// The test authority is not the system's.
pub fn untrusted_test() {
  let port = serve(server_context([]), echo_back)
  let assert Ok(context) =
    tls.client_context(verify: tls.VerifyWithSystem, protocols: [])
  let assert Error(tls.Failed(_)) = connect(port, context, "localhost")
}

pub fn verify_none_test() {
  let port = serve(server_context([]), echo_back)
  let assert Ok(context) =
    tls.client_context(verify: tls.VerifyNone, protocols: [])
  let assert Ok(socket) = connect(port, context, "anything")
  let assert Ok(Nil) = tls.send(socket, <<1, 2, 3>>)
  let assert <<1, 2, 3>> = receive_bytes(socket, 3, <<>>)
  tls.close(socket)
}

pub fn bad_files_test() {
  let assert Error(_) =
    tls.server_context(
      certificates: "test/certificates/missing.pem",
      key:,
      protocols: [],
    )
  let assert Error(_) =
    tls.server_context(certificates:, key: authority, protocols: [])
  let assert Error(_) =
    tls.client_context(verify: tls.VerifyWith("missing.pem"), protocols: [])
}

/// A plain TCP client gets nowhere, and the server's handshake fails.
pub fn not_tls_test() {
  let parent = process.new_subject()
  let assert Ok(listener) = tcp.listen(on: "127.0.0.1", port: 0)
  let port = tcp.listener_port(listener)
  process.spawn(fn() {
    let assert Ok(socket) = tcp.accept(listener, within: 1000)
    process.send(parent, tls.accept(server_context([]), socket, within: 1000))
  })
  let assert Ok(client) = tcp.connect(to: "127.0.0.1", port:, within: 1000)
  let assert Ok(Nil) = tcp.send(client, <<"GET / HTTP/1.1\r\n\r\n":utf8>>)
  let assert Ok(Error(tls.Failed(_))) = process.receive(parent, 2000)
  tcp.close(client)
}

pub fn alpn_test() {
  let parent = process.new_subject()
  let port =
    serve(server_context(["h2", "http/1.1"]), fn(socket) {
      process.send(parent, tls.protocol(socket))
    })
  let assert Ok(socket) =
    connect(port, client_context(["http/1.1", "other"]), "localhost")
  let assert Ok(Ok("http/1.1")) = process.receive(parent, 2000)
  let assert Ok("http/1.1") = tls.protocol(socket)
  tls.close(socket)
  // None in common, or none offered.
  let assert Ok(socket) = connect(port, client_context(["other"]), "localhost")
  let assert Ok(Error(Nil)) = process.receive(parent, 2000)
  let assert Error(Nil) = tls.protocol(socket)
  tls.close(socket)
  let assert Ok(socket) = connect(port, client_context([]), "localhost")
  let assert Ok(Error(Nil)) = process.receive(parent, 2000)
  tls.close(socket)
}

/// Megabytes each way, sent while the other side sends.
pub fn large_transfer_test() {
  let port = serve(server_context([]), echo_back)
  let assert Ok(socket) = connect(port, client_context([]), "localhost")
  let chunk =
    int.range(from: 65_535, to: -1, with: [], run: fn(bytes, i) {
      [<<{ i % 251 }>>, ..bytes]
    })
    |> bit_array.concat
  let size = 32 * 65_536
  process.spawn(fn() {
    list.each(list.repeat(chunk, 32), fn(chunk) {
      let assert Ok(Nil) = tls.send(socket, chunk)
    })
  })
  let received = receive_bytes(socket, size, <<>>)
  let assert True = bit_array.byte_size(received) == size
  let assert Ok(first) = bit_array.slice(received, 0, 65_536)
  let assert True = first == chunk
  let assert Ok(last) = bit_array.slice(received, size - 65_536, 65_536)
  let assert True = last == chunk
  tls.close(socket)
}

pub fn many_clients_test() {
  let port = serve(server_context([]), echo_back)
  let context = client_context([])
  let parent = process.new_subject()
  int.range(from: 1, to: 51, with: Nil, run: fn(_, i) {
    process.spawn(fn() {
      let assert Ok(socket) = connect(port, context, "localhost")
      let message = <<{ "client " <> int.to_string(i) }:utf8>>
      let assert Ok(Nil) = tls.send(socket, message)
      let echoed = receive_bytes(socket, bit_array.byte_size(message), <<>>)
      tls.close(socket)
      process.send(parent, echoed == message)
    })
    Nil
  })
  list.repeat(Nil, 50)
  |> list.each(fn(_) {
    let assert Ok(True) = process.receive(parent, 10_000)
  })
}

pub fn closed_test() {
  let port = serve(server_context([]), fn(_) { Nil })
  let assert Ok(socket) = connect(port, client_context([]), "localhost")
  let assert Error(tls.Closed) = tls.receive(socket, within: 2000)
  tls.close(socket)
  let assert Error(tls.Closed) = tls.send(socket, <<1>>)
  let assert Error(tls.Closed) = tls.receive(socket, within: 10)
}

pub fn timeout_test() {
  let port = serve(server_context([]), echo_back)
  let assert Ok(socket) = connect(port, client_context([]), "localhost")
  let assert Error(tls.Timeout) = tls.receive(socket, within: 20)
  tls.close(socket)
}

/// Bytes OpenSSL read ahead are notified at once.
pub fn notify_readable_test() {
  let port =
    serve(server_context([]), fn(socket) {
      let assert Ok(Nil) = tls.send(socket, <<"one":utf8>>)
      let assert Ok(Nil) = tls.send(socket, <<"two":utf8>>)
      let _ = tls.receive(socket, within: 2000)
      Nil
    })
  let assert Ok(socket) = connect(port, client_context([]), "localhost")
  let readable = process.new_subject()
  let assert Ok(Nil) = tls.notify_readable(socket, readable)
  let assert Ok(Nil) = process.receive(readable, 2000)
  let assert <<"onetwo":utf8>> = receive_notified(socket, readable, <<>>)
  tls.close(socket)
}

/// Receives what is notified until 6 bytes came.
fn receive_notified(
  socket: tls.Socket,
  readable: process.Subject(Nil),
  got: BitArray,
) -> BitArray {
  let got = case tls.receive(socket, within: 0) {
    Ok(bytes) -> bit_array.append(got, bytes)
    Error(tls.Timeout) -> got
    Error(error) -> panic as string.inspect(error)
  }
  case bit_array.byte_size(got) >= 6 {
    True -> got
    False -> {
      let assert Ok(Nil) = tls.notify_readable(socket, readable)
      let assert Ok(Nil) = process.receive(readable, 2000)
      receive_notified(socket, readable, got)
    }
  }
}

pub fn send_file_test() {
  let path = "build/tls_send_file_test"
  let bytes =
    int.range(from: 0, to: 700_000, with: [], run: fn(bytes, i) {
      [<<{ i % 253 }>>, ..bytes]
    })
    |> list.reverse
    |> bit_array.concat
  let assert Ok(Nil) = file.write_file(path, bytes)
  let port =
    serve(server_context([]), fn(socket) {
      let assert Ok(source) = file.open(path)
      let assert Ok(Nil) = tls.send_file(socket, source, at: 0, bytes: 700_000)
      let assert Ok(Nil) = tls.send_file(socket, source, at: 99, bytes: 10)
      let assert Error(tls.Failed(_)) =
        tls.send_file(socket, source, at: 699_999, bytes: 2)
      file.close(source)
      // Until the client is done.
      let _ = tls.receive(socket, 5000)
      Nil
    })
  let assert Ok(socket) = connect(port, client_context([]), "localhost")
  let received = receive_bytes(socket, 700_011, <<>>)
  let assert Ok(whole) = bit_array.slice(received, 0, 700_000)
  assert whole == bytes
  let assert Ok(part) = bit_array.slice(received, 700_000, 11)
  let assert Ok(expected) = bit_array.slice(bytes, 99, 10)
  let assert Ok(last) = bit_array.slice(bytes, 699_999, 1)
  assert part == bit_array.append(expected, last)
  tls.close(socket)
  let assert Ok(Nil) = file.delete(path)
}
