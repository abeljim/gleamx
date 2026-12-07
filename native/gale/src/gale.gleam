//// An HTTP/1.1 server, with WebSockets and TLS, on gust: each connection
//// is handled by a process of its own, which calls the handler for each
//// request (one after the other, with keep-alive).
////
//// ```gleam
//// import gale
//// import gleam/bytes_tree
//// import gleam/http/response
//// import gleam/native/process
////
//// pub fn main() {
////   let assert Ok(_) =
////     gale.new(fn(_request) {
////       response.new(200)
////       |> response.set_body(gale.Bytes(bytes_tree.from_string("Hello!")))
////     })
////     |> gale.port(4000)
////     |> gale.start
////   process.sleep_forever()
//// }
//// ```

import gale/internal/date
import gale/internal/http as message
import gale/internal/mime
import gale/internal/websocket as frame
import gleam/bit_array
import gleam/bytes_tree.{type BytesTree}
import gleam/http.{type Scheme}
import gleam/http/request.{type Request, Request}
import gleam/http/response.{type Response}
import gleam/int
import gleam/io
import gleam/list
import gleam/native/actor
import gleam/native/file.{type FileError}
import gleam/native/process.{type Selector, type Subject}
import gleam/native/supervision
import gleam/option.{type Option, None, Some}
import gleam/result
import gleam/string
import gleam/uri
import gleam/yielder.{type Yielder}
import gust
import gust/transport.{type SocketError}

// --- Requests and responses -------------------------------------------------

/// A request's connection: its body is read from it with `read_body`.
pub opaque type Connection {
  Connection(
    connection: gust.Connection(Nil),
    /// Bytes of the body (and maybe of later requests) received with the
    /// head.
    buffered: BitArray,
    framing: message.Framing,
    continue_expected: Bool,
    /// Where `read_body` tells the connection's loop what followed the
    /// body.
    report: Subject(BitArray),
    timeout: Int,
  )
}

/// A response's body.
pub type ResponseData {
  Bytes(BytesTree)
  /// Sent as it is made, in chunks (empty ones are skipped).
  Chunked(Yielder(BytesTree))
  /// `length` bytes of an open file from `offset` (see `send_file`): with
  /// `sendfile` over HTTP, without copying them, a chunk at a time over
  /// HTTPS. gale closes the file once it is sent (or not, for a HEAD
  /// request).
  File(file: file.File, offset: Int, length: Int)
  /// The connection was a WebSocket, run by `websocket`: it closes.
  Websocket(WebsocketDone)
}

/// A WebSocket that ran.
pub opaque type WebsocketDone {
  WebsocketDone
}

pub type ReadError {
  /// The body is longer than allowed.
  ExcessBody
  /// The body is not what its request said, or did not all come in time.
  MalformedBody
}

/// Reads a request's body, which must not be longer than `max_body_limit`
/// bytes. A body is read once, by the process handling the request.
pub fn read_body(
  request: Request(Connection),
  max_body_limit max: Int,
) -> Result(Request(BitArray), ReadError) {
  let connection = request.body
  use body <- result.map(case connection.framing {
    message.NoBody -> {
      process.send(connection.report, connection.buffered)
      Ok(<<>>)
    }
    message.ContentLength(length) if length > max -> Error(ExcessBody)
    message.ContentLength(length) -> {
      continue_if_expected(connection)
      use #(body, rest) <- result.map(read_exactly(
        connection,
        connection.buffered,
        length,
      ))
      process.send(connection.report, rest)
      body
    }
    message.Chunked -> {
      continue_if_expected(connection)
      use #(body, rest) <- result.map(read_chunks(
        connection,
        connection.buffered,
        bytes_tree.new(),
        max,
      ))
      process.send(connection.report, rest)
      body
    }
  })
  request.set_body(request, body)
}

/// Tells the client to send the body, if it waits to be told.
fn continue_if_expected(connection: Connection) -> Nil {
  case connection.continue_expected {
    True -> {
      let _ =
        gust.send(
          connection.connection,
          bytes_tree.from_string("HTTP/1.1 100 Continue\r\n\r\n"),
        )
      Nil
    }
    False -> Nil
  }
}

