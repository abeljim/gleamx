//// HTTP/1.1 messages (RFC 9112): request heads, chunked bodies and
//// response heads.

import gleam/bit_array
import gleam/bytes_tree.{type BytesTree}
import gleam/int
import gleam/list
import gleam/result
import gleam/string

/// A request head parsed. The runtime makes these values: the
/// constructors' order is fixed (see `gale_ffi.c`).
pub type Parsed {
  /// `size` is the head's, in bytes: the body (or the next request)
  /// follows.
  Parsed(
    method: String,
    target: String,
    minor_version: Int,
    headers: List(#(String, String)),
    size: Int,
  )
  /// The head has not all come yet.
  Incomplete
  /// It is not HTTP/1.x.
  Malformed
  /// It is longer than allowed.
  TooLarge
}

/// Parses the request head at the start of `data`, at most `max` bytes
/// long. Header names are made lowercase.
@external(native, "../../gale_ffi.c", "gale_parse_head")
pub fn parse_head(data: BitArray, max: Int) -> Parsed

/// The index of the first CRLF in `data` at or after `from`, or -1.
@external(native, "../../gale_ffi.c", "gale_find_crlf")
pub fn find_crlf(data: BitArray, from: Int) -> Int

/// How a request's body is framed.
pub type Framing {
  NoBody
  ContentLength(Int)
  Chunked
}

/// The framing of a request with `headers` (RFC 9112 6.3): an error if it
/// is ambiguous or invalid.
pub fn framing(headers: List(#(String, String))) -> Result(Framing, Nil) {
  let encodings = list.key_filter(headers, "transfer-encoding")
  let lengths = list.key_filter(headers, "content-length")
  case encodings, lengths {
    [], [] -> Ok(NoBody)
    [], [length, ..rest] -> {
      // Repeated lengths must be the same.
      use <- bool_guard(list.any(rest, fn(other) { other != length }))
      case int.parse(length) {
        Ok(length) if length >= 0 ->
          Ok(case length {
            0 -> NoBody
            _ -> ContentLength(length)
          })
        _ -> Error(Nil)
      }
    }
    // With both, the request may be smuggling another one.
    _, [_, ..] -> Error(Nil)
    encodings, [] ->
      case
        list.last(
          list.flat_map(encodings, fn(value) { string.split(value, ",") }),
        )
      {
        Ok(last) ->
          case string.lowercase(string.trim(last)) {
            "chunked" -> Ok(Chunked)
            _ -> Error(Nil)
          }
        Error(Nil) -> Error(Nil)
      }
  }
}

fn bool_guard(
  condition: Bool,
  otherwise: fn() -> Result(Framing, Nil),
) -> Result(Framing, Nil) {
  case condition {
    True -> Error(Nil)
    False -> otherwise()
  }
}

/// The result of decoding some of a chunked body.
pub type Chunk {
  /// A chunk's data, and what follows it.
  Data(data: BitArray, rest: BitArray)
  /// The last chunk and the trailer section: the body is done, and `rest`
  /// follows it.
  Last(rest: BitArray)
  /// More bytes are needed.
  NeedMore
  /// It is not a chunked body.
  Invalid
}

/// Decodes the chunk at the start of `data`.
pub fn decode_chunk(data: BitArray) -> Chunk {
  case find_crlf(data, 0) {
    -1 ->
      case bit_array.byte_size(data) > 1024 {
        True -> Invalid
        False -> NeedMore
      }
    line_end -> {
      let assert Ok(line) = bit_array.slice(data, 0, line_end)
      let size =
        line
        |> bit_array.to_string
        |> result.try(fn(line) {
          // Chunk extensions are ignored.
          let size = case string.split_once(line, ";") {
            Ok(#(size, _)) -> size
            Error(Nil) -> line
          }
          int.base_parse(string.trim(size), 16)
        })
      let start = line_end + 2
      let available = bit_array.byte_size(data) - start
      case size {
        Error(Nil) -> Invalid
        Ok(size) if size < 0 -> Invalid
        Ok(0) -> trailers(data, start)
        Ok(size) if available < size + 2 -> NeedMore
        Ok(size) ->
          case bit_array.slice(data, start, size + 2) {
            Ok(<<chunk:bytes-size(size), "\r\n":utf8>>) -> {
              let assert Ok(rest) =
                bit_array.slice(data, start + size + 2, available - size - 2)
              Data(chunk, rest)
            }
            _ -> Invalid
          }
      }
    }
  }
}

/// Skips the trailer section at `from`: lines until an empty one.
fn trailers(data: BitArray, from: Int) -> Chunk {
  case find_crlf(data, from) {
    -1 -> NeedMore
    line_end if line_end == from -> {
      let size = bit_array.byte_size(data)
      let assert Ok(rest) = bit_array.slice(data, from + 2, size - from - 2)
      Last(rest)
    }
    line_end -> trailers(data, line_end + 2)
  }
}

/// A chunk of a chunked response body.
pub fn encode_chunk(data: BytesTree) -> BytesTree {
  let size = bytes_tree.byte_size(data)
  bytes_tree.from_string(int.to_base16(size) <> "\r\n")
  |> bytes_tree.append_tree(data)
  |> bytes_tree.append(<<"\r\n":utf8>>)
}

/// The last chunk of a chunked response body.
pub const last_chunk = <<"0\r\n\r\n":utf8>>

/// A response head.
pub fn response_head(status: Int, headers: List(#(String, String))) -> BytesTree {
  let head =
    "HTTP/1.1 " <> int.to_string(status) <> " " <> reason(status) <> "\r\n"
  list.fold(headers, bytes_tree.from_string(head), fn(head, header) {
    bytes_tree.append_string(head, header.0 <> ": " <> header.1 <> "\r\n")
  })
  |> bytes_tree.append(<<"\r\n":utf8>>)
}

/// Whether a response with `status` has no body (RFC 9110 6.4.1).
pub fn bodiless(status: Int) -> Bool {
  status < 200 || status == 204 || status == 304
}

/// A status's reason phrase.
pub fn reason(status: Int) -> String {
  case status {
    100 -> "Continue"
    101 -> "Switching Protocols"
    200 -> "OK"
    201 -> "Created"
    202 -> "Accepted"
    203 -> "Non-Authoritative Information"
    204 -> "No Content"
    205 -> "Reset Content"
    206 -> "Partial Content"
    300 -> "Multiple Choices"
    301 -> "Moved Permanently"
    302 -> "Found"
    303 -> "See Other"
    304 -> "Not Modified"
    307 -> "Temporary Redirect"
    308 -> "Permanent Redirect"
    400 -> "Bad Request"
    401 -> "Unauthorized"
    402 -> "Payment Required"
    403 -> "Forbidden"
    404 -> "Not Found"
    405 -> "Method Not Allowed"
    406 -> "Not Acceptable"
    407 -> "Proxy Authentication Required"
    408 -> "Request Timeout"
    409 -> "Conflict"
    410 -> "Gone"
    411 -> "Length Required"
    412 -> "Precondition Failed"
    413 -> "Content Too Large"
    414 -> "URI Too Long"
    415 -> "Unsupported Media Type"
    416 -> "Range Not Satisfiable"
    417 -> "Expectation Failed"
    418 -> "I'm a teapot"
    421 -> "Misdirected Request"
    422 -> "Unprocessable Content"
    425 -> "Too Early"
    426 -> "Upgrade Required"
    428 -> "Precondition Required"
    429 -> "Too Many Requests"
    431 -> "Request Header Fields Too Large"
    451 -> "Unavailable For Legal Reasons"
    500 -> "Internal Server Error"
    501 -> "Not Implemented"
    502 -> "Bad Gateway"
    503 -> "Service Unavailable"
    504 -> "Gateway Timeout"
    505 -> "HTTP Version Not Supported"
    _ -> "Unknown"
  }
}
