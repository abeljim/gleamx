//// Sockets that are TCP or TLS ones, used the same way.

import gleam/native/file.{type File}
import gleam/native/process.{type Pid, type Subject}
import gleam/native/tcp
import gleam/result
import gust/tls

/// A connected socket.
pub type Socket {
  Tcp(tcp.Socket)
  Tls(tls.Socket)
}

pub type SocketError {
  /// The socket is closed (by this side, or the other).
  Closed
  /// The time given ran out.
  Timeout
  /// Any other error, as the system or OpenSSL words it.
  Failed(reason: String)
}

/// Sends bytes, waiting for room as long as it takes.
pub fn send(on socket: Socket, bytes data: BitArray) -> Result(Nil, SocketError) {
  case socket {
    Tcp(socket) -> tcp.send(socket, data) |> result.map_error(from_tcp)
    Tls(socket) -> tls.send(socket, data) |> result.map_error(from_tls)
  }
}

/// Sends `count` bytes of a file from `offset`, waiting for room as long as
/// it takes: see `tcp.send_file` and `tls.send_file`.
pub fn send_file(
  on socket: Socket,
  file source: File,
  at offset: Int,
  bytes count: Int,
) -> Result(Nil, SocketError) {
  case socket {
    Tcp(socket) ->
      tcp.send_file(socket, source, offset, count) |> result.map_error(from_tcp)
    Tls(socket) ->
      tls.send_file(socket, source, offset, count) |> result.map_error(from_tls)
  }
}

/// Waits up to `timeout` milliseconds (as long as it takes if negative)
/// for bytes, and returns those that came (at least one).
pub fn receive(
  from socket: Socket,
  within timeout: Int,
) -> Result(BitArray, SocketError) {
  case socket {
    Tcp(socket) -> tcp.receive(socket, timeout) |> result.map_error(from_tcp)
    Tls(socket) -> tls.receive(socket, timeout) |> result.map_error(from_tls)
  }
}

/// Has `Nil` sent to `subject` once the socket may have bytes to receive:
/// see `tcp.notify_readable`.
pub fn notify_readable(
  socket: Socket,
  subject: Subject(Nil),
) -> Result(Nil, SocketError) {
  case socket {
    Tcp(socket) ->
      tcp.notify_readable(socket, subject) |> result.map_error(from_tcp)
    Tls(socket) ->
      tls.notify_readable(socket, subject) |> result.map_error(from_tls)
  }
}

/// The address and port of the other side.
pub fn peer_address(socket: Socket) -> Result(#(String, Int), SocketError) {
  case socket {
    Tcp(socket) -> tcp.peer_address(socket) |> result.map_error(from_tcp)
    Tls(socket) -> tls.peer_address(socket) |> result.map_error(from_tls)
  }
}

/// Stops sending: receiving still works.
pub fn shutdown(socket: Socket) -> Result(Nil, SocketError) {
  case socket {
    Tcp(socket) -> tcp.shutdown(socket) |> result.map_error(from_tcp)
    Tls(socket) -> tls.shutdown(socket) |> result.map_error(from_tls)
  }
}

/// Closes a socket.
pub fn close(socket: Socket) -> Nil {
  case socket {
    Tcp(socket) -> tcp.close(socket)
    Tls(socket) -> tls.close(socket)
  }
}

/// Gives a socket of the running process to another process: see
/// `tcp.give`.
pub fn give(socket: Socket, to pid: Pid) -> Result(Nil, Nil) {
  case socket {
    Tcp(socket) -> tcp.give(socket, pid)
    Tls(socket) -> tls.give(socket, pid)
  }
}

fn from_tcp(error: tcp.TcpError) -> SocketError {
  case error {
    tcp.Closed -> Closed
    tcp.Timeout -> Timeout
    tcp.Failed(reason:) -> Failed(reason:)
    tcp.ConnectionRefused -> Failed("connection refused")
    tcp.AddressInUse -> Failed("address in use")
    tcp.HostNotFound -> Failed("host not found")
  }
}

fn from_tls(error: tls.TlsError) -> SocketError {
  case error {
    tls.Closed -> Closed
    tls.Timeout -> Timeout
    tls.Failed(reason:) -> Failed(reason:)
  }
}
