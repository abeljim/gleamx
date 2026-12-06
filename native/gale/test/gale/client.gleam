//// A raw HTTP/1.1 client for the tests: requests are written by hand, and
//// responses read and split into their parts.

import gleam/bit_array
import gleam/int
import gleam/list
import gleam/native/tcp
import gleam/result
import gleam/string
import gust/tls

pub type Socket {
  Plain(tcp.Socket)
  Secure(tls.Socket)
}

pub type Response {
  Response(status: Int, headers: List(#(String, String)), body: BitArray)
}

pub fn connect(port: Int) -> Socket {
  let assert Ok(socket) = tcp.connect(to: "127.0.0.1", port:, within: 1000)
  Plain(socket)
}

pub fn connect_tls(port: Int) -> Socket {
  let assert Ok(context) =
    tls.client_context(
      verify: tls.VerifyWith("test/certificates/ca.pem"),
      protocols: ["http/1.1"],
    )
  let assert Ok(socket) = tcp.connect(to: "127.0.0.1", port:, within: 1000)
  let assert Ok(socket) =
    tls.connect(context, socket, server_name: "localhost", within: 5000)
  Secure(socket)
}

pub fn send(socket: Socket, data: BitArray) -> Nil {
  let assert Ok(Nil) = case socket {
    Plain(socket) -> tcp.send(socket, data)
    Secure(socket) -> tls.send(socket, data) |> result.replace_error(tcp.Closed)
  }
  Nil
}

pub fn send_text(socket: Socket, text: String) -> Nil {
  send(socket, <<text:utf8>>)
}

/// Bytes that came within a second, or an error if it closed.
pub fn receive(socket: Socket) -> Result(BitArray, Nil) {
  case socket {
    Plain(socket) -> tcp.receive(socket, 1000) |> result.replace_error(Nil)
    Secure(socket) -> tls.receive(socket, 1000) |> result.replace_error(Nil)
  }
}

pub fn close(socket: Socket) -> Nil {
  case socket {
    Plain(socket) -> tcp.close(socket)
    Secure(socket) -> tls.close(socket)
  }
}

/// Whether the server closed the connection (receiving nothing first).
pub fn closed(socket: Socket) -> Bool {
  receive(socket) == Error(Nil)
}

/// Reads a response, `got` coming first: returns it and what followed.
/// `head` is whether it answers a HEAD request (it has no body then).
pub fn read_response(
  socket: Socket,
  got: BitArray,
  head: Bool,
) -> #(Response, BitArray) {
  let #(head_text, rest) = read_until(socket, got, <<"\r\n\r\n":utf8>>)
  let assert Ok(head_text) = bit_array.to_string(head_text)
  let assert [status_line, ..lines] = string.split(head_text, "\r\n")
  let assert ["HTTP/1.1", status, ..] = string.split(status_line, " ")
  let assert Ok(status) = int.parse(status)
  let headers =
    list.map(lines, fn(line) {
      let assert Ok(#(name, value)) = string.split_once(line, ": ")
      #(string.lowercase(name), value)
    })
  let #(body, rest) = case
    head || status < 200 || status == 204 || status == 304
  {
    True -> #(<<>>, rest)
    False ->
      case
        list.key_find(headers, "content-length"),
        list.key_find(headers, "transfer-encoding")
      {
        Ok(length), _ -> {
          let assert Ok(length) = int.parse(length)
          read_exactly(socket, rest, length)
        }
        _, Ok("chunked") -> read_chunks(socket, rest, <<>>)
        _, _ -> #(read_to_close(socket, rest), <<>>)
      }
  }
  #(Response(status:, headers:, body:), rest)
}

/// Sends a request and reads its response.
pub fn request(socket: Socket, request: String) -> Response {
  send_text(socket, request)
  read_response(socket, <<>>, string.starts_with(request, "HEAD ")).0
}

pub fn get(socket: Socket, path: String) -> Response {
  request(socket, "GET " <> path <> " HTTP/1.1\r\nHost: localhost\r\n\r\n")
}

fn read_until(
  socket: Socket,
  got: BitArray,
  separator: BitArray,
) -> #(BitArray, BitArray) {
  case split(got, separator, 0) {
    Ok(parts) -> parts
    Error(Nil) -> {
      let assert Ok(bytes) = receive(socket)
      read_until(socket, bit_array.append(got, bytes), separator)
    }
  }
}

fn split(
  data: BitArray,
  separator: BitArray,
  at: Int,
) -> Result(#(BitArray, BitArray), Nil) {
  let size = bit_array.byte_size(data)
  let separator_size = bit_array.byte_size(separator)
  case at + separator_size > size {
    True -> Error(Nil)
    False ->
      case bit_array.slice(data, at, separator_size) {
        Ok(part) if part == separator -> {
          let assert Ok(before) = bit_array.slice(data, 0, at)
          let after = at + separator_size
          let assert Ok(rest) = bit_array.slice(data, after, size - after)
          Ok(#(before, rest))
        }
        _ -> split(data, separator, at + 1)
      }
  }
}

fn read_exactly(
  socket: Socket,
  got: BitArray,
  length: Int,
) -> #(BitArray, BitArray) {
  case got {
    <<body:bytes-size(length), rest:bits>> -> #(body, rest)
    _ -> {
      let assert Ok(bytes) = receive(socket)
      read_exactly(socket, bit_array.append(got, bytes), length)
    }
  }
}

fn read_chunks(
  socket: Socket,
  got: BitArray,
  body: BitArray,
) -> #(BitArray, BitArray) {
  let #(line, rest) = read_until(socket, got, <<"\r\n":utf8>>)
  let assert Ok(line) = bit_array.to_string(line)
  let assert Ok(size) = int.base_parse(line, 16)
  case size {
    0 -> {
      let #(_, rest) = read_until(socket, rest, <<"\r\n":utf8>>)
      #(body, rest)
    }
    _ -> {
      let #(chunk, rest) = read_exactly(socket, rest, size + 2)
      let assert <<chunk:bytes-size(size), "\r\n":utf8>> = chunk
      read_chunks(socket, rest, bit_array.append(body, chunk))
    }
  }
}

fn read_to_close(socket: Socket, got: BitArray) -> BitArray {
  case receive(socket) {
    Ok(bytes) -> read_to_close(socket, bit_array.append(got, bytes))
    Error(Nil) -> got
  }
}
