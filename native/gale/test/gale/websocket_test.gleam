import gale
import gale/client
import gleam/bit_array
import gleam/bytes_tree
import gleam/http/request.{type Request}
import gleam/http/response
import gleam/int
import gleam/list
import gleam/native/process.{type Subject}
import gleam/option.{None, Some}
import gleam/string

type Event {
  Started(Subject(String))
  ClosedWith(Int)
}

/// A WebSocket server echoing messages, telling `parent` when one starts
/// (with its subject for custom messages) and closes (with how many
/// messages it got). "stop" stops it.
fn serve(parent: Subject(Event)) -> Int {
  let assert Ok(started) =
    gale.new(fn(request: Request(gale.Connection)) {
      case request.path {
        "/ws" ->
          gale.websocket(
            request:,
            on_init: fn(_) {
              let custom = process.new_subject()
              process.send(parent, Started(custom))
              #(0, Some(process.new_selector() |> process.select(custom)))
            },
            handler: fn(count, message, connection) {
              case message {
                gale.Text("stop") -> gale.stop()
                gale.Text(text) -> {
                  let assert Ok(Nil) = gale.send_text_frame(connection, text)
                  gale.continue(count + 1)
                }
                gale.Binary(data) -> {
                  let assert Ok(Nil) = gale.send_binary_frame(connection, data)
                  gale.continue(count + 1)
                }
                gale.Custom(text) -> {
                  let assert Ok(Nil) =
                    gale.send_text_frame(connection, "custom: " <> text)
                  gale.continue(count + 1)
                }
              }
            },
            on_close: fn(count) { process.send(parent, ClosedWith(count)) },
          )
        _ ->
          response.new(404)
          |> response.set_body(gale.Bytes(bytes_tree.new()))
      }
    })
    |> gale.bind("127.0.0.1")
    |> gale.port(0)
    |> gale.after_start(fn(_, _, _) { Nil })
    |> gale.start
  started.data.port
}

const handshake = "GET /ws HTTP/1.1\r\nHost: h\r\nUpgrade: websocket\r\nConnection: keep-alive, Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"

/// Connects and opens a WebSocket: returns the socket and its subject.
fn open(port: Int, parent: Subject(Event)) -> #(client.Socket, Subject(String)) {
  let socket = client.connect(port)
  let response = client.request(socket, handshake)
  let assert 101 = response.status
  // RFC 6455's example.
  let assert Ok("s3pPLMBiTxaQ9kYGzzhZRbK+xOo=") =
    list.key_find(response.headers, "sec-websocket-accept")
  let assert Ok(Started(custom)) = process.receive(parent, 1000)
  #(socket, custom)
}

/// A masked client frame.
fn frame(fin: Bool, opcode: Int, payload: BitArray) -> BitArray {
  let fin = case fin {
    True -> 1
    False -> 0
  }
  let key = <<55, 250, 33, 61>>
  let length = bit_array.byte_size(payload)
  let head = case length {
    _ if length < 126 -> <<fin:1, 0:3, opcode:4, 1:1, length:7>>
    _ if length < 65_536 -> <<fin:1, 0:3, opcode:4, 1:1, 126:7, length:16>>
    _ -> <<fin:1, 0:3, opcode:4, 1:1, 127:7, length:64>>
  }
  bit_array.concat([head, key, mask(payload, key, 0, <<>>)])
}

fn mask(payload: BitArray, key: BitArray, i: Int, done: BitArray) -> BitArray {
  case payload {
    <<byte, rest:bits>> -> {
      let assert Ok(<<k>>) = bit_array.slice(key, i % 4, 1)
      mask(rest, key, i + 1, <<
        done:bits,
        { int.bitwise_exclusive_or(byte, k) },
      >>)
    }
    _ -> done
  }
}