/// The first `length` bytes of the body, `got` coming first, and what
/// follows them.
fn read_exactly(
  connection: Connection,
  got: BitArray,
  length: Int,
) -> Result(#(BitArray, BitArray), ReadError) {
  case got {
    <<body:bytes-size(length), rest:bits>> -> Ok(#(body, rest))
    _ ->
      case gust.receive(connection.connection, connection.timeout) {
        Ok(bytes) ->
          read_exactly(connection, bit_array.append(got, bytes), length)
        Error(_) -> Error(MalformedBody)
      }
  }
}

/// A chunked body, `got` coming first, and what follows it.
fn read_chunks(
  connection: Connection,
  got: BitArray,
  body: BytesTree,
  max: Int,
) -> Result(#(BitArray, BitArray), ReadError) {
  case message.decode_chunk(got) {
    message.Data(data:, rest:) -> {
      let body = bytes_tree.append(body, data)
      case bytes_tree.byte_size(body) > max {
        True -> Error(ExcessBody)
        False -> read_chunks(connection, rest, body, max)
      }
    }
    message.Last(rest:) -> Ok(#(bytes_tree.to_bit_array(body), rest))
    message.Invalid -> Error(MalformedBody)
    message.NeedMore ->
      case gust.receive(connection.connection, connection.timeout) {
        Ok(bytes) ->
          read_chunks(connection, bit_array.append(got, bytes), body, max)
        Error(_) -> Error(MalformedBody)
      }
  }
}

/// A body of the file at `path`: `limit` bytes of it from `offset` (to its
/// end, with `None`, or with a limit past it). Its length is the response's
/// `content-length`.
///
/// ```gleam
/// case gale.send_file("priv/static/index.html", offset: 0, limit: None) {
///   Ok(body) ->
///     response.new(200)
///     |> response.set_header("content-type", "text/html")
///     |> response.set_body(body)
///   Error(_) ->
///     response.new(404)
///     |> response.set_body(gale.Bytes(bytes_tree.new()))
/// }
/// ```
pub fn send_file(
  path: String,
  offset offset: Int,
  limit limit: Option(Int),
) -> Result(ResponseData, FileError) {
  use source <- result.try(file.open(path))
  case file.info(source) {
    Ok(info) -> {
      let offset = int.clamp(offset, 0, info.size)
      let left = info.size - offset
      let length = case limit {
        Some(limit) -> int.clamp(limit, 0, left)
        None -> left
      }
      Ok(File(file: source, offset:, length:))
    }
    Error(error) -> {
      file.close(source)
      Error(error)
    }
  }
}

/// The response to `request` with the file at `path`, as a static file
/// server makes it:
///
/// - Its `content-type` from its extension (see `mime_type`), with
///   `last-modified`, an `etag` (of its size and modification time) and
///   `accept-ranges: bytes`.
/// - 304 Not Modified when the request's `if-none-match` or
///   `if-modified-since` says the client has it already (GET and HEAD).
/// - A `range` of it (`bytes=0-99`, `bytes=100-`, `bytes=-100`) with 206
///   Partial Content, unless `if-range` says it changed since (GET; a
///   request for several ranges gets the whole file), or 416 Range Not
///   Satisfiable.
/// - 404 when there is no regular file at `path` (a directory, say), 403
///   when it may not be read.
///
/// `path` must be one the client may read: a request's path joined to a
/// directory's can go out of it with `..` segments.
pub fn serve_file(
  request: Request(body),
  path: String,
) -> Response(ResponseData) {
  case file.open(path) {
    Error(file.NotFound) | Error(file.IsDirectory) -> plain(404, "Not Found")
    Error(file.PermissionDenied) -> plain(403, "Forbidden")
    Error(_) -> plain(500, "Internal Server Error")
    Ok(source) ->
      case file.info(source) {
        Ok(file.FileInfo(size:, kind: file.RegularFile, modified:)) ->
          serve_open_file(request, path, source, size, modified)
        Ok(_) -> {
          file.close(source)
          plain(404, "Not Found")
        }
        Error(_) -> {
          file.close(source)
          plain(500, "Internal Server Error")
        }
      }
  }
}

/// The media type of the file at `path`, from its extension, as
/// `serve_file` gives it (`application/octet-stream` when it is not
/// known): `text/html; charset=utf-8` for `index.html`, `image/png` for
/// `logo.png`...
pub fn mime_type(path: String) -> String {
  mime.of(path)
}

fn serve_open_file(
  request: Request(body),
  path: String,
  source: file.File,
  size: Int,
  modified: Int,
) -> Response(ResponseData) {
  let etag =
    "\""
    <> string.lowercase(int.to_base16(modified))
    <> "-"
    <> string.lowercase(int.to_base16(size))
    <> "\""
  let headers = [
    #("last-modified", date.format(modified)),
    #("etag", etag),
    #("accept-ranges", "bytes"),
  ]
  let fetch = request.method == http.Get || request.method == http.Head
  case fetch && not_modified(request, etag, modified) {
    True -> {
      file.close(source)
      response.Response(304, headers, Bytes(bytes_tree.new()))
    }
    False -> {
      let size_text = int.to_string(size)
      case requested_range(request, etag, modified, size) {
        WholeFile ->
          response.Response(
            200,
            [#("content-type", mime.of(path)), ..headers],
            File(file: source, offset: 0, length: size),
          )
        PartOfFile(first:, last:) ->
          response.Response(
            206,
            [
              #(
                "content-range",
                "bytes "
                  <> int.to_string(first)
                  <> "-"
                  <> int.to_string(last)
                  <> "/"
                  <> size_text,
              ),
              #("content-type", mime.of(path)),
              ..headers
            ],
            File(file: source, offset: first, length: last - first + 1),
          )
        Unsatisfiable -> {
          file.close(source)
          response.Response(
            416,
            [#("content-range", "bytes */" <> size_text), ..headers],
            Bytes(bytes_tree.new()),
          )
        }
      }
    }
  }
}

fn plain(status: Int, text: String) -> Response(ResponseData) {
  response.Response(
    status,
    [#("content-type", "text/plain; charset=utf-8")],
    Bytes(bytes_tree.from_string(text)),
  )
}

/// Whether the client has the file already (RFC 9110 13.2.2): its
/// `if-none-match` has the file's tag, or else its `if-modified-since` is
/// not before the file's modification.
fn not_modified(request: Request(body), etag: String, modified: Int) -> Bool {
  case request.get_header(request, "if-none-match") {
    Ok(tags) ->
      string.trim(tags) == "*"
      || string.split(tags, ",")
      |> list.any(fn(tag) { weak(string.trim(tag)) == weak(etag) })
    Error(Nil) ->
      case request.get_header(request, "if-modified-since") {
        Ok(since) ->
          case date.parse(since) {
            Ok(since) -> modified <= since
            Error(Nil) -> False
          }
        Error(Nil) -> False
      }
  }
}

/// An entity tag without its weakness.
fn weak(tag: String) -> String {
  case tag {
    "W/" <> tag -> tag
    _ -> tag
  }
}

type RequestedRange {
  WholeFile
  PartOfFile(first: Int, last: Int)
  Unsatisfiable
}

/// The part of the file a GET request asks for (RFC 9110 14.2): a single
/// range of bytes, if `if-range` (when there is one) has the file's tag or
/// modification time.
fn requested_range(
  request: Request(body),
  etag: String,
  modified: Int,
  size: Int,
) -> RequestedRange {
  let unchanged = case request.get_header(request, "if-range") {
    Error(Nil) -> True
    Ok("\"" <> _ as tag) -> tag == etag
    Ok("W/" <> _) -> False
    Ok(since) -> date.parse(since) == Ok(modified)
  }
  case request.method, request.get_header(request, "range") {
    http.Get, Ok(range) if unchanged ->
      case string.split_once(string.trim(range), "=") {
        Ok(#(unit, spec)) ->
          case string.lowercase(string.trim(unit)) {
            "bytes" -> byte_range(string.trim(spec), size)
            _ -> WholeFile
          }
        Error(Nil) -> WholeFile
      }
    _, _ -> WholeFile
  }
}

fn byte_range(spec: String, size: Int) -> RequestedRange {
  case string.contains(spec, ","), string.split_once(spec, "-") {
    // Several ranges: the whole file, which a server may send instead.
    True, _ -> WholeFile
    False, Ok(#("", suffix)) ->
      case int.parse(suffix) {
        Ok(length) if length > 0 && size > 0 ->
          PartOfFile(first: int.max(size - length, 0), last: size - 1)
        Ok(length) if length >= 0 -> Unsatisfiable
        _ -> WholeFile
      }
    False, Ok(#(first, last)) ->
      case int.parse(first), last {
        Ok(first), "" if first >= 0 && first < size ->
          PartOfFile(first:, last: size - 1)
        Ok(first), "" if first >= 0 -> Unsatisfiable
        Ok(first), _ ->
          case int.parse(last) {
            Ok(last) if first >= 0 && last >= first && first < size ->
              PartOfFile(first:, last: int.min(last, size - 1))
            Ok(last) if first >= 0 && last >= first -> Unsatisfiable
            _ -> WholeFile
          }
        Error(Nil), _ -> WholeFile
      }
    False, Error(Nil) -> WholeFile
  }
}

/// The client's address and port.
pub fn get_client_info(connection: Connection) -> Result(gust.ClientInfo, Nil) {
  gust.get_client_info(connection.connection)
}

// --- Servers ------------------------------------------------------------------

/// How to start a server.
pub opaque type Builder {
  Builder(
    handler: fn(Request(Connection)) -> Response(ResponseData),
    port: Int,
    interface: String,
    tls: Option(#(String, String)),
    after_start: fn(Int, Scheme, String) -> Nil,
    max_head_size: Int,
    timeout: Int,
  )
}

/// A server calling `handler` for each request.
pub fn new(
  handler: fn(Request(Connection)) -> Response(ResponseData),
) -> Builder {
  Builder(
    handler:,
    port: 4000,
    interface: "localhost",
    tls: None,
    after_start: fn(port, scheme, interface) {
      io.println(
        "Listening on "
        <> http.scheme_to_string(scheme)
        <> "://"
        <> interface
        <> ":"
        <> int.to_string(port),
      )
    },
    max_head_size: 64 * 1024,
    timeout: 30_000,
  )
}

/// Listens on `port` (4000 by default; 0 for any free one).
pub fn port(builder: Builder, port: Int) -> Builder {
  Builder(..builder, port:)
}

/// Listens on `interface`: `"localhost"` (the default), `"0.0.0.0"` (every
/// IPv4 interface), `"::"` (every interface), an address...
pub fn bind(builder: Builder, interface: String) -> Builder {
  Builder(..builder, interface:)
}

/// Serves HTTPS, with the certificate chain of a PEM file (the server's
/// certificate first) and the private key of another.
pub fn with_tls(
  builder: Builder,
  certificates certificates: String,
  key key: String,
) -> Builder {
  Builder(..builder, tls: Some(#(certificates, key)))
}

/// Runs `after_start` with the port, scheme and interface once the server
/// listens, instead of printing them.
pub fn after_start(
  builder: Builder,
  after_start: fn(Int, Scheme, String) -> Nil,
) -> Builder {
  Builder(..builder, after_start:)
}

/// The longest a request's head (its request line and headers) can be, in
/// bytes (64 KiB by default): longer ones get 431.
pub fn max_head_size(builder: Builder, bytes: Int) -> Builder {
  Builder(..builder, max_head_size: bytes)
}

/// How long reading a request's body can wait for bytes, in milliseconds
/// (30 seconds by default).
pub fn read_timeout(builder: Builder, timeout: Int) -> Builder {
  Builder(..builder, timeout:)
}

/// A started server: see `gust.Server`.
pub type Server =
  gust.Server

/// Starts a server, linked to the running process.
pub fn start(
  builder: Builder,
) -> Result(actor.Started(Server), actor.StartError) {
  let scheme = case builder.tls {
    Some(_) -> http.Https
    None -> http.Http
  }
  let server =
    gust.new(
      fn(_) { #(State(buffer: <<>>, report: process.new_subject()), None) },
      fn(state, message, connection) {
        case message {
          gust.Packet(bytes) ->
            serve(
              builder,
              scheme,
              State(..state, buffer: bit_array.append(state.buffer, bytes)),
              connection,
            )
          gust.User(Nil) -> gust.continue(state)
        }
      },
    )
    |> gust.bind(builder.interface)
  let server = case builder.tls {
    Some(#(certificates, key)) ->
      server
      |> gust.with_tls(certificates:, key:)
      |> gust.with_protocols(["http/1.1"])
    None -> server
  }
  use started <- result.map(gust.start(server, on: builder.port))
  builder.after_start(started.data.port, scheme, builder.interface)
  started
}

/// A server for a supervisor.
pub fn supervised(builder: Builder) -> supervision.ChildSpecification(Server) {
  supervision.worker(fn() { start(builder) })
}

// --- A connection's loop --------------------------------------------------------

type State {
  State(buffer: BitArray, report: Subject(BitArray))
}

/// Serves the requests whose heads came.
fn serve(
  builder: Builder,
  scheme: Scheme,
  state: State,
  connection: gust.Connection(Nil),
) -> gust.Next(State, Nil) {
  case message.parse_head(state.buffer, builder.max_head_size) {
    message.Incomplete -> gust.continue(state)
    message.Malformed -> reject(connection, 400)
    message.TooLarge -> reject(connection, 431)
    message.Parsed(method:, target:, minor_version:, headers:, size:) -> {
      let length = bit_array.byte_size(state.buffer)
      let assert Ok(buffered) =
        bit_array.slice(state.buffer, size, length - size)
      case
        request_of(
          builder,
          scheme,
          state,
          connection,
          method,
          target,
          minor_version,
          headers,
          buffered,
        )
      {
        Error(status) -> reject(connection, status)
        Ok(request) -> {
          let response = builder.handler(request)
          case respond(request, response, minor_version, connection) {
            Ok(True) ->
              case rest_of(request.body) {
                Ok(rest) ->
                  serve(
                    builder,
                    scheme,
                    State(..state, buffer: rest),
                    connection,
                  )
                Error(Nil) -> gust.stop()
              }
            _ -> gust.stop()
          }
        }
      }
    }
  }
}

/// A request from its head: an error status if it is not a valid one.
fn request_of(
  builder: Builder,
  scheme: Scheme,
  state: State,
  connection: gust.Connection(Nil),
  method: String,
  target: String,
  minor_version: Int,
  headers: List(#(String, String)),
  buffered: BitArray,
) -> Result(Request(Connection), Int) {
  use method <- result.try(
    http.parse_method(method) |> result.replace_error(400),
  )
  use framing <- result.try(
    message.framing(headers) |> result.replace_error(400),
  )
  use #(path, query) <- result.try(target_of(target))
  let host_header = list.key_find(headers, "host")
  use <- bool_lazy_guard(
    minor_version == 1 && host_header == Error(Nil),
    Error(400),
  )
  let #(host, port) = case host_header {
    Ok(host) -> split_host(host)
    Error(Nil) -> #(builder.interface, None)
  }
  let continue_expected =
    minor_version == 1
    && list.key_find(headers, "expect")
    |> result.map(string.lowercase)
    == Ok("100-continue")
  let body =
    Connection(
      connection:,
      buffered:,
      framing:,
      continue_expected:,
      report: state.report,
      timeout: builder.timeout,
    )
  Ok(Request(method:, headers:, body:, scheme:, host:, port:, path:, query:))
}

fn bool_lazy_guard(
  condition: Bool,
  error: Result(a, Int),
  otherwise: fn() -> Result(a, Int),
) -> Result(a, Int) {
  case condition {
    True -> error
    False -> otherwise()
  }
}

/// The path and query of a request target: origin form (`/a?b`), absolute
/// form (`http://host/a?b`) or asterisk form (`*`).
fn target_of(target: String) -> Result(#(String, Option(String)), Int) {
  case target {
    "/" <> _ ->
      case string.split_once(target, "?") {
        Ok(#(path, query)) -> Ok(#(path, Some(query)))
        Error(Nil) -> Ok(#(target, None))
      }
    "*" -> Ok(#("*", None))
    _ ->
      case uri.parse(target) {
        Ok(uri.Uri(scheme: Some(_), path:, query:, ..)) ->
          Ok(#(
            case path {
              "" -> "/"
              _ -> path
            },
            query,
          ))
        _ -> Error(400)
      }
  }
}

/// The host and port of a Host header.
fn split_host(host: String) -> #(String, Option(Int)) {
  let #(name, port) = case string.starts_with(host, "[") {
    // An IPv6 address.
    True ->
      case string.split_once(host, "]") {
        Ok(#(address, rest)) -> #(
          address <> "]",
          string.remove_prefix(rest, ":") |> int.parse,
        )
        Error(Nil) -> #(host, Error(Nil))
      }
    False ->
      case string.split_once(host, ":") {
        Ok(#(name, port)) -> #(name, int.parse(port))
        Error(Nil) -> #(host, Error(Nil))
      }
  }
  #(name, option.from_result(port))
}

/// What follows the request's body: the body is read and dropped if the
/// handler did not read it (and is not too long).
fn rest_of(connection: Connection) -> Result(BitArray, Nil) {
  case process.receive(connection.report, 0) {
    Ok(rest) -> Ok(rest)
    Error(Nil) ->
      case connection.framing {
        message.NoBody -> Ok(connection.buffered)
        // Without having said to continue, the client may not send it.
        _ if connection.continue_expected -> Error(Nil)
        message.ContentLength(length) if length > 1_048_576 -> Error(Nil)
        message.ContentLength(length) ->
          read_exactly(connection, connection.buffered, length)
          |> result.map(fn(read) { read.1 })
          |> result.replace_error(Nil)
        message.Chunked ->
          read_chunks(
            connection,
            connection.buffered,
            bytes_tree.new(),
            1_048_576,
          )
          |> result.map(fn(read) { read.1 })
          |> result.replace_error(Nil)
      }
  }
}

/// Sends an error response and closes the connection.
fn reject(
  connection: gust.Connection(Nil),
  status: Int,
) -> gust.Next(State, Nil) {
  let _ =
    gust.send(
      connection,
      message.response_head(status, [
        #("content-length", "0"),
        #("connection", "close"),
      ]),
    )
  gust.stop()
}

/// Sends a response: Ok(True) if the connection is kept for more requests.
fn respond(
  request: Request(Connection),
  response: Response(ResponseData),
  minor_version: Int,
  connection: gust.Connection(Nil),
) -> Result(Bool, SocketError) {
  let keep_alive = keep_alive(request.headers, minor_version)
  let no_body = message.bodiless(response.status) || request.method == http.Head
  let headers = case keep_alive, minor_version {
    True, 0 -> [#("connection", "keep-alive"), ..response.headers]
    True, _ -> response.headers
    False, _ -> [#("connection", "close"), ..response.headers]
  }
  case response.body {
    Websocket(_) -> Ok(False)
    Bytes(body) -> {
      let headers =
        with_length(headers, response.status, bytes_tree.byte_size(body))
      let head = message.response_head(response.status, headers)
      let bytes = case no_body {
        True -> head
        False -> bytes_tree.append_tree(head, body)
      }
      gust.send(connection, bytes) |> result.replace(keep_alive)
    }
    File(file: source, offset:, length:) -> {
      let headers = with_length(headers, response.status, length)
      let head = message.response_head(response.status, headers)
      let sent = case no_body {
        True -> gust.send(connection, head)
        // Small files are read and sent with the head, in one go.
        False if length <= small_file_bytes ->
          case file.read(source, at: offset, bytes: length) {
            Ok(bytes) ->
              case bit_array.byte_size(bytes) == length {
                True -> gust.send(connection, bytes_tree.append(head, bytes))
                False -> Error(transport.Failed("the file got shorter"))
              }
            Error(_) -> Error(transport.Failed("the file could not be read"))
          }
        False -> {
          use _ <- result.try(gust.send(connection, head))
          gust.send_file(connection, source, at: offset, bytes: length)
        }
      }
      file.close(source)
      sent |> result.replace(keep_alive)
    }
    // HTTP/1.0 has no chunks: the body ends when the connection closes.
    Chunked(chunks) if minor_version == 0 -> {
      let head =
        message.response_head(response.status, headers_closing(headers))
      use _ <- result.try(gust.send(connection, head))
      case no_body {
        True -> Ok(False)
        False ->
          yielder.try_fold(chunks, Nil, fn(_, chunk) {
            gust.send(connection, chunk)
          })
          |> result.replace(False)
      }
    }
    Chunked(chunks) -> {
      let headers = case no_body {
        True -> headers
        False -> [#("transfer-encoding", "chunked"), ..headers]
      }
      let head = message.response_head(response.status, headers)
      use _ <- result.try(gust.send(connection, head))
      case no_body {
        True -> Ok(keep_alive)
        False -> {
          use _ <- result.try(
            yielder.try_fold(chunks, Nil, fn(_, chunk) {
              case bytes_tree.byte_size(chunk) {
                0 -> Ok(Nil)
                _ -> gust.send(connection, message.encode_chunk(chunk))
              }
            }),
          )
          gust.send(connection, bytes_tree.from_bit_array(message.last_chunk))
          |> result.replace(keep_alive)
        }
      }
    }
  }
}

/// The longest files read and sent with their response's head (longer ones
/// are sent with `sendfile` over HTTP).
const small_file_bytes = 65_536

/// The headers of a response whose body is `length` bytes long: with its
/// content-length, unless they have one or it has no body.
fn with_length(
  headers: List(#(String, String)),
  status: Int,
  length: Int,
) -> List(#(String, String)) {
  case
    message.bodiless(status)
    || list.key_find(headers, "content-length") != Error(Nil)
  {
    True -> headers
    False -> [#("content-length", int.to_string(length)), ..headers]
  }
}

fn headers_closing(headers: List(#(String, String))) -> List(#(String, String)) {
  [
    #("connection", "close"),
    ..list.filter(headers, fn(header) { header.0 != "connection" })
  ]
}

/// Whether a request's connection is kept for more requests.
fn keep_alive(headers: List(#(String, String)), minor_version: Int) -> Bool {
  let options =
    list.key_filter(headers, "connection")
    |> list.flat_map(fn(value) { string.split(value, ",") })
    |> list.map(fn(option) { string.lowercase(string.trim(option)) })
  case minor_version {
    0 -> list.contains(options, "keep-alive")
    _ -> !list.contains(options, "close")
  }
}

// --- WebSockets ----------------------------------------------------------------

/// A WebSocket's connection, to send frames with.
pub opaque type WebsocketConnection {
  WebsocketConnection(socket: transport.Socket)
}

/// What a WebSocket's handler is given.
pub type WebsocketMessage(message) {
  /// A text message.
  Text(String)
  /// A binary message.
  Binary(BitArray)
  /// A message selected by the WebSocket's selector.
  Custom(message)
}

/// What a WebSocket's handler does next.
pub opaque type Next(state, message) {
  Continue(state: state, selector: Option(Selector(message)))
  Stop
  StopAbnormal(reason: String)
}

/// Goes on with `state`.
pub fn continue(state: state) -> Next(state, message) {
  Continue(state, None)
}

/// Receives custom messages with `selector` from now on.
pub fn with_selector(
  next: Next(state, message),
  selector: Selector(message),
) -> Next(state, message) {
  case next {
    Continue(state:, ..) -> Continue(state:, selector: Some(selector))
    _ -> next
  }
}

/// Closes the WebSocket normally.
pub fn stop() -> Next(state, message) {
  Stop
}

/// Closes the WebSocket, its process exiting with `Abnormal(reason)`.
pub fn stop_abnormal(reason: String) -> Next(state, message) {
  StopAbnormal(reason)
}

/// Sends a text message.
pub fn send_text_frame(
  connection: WebsocketConnection,
  text: String,
) -> Result(Nil, SocketError) {
  send_frame(connection.socket, frame.text, bytes_tree.from_string(text))
}

/// Sends a binary message.
pub fn send_binary_frame(
  connection: WebsocketConnection,
  data: BitArray,
) -> Result(Nil, SocketError) {
  send_frame(connection.socket, frame.binary, bytes_tree.from_bit_array(data))
}

fn send_frame(
  socket: transport.Socket,
  opcode: Int,
  payload: BytesTree,
) -> Result(Nil, SocketError) {
  transport.send(socket, bytes_tree.to_bit_array(frame.encode(opcode, payload)))
}

/// The longest message a WebSocket receives, in bytes: longer ones close
/// it.
const max_message_size = 16_777_216

/// Makes the request's connection a WebSocket and runs it (in the
/// connection's process) until it closes, then returns the response that
/// tells gale it is done. `on_init` starts it, returning the state and
/// maybe a selector of custom messages; `handler` handles each message;
/// `on_close` is run with the state when it closes.
///
/// A request that is not a WebSocket handshake gets 400 instead.
///
/// Frames are sent by the WebSocket's process: another process sending
/// them at the same time could interleave them.
pub fn websocket(
  request request: Request(Connection),
  handler handler: fn(state, WebsocketMessage(message), WebsocketConnection) ->
    Next(state, message),
  on_init on_init: fn(WebsocketConnection) ->
    #(state, Option(Selector(message))),
  on_close on_close: fn(state) -> Nil,
) -> Response(ResponseData) {
  case handshake_key(request) {
    Error(Nil) ->
      response.new(400)
      |> response.set_body(
        Bytes(bytes_tree.from_string("Not a WebSocket handshake")),
      )
    Ok(key) -> {
      let connection = request.body
      let head =
        message.response_head(101, [
          #("upgrade", "websocket"),
          #("connection", "Upgrade"),
          #("sec-websocket-accept", frame.accept_key(key)),
        ])
      case gust.send(connection.connection, head) {
        Ok(Nil) -> {
          let socket = gust.socket(connection.connection)
          let websocket = WebsocketConnection(socket)
          let #(state, selector) = on_init(websocket)
          let readable = process.new_subject()
          let own =
            process.new_selector()
            |> process.select_map(readable, fn(_) { Readable })
          let run =
            Run(
              handler:,
              on_close:,
              websocket:,
              readable:,
              own:,
              fragments: None,
            )
          run_frames(run, state, selecting(own, selector), connection.buffered)
        }
        Error(_) -> Nil
      }
      response.new(101) |> response.set_body(Websocket(WebsocketDone))
    }
  }
}

/// The Sec-WebSocket-Key of a WebSocket handshake.
fn handshake_key(request: Request(Connection)) -> Result(String, Nil) {
  let has = fn(name, option) {
    list.key_filter(request.headers, name)
    |> list.flat_map(fn(value) { string.split(value, ",") })
    |> list.any(fn(value) { string.lowercase(string.trim(value)) == option })
  }
  case
    request.method == http.Get
    && has("upgrade", "websocket")
    && has("connection", "upgrade")
    && has("sec-websocket-version", "13")
  {
    True -> list.key_find(request.headers, "sec-websocket-key")
    False -> Error(Nil)
  }
}

type Event(message) {
  Readable
  Received(message)
}

type Run(state, message) {
  Run(
    handler: fn(state, WebsocketMessage(message), WebsocketConnection) ->
      Next(state, message),
    on_close: fn(state) -> Nil,
    websocket: WebsocketConnection,
    readable: Subject(Nil),
    own: Selector(Event(message)),
    /// The opcode and payload of a fragmented message being received.
    fragments: Option(#(Int, BytesTree)),
  )
}

fn selecting(
  own: Selector(Event(message)),
  selector: Option(Selector(message)),
) -> Selector(Event(message)) {
  case selector {
    None -> own
    Some(selector) ->
      process.merge_selector(process.map_selector(selector, Received), own)
  }
}

/// Handles the frames in `buffer`, then waits for more or a message.
fn run_frames(
  run: Run(state, message),
  state: state,
  selector: Selector(Event(message)),
  buffer: BitArray,
) -> Nil {
  case frame.decode(buffer, max_message_size) {
    frame.NeedMore -> wait(run, state, selector, buffer)
    frame.Invalid(code) -> close(run, state, code)
    frame.Decoded(frame:, rest:) ->
      case frame.opcode, run.fragments {
        9, _ -> {
          let _ =
            send_frame(
              run.websocket.socket,
              frame.pong,
              bytes_tree.from_bit_array(frame.payload),
            )
          run_frames(run, state, selector, rest)
        }
        10, _ -> run_frames(run, state, selector, rest)
        8, _ -> {
          let code = case frame.payload {
            <<code:16, _:bits>> -> code
            _ -> 1000
          }
          close(run, state, code)
        }
        // A continuation of nothing, or a new message during another.
        0, None -> close(run, state, 1002)
        // A message whole.
        opcode, None if frame.fin ->
          deliver(run, state, selector, rest, opcode, frame.payload)
        // The first fragment of one.
        opcode, None -> {
          let fragments =
            Some(#(opcode, bytes_tree.from_bit_array(frame.payload)))
          run_frames(Run(..run, fragments:), state, selector, rest)
        }
        // A later one.
        0, Some(#(opcode, payload)) -> {
          let payload = bytes_tree.append(payload, frame.payload)
          case bytes_tree.byte_size(payload) > max_message_size, frame.fin {
            True, _ -> close(run, state, 1009)
            False, True ->
              deliver(
                Run(..run, fragments: None),
                state,
                selector,
                rest,
                opcode,
                bytes_tree.to_bit_array(payload),
              )
            False, False ->
              run_frames(
                Run(..run, fragments: Some(#(opcode, payload))),
                state,
                selector,
                rest,
              )
          }
        }
        _, _ -> close(run, state, 1002)
      }
  }
}

fn deliver(
  run: Run(state, message),
  state: state,
  selector: Selector(Event(message)),
  rest: BitArray,
  opcode: Int,
  payload: BitArray,
) -> Nil {
  let message = case opcode {
    1 -> bit_array.to_string(payload) |> result.map(Text)
    _ -> Ok(Binary(payload))
  }
  case message {
    // Text must be UTF-8.
    Error(Nil) -> close(run, state, 1007)
    Ok(message) ->
      next(
        run,
        state,
        run.handler(state, message, run.websocket),
        selector,
        fn(state, selector) { run_frames(run, state, selector, rest) },
      )
  }
}

/// Goes on as the handler said, with `continue` (given the state and
/// selector) if it goes on. `state` is the one the handler was given.
fn next(
  run: Run(state, message),
  state: state,
  next: Next(state, message),
  selector: Selector(Event(message)),
  continue: fn(state, Selector(Event(message))) -> Nil,
) -> Nil {
  case next {
    Continue(state:, selector: None) -> continue(state, selector)
    Continue(state:, selector: Some(new)) ->
      continue(state, selecting(run.own, Some(new)))
    Stop -> close(run, state, 1000)
    StopAbnormal(reason) -> {
      let _ = send_frame(run.websocket.socket, frame.close, close_payload(1011))
      process.exit(process.Abnormal(reason))
    }
  }
}

fn wait(
  run: Run(state, message),
  state: state,
  selector: Selector(Event(message)),
  buffer: BitArray,
) -> Nil {
  case transport.notify_readable(run.websocket.socket, run.readable) {
    Error(_) -> run.on_close(state)
    Ok(Nil) ->
      case process.selector_receive_forever(selector) {
        Readable ->
          case transport.receive(run.websocket.socket, 0) {
            Ok(bytes) ->
              run_frames(run, state, selector, bit_array.append(buffer, bytes))
            Error(transport.Timeout) -> wait(run, state, selector, buffer)
            Error(_) -> run.on_close(state)
          }
        Received(message) ->
          next(
            run,
            state,
            run.handler(state, Custom(message), run.websocket),
            selector,
            fn(state, selector) { wait(run, state, selector, buffer) },
          )
      }
  }
}

fn close_payload(code: Int) -> BytesTree {
  bytes_tree.from_bit_array(<<code:16>>)
}

/// Sends a close frame with `code` and runs `on_close`: the connection
/// closes when gale gets the response.
fn close(run: Run(state, message), state: state, code: Int) -> Nil {
  let _ = send_frame(run.websocket.socket, frame.close, close_payload(code))
  run.on_close(state)
}
