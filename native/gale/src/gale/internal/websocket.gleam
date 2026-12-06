//// WebSocket frames (RFC 6455).

import gleam/bytes_tree.{type BytesTree}

pub const continuation = 0

pub const text = 1

pub const binary = 2

pub const close = 8

pub const ping = 9

pub const pong = 10

/// A frame from a client, unmasked.
pub type Frame {
  Frame(fin: Bool, opcode: Int, payload: BitArray)
}

pub type Decoded {
  /// A frame, and what follows it.
  Decoded(frame: Frame, rest: BitArray)
  /// More bytes are needed.
  NeedMore
  /// The frame breaks the protocol: the close code to send.
  Invalid(code: Int)
}

/// Decodes the client frame at the start of `data`, whose payload must not
/// be longer than `max` bytes.
pub fn decode(data: BitArray, max: Int) -> Decoded {
  case data {
    <<fin:1, rsv:3, opcode:4, 1:1, 127:7, length:64, mask:32, rest:bits>> ->
      payload(fin, rsv, opcode, length, mask, rest, max)
    <<fin:1, rsv:3, opcode:4, 1:1, 126:7, length:16, mask:32, rest:bits>> ->
      payload(fin, rsv, opcode, length, mask, rest, max)
    <<fin:1, rsv:3, opcode:4, 1:1, length:7, mask:32, rest:bits>>
      if length < 126
    -> payload(fin, rsv, opcode, length, mask, rest, max)
    // Clients mask every frame.
    <<_:8, 0:1, _:7, _:bits>> -> Invalid(1002)
    _ -> NeedMore
  }
}

fn payload(
  fin: Int,
  rsv: Int,
  opcode: Int,
  length: Int,
  mask: Int,
  rest: BitArray,
  max: Int,
) -> Decoded {
  let control = opcode >= 8
  case rsv, opcode {
    _, _ if rsv != 0 -> Invalid(1002)
    _, _ if opcode > 2 && opcode < 8 || opcode > 10 -> Invalid(1002)
    // Control frames are short, and not fragmented.
    _, _ if control && length > 125 -> Invalid(1002)
    _, _ if control && fin == 0 -> Invalid(1002)
    _, _ if length > max -> Invalid(1009)
    _, _ ->
      case rest {
        <<payload:bytes-size(length), rest:bits>> ->
          Decoded(Frame(fin == 1, opcode, unmask(payload, mask)), rest)
        _ -> NeedMore
      }
  }
}

/// A server frame (not masked), whole.
pub fn encode(opcode: Int, payload: BytesTree) -> BytesTree {
  let length = bytes_tree.byte_size(payload)
  let head = case length {
    _ if length < 126 -> <<1:1, 0:3, opcode:4, 0:1, length:7>>
    _ if length < 65_536 -> <<1:1, 0:3, opcode:4, 0:1, 126:7, length:16>>
    _ -> <<1:1, 0:3, opcode:4, 0:1, 127:7, length:64>>
  }
  bytes_tree.prepend(payload, head)
}

/// A close frame with `code`.
pub fn close_frame(code: Int) -> BytesTree {
  encode(close, bytes_tree.from_bit_array(<<code:16>>))
}

/// The payload XORed with the masking key.
@external(native, "../../gale_ffi.c", "gale_unmask")
fn unmask(payload: BitArray, mask: Int) -> BitArray

/// The Sec-WebSocket-Accept of a Sec-WebSocket-Key.
@external(native, "../../gale_ffi.c", "gale_accept_key")
pub fn accept_key(key: String) -> String