/// Reads a server frame: its opcode and payload, and what followed.
fn read_frame(
  socket: client.Socket,
  got: BitArray,
) -> #(Int, BitArray, BitArray) {
  let parsed = case got {
    <<1:1, 0:3, opcode:4, 0:1, 127:7, length:64, rest:bits>> ->
      Ok(#(opcode, length, rest))
    <<1:1, 0:3, opcode:4, 0:1, 126:7, length:16, rest:bits>> ->
      Ok(#(opcode, length, rest))
    <<1:1, 0:3, opcode:4, 0:1, length:7, rest:bits>> if length < 126 ->
      Ok(#(opcode, length, rest))
    _ -> Error(Nil)
  }
  let whole = case parsed {
    Ok(#(opcode, length, rest)) ->
      case rest {
        <<payload:bytes-size(length), rest:bits>> ->
          Ok(#(opcode, payload, rest))
        _ -> Error(Nil)
      }
    Error(Nil) -> Error(Nil)
  }
  case whole {
    Ok(frame) -> frame
    Error(Nil) -> {
      let assert Ok(bytes) = client.receive(socket)
      read_frame(socket, bit_array.append(got, bytes))
    }
  }
}

fn expect_frame(socket: client.Socket, opcode: Int, payload: BitArray) -> Nil {
  let #(got_opcode, got_payload, _) = read_frame(socket, <<>>)
  let assert True = got_opcode == opcode
  let assert True = got_payload == payload
  Nil
}

pub fn echo_test() {
  let parent = process.new_subject()
  let port = serve(parent)
  let #(socket, _) = open(port, parent)
  client.send(socket, frame(True, 1, <<"hello":utf8>>))
  expect_frame(socket, 1, <<"hello":utf8>>)
  client.send(socket, frame(True, 2, <<1, 2, 3>>))
  expect_frame(socket, 2, <<1, 2, 3>>)
  // Longer payloads, of each length encoding.
  let medium = bit_array.from_string(string.repeat("m", 300))
  client.send(socket, frame(True, 2, medium))
  expect_frame(socket, 2, medium)
  let long = bit_array.from_string(string.repeat("l", 70_000))
  client.send(socket, frame(True, 2, long))
  expect_frame(socket, 2, long)
  // Closing: the server answers, and its handler is told.
  client.send(socket, frame(True, 8, <<1000:16>>))
  expect_frame(socket, 8, <<1000:16>>)
  let assert Ok(ClosedWith(4)) = process.receive(parent, 1000)
  let assert True = client.closed(socket)
  client.close(socket)
}

pub fn frames_in_one_packet_test() {
  let parent = process.new_subject()
  let port = serve(parent)
  let socket = client.connect(port)
  // The handshake and frames all at once.
  client.send(
    socket,
    bit_array.concat([
      <<handshake:utf8>>,
      frame(True, 1, <<"one":utf8>>),
      frame(True, 1, <<"two":utf8>>),
    ]),
  )
  let assert Ok(Started(_)) = process.receive(parent, 1000)
  let #(response, rest) = client.read_response(socket, <<>>, False)
  let assert 101 = response.status
  let #(_, one, rest) = read_frame(socket, rest)
  let #(_, two, _) = read_frame(socket, rest)
  let assert [<<"one":utf8>>, <<"two":utf8>>] = [one, two]
  client.close(socket)
}

pub fn ping_test() {
  let parent = process.new_subject()
  let port = serve(parent)
  let #(socket, _) = open(port, parent)
  client.send(socket, frame(True, 9, <<"are you there":utf8>>))
  expect_frame(socket, 10, <<"are you there":utf8>>)
  client.close(socket)
}

pub fn fragments_test() {
  let parent = process.new_subject()
  let port = serve(parent)
  let #(socket, _) = open(port, parent)
  client.send(socket, frame(False, 1, <<"frag":utf8>>))
  // Control frames can come between fragments.
  client.send(socket, frame(True, 9, <<>>))
  expect_frame(socket, 10, <<>>)
  client.send(socket, frame(False, 0, <<"men":utf8>>))
  client.send(socket, frame(True, 0, <<"ted":utf8>>))
  expect_frame(socket, 1, <<"fragmented":utf8>>)
  client.close(socket)
}

pub fn custom_messages_test() {
  let parent = process.new_subject()
  let port = serve(parent)
  let #(socket, custom) = open(port, parent)
  process.send(custom, "from outside")
  expect_frame(socket, 1, <<"custom: from outside":utf8>>)
  // And frames still come.
  client.send(socket, frame(True, 1, <<"after":utf8>>))
  expect_frame(socket, 1, <<"after":utf8>>)
  client.close(socket)
  let assert Ok(ClosedWith(2)) = process.receive(parent, 1000)
  Nil
}

pub fn handler_stop_test() {
  let parent = process.new_subject()
  let port = serve(parent)
  let #(socket, _) = open(port, parent)
  client.send(socket, frame(True, 1, <<"stop":utf8>>))
  expect_frame(socket, 8, <<1000:16>>)
  let assert Ok(ClosedWith(0)) = process.receive(parent, 1000)
  let assert True = client.closed(socket)
  client.close(socket)
}

pub fn protocol_errors_test() {
  let parent = process.new_subject()
  let port = serve(parent)
  list.each(
    [
      // Not UTF-8.
      #(frame(True, 1, <<255, 254>>), 1007),
      // Not masked.
      #(<<1:1, 0:3, 1:4, 0:1, 2:7, "hi":utf8>>, 1002),
      // A reserved opcode.
      #(frame(True, 3, <<>>), 1002),
      // A continuation of nothing.
      #(frame(True, 0, <<"x":utf8>>), 1002),
    ],
    fn(case_) {
      let #(bytes, code) = case_
      let #(socket, _) = open(port, parent)
      client.send(socket, bytes)
      expect_frame(socket, 8, <<code:16>>)
      let assert Ok(ClosedWith(0)) = process.receive(parent, 1000)
      client.close(socket)
    },
  )
}

pub fn not_a_handshake_test() {
  let parent = process.new_subject()
  let port = serve(parent)
  let socket = client.connect(port)
  let response = client.get(socket, "/ws")
  let assert 400 = response.status
  // A plain request: the connection goes on.
  let response = client.get(socket, "/other")
  let assert 404 = response.status
  client.close(socket)
  let assert Error(Nil) = process.receive(parent, 10)
  let _ = None
  Nil
}
