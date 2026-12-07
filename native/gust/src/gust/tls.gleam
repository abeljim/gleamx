//// TLS over `gleam/native/tcp` sockets, with OpenSSL: a TCP socket becomes
//// a TLS one once its handshake is done, as a server (`accept`) or a client
//// (`connect`).
////
//// A TLS socket is its TCP socket: it belongs to the same process, closes
//// with it, and is given with it (`give`). Any process can use it, but
//// only one at a time can wait to receive from it (and one to send).

import gleam/bit_array
import gleam/int
import gleam/native/file.{type File}
import gleam/native/process.{type Pid, type Subject}
import gleam/native/tcp
import gleam/result

/// What connections are made with: certificates, and how the peer's are
/// verified. Made once (it is kept for the program's life) and used for
/// any number of connections, by any process.
pub opaque type Context {
  Context(context: Int)
}

/// A socket whose TLS handshake is done.
pub opaque type Socket {
  Socket(tcp: tcp.Socket, handle: Int)
}

/// The runtime makes these values: the constructors' order is fixed (see
/// `gust_tls.c`).
pub type TlsError {
  /// The socket is closed (by this side, or the other).
  Closed
  /// The time given ran out.
  Timeout
  /// The handshake failed, or the peer sent something wrong: OpenSSL's
  /// reason, such as `"certificate verify failed: ..."`.
  Failed(reason: String)
}

/// How a client verifies the server's certificate.
pub type Verification {
  /// With the system's certificate authorities, and the server's name.
  VerifyWithSystem
  /// With the certificate authorities of a PEM file, and the server's name.
  VerifyWith(authorities: String)
  /// Not at all: anyone can pretend to be the server. For tests.
  VerifyNone
}

/// A context for servers, with the certificate chain of a PEM file (the
/// server's certificate first) and the private key of another.
///
/// `protocols` are the application protocols (ALPN) the server speaks, in
/// order of preference, such as `["h2", "http/1.1"]`: a client offering
/// some gets the first it offers too (see `protocol`). None when empty.
pub fn server_context(
  certificates certificates: String,
  key key: String,
  protocols protocols: List(String),
) -> Result(Context, String) {
  tls_server_context(certificates, key, protocols) |> result.map(Context)
}

/// A context for clients, verifying servers' certificates as `verify`
/// says, and offering `protocols` (ALPN, none when empty).
pub fn client_context(
  verify verify: Verification,
  protocols protocols: List(String),
) -> Result(Context, String) {
  case verify {
    VerifyNone -> tls_client_context(0, "", protocols)
    VerifyWithSystem -> tls_client_context(1, "", protocols)
    VerifyWith(authorities:) -> tls_client_context(2, authorities, protocols)
  }
  |> result.map(Context)
}

/// Runs the server side of the handshake on a connected TCP socket (one
/// `tcp.accept` returned, say), taking up to `timeout` milliseconds.
///
/// The TCP socket is the TLS socket's afterwards: use only the TLS one,
/// and close it on an error.
pub fn accept(
  context: Context,
  socket: tcp.Socket,
  within timeout: Int,
) -> Result(Socket, TlsError) {
  let handle = tcp.socket_handle(socket)
  tls_accept(context.context, handle, timeout)
  |> result.map(fn(_) { Socket(tcp: socket, handle:) })
}

/// Runs the client side of the handshake on a connected TCP socket,
/// taking up to `timeout` milliseconds. `server_name` is sent to the server
/// (SNI) and its certificate must be for it (unless the context verifies
/// nothing): a name such as `"example.com"`, or an address.
///
/// The TCP socket is the TLS socket's afterwards: use only the TLS one,
/// and close it on an error.
pub fn connect(
  context: Context,
  socket: tcp.Socket,
  server_name server_name: String,
  within timeout: Int,
) -> Result(Socket, TlsError) {
  let handle = tcp.socket_handle(socket)
  tls_connect(context.context, handle, server_name, timeout)
  |> result.map(fn(_) { Socket(tcp: socket, handle:) })
}

/// Sends bytes, waiting for room as long as it takes.
pub fn send(on socket: Socket, bytes data: BitArray) -> Result(Nil, TlsError) {
  tls_send(socket.handle, data)
}

/// Sends `count` bytes of a file from `offset`, read and encrypted a chunk
/// at a time, waiting for room as long as it takes. An error if the file
/// has fewer bytes.
pub fn send_file(
  on socket: Socket,
  file source: File,
  at offset: Int,
  bytes count: Int,
) -> Result(Nil, TlsError) {
  case count {
    0 -> Ok(Nil)
    _ if count < 0 || offset < 0 ->
      Error(Failed("a negative offset or number of bytes"))
    _ -> {
      use chunk <- result.try(
        file.read(source, at: offset, bytes: int.min(count, file_chunk_bytes))
        |> result.map_error(from_file),
      )
      case bit_array.byte_size(chunk) {
        0 -> Error(Failed("the file is shorter than the bytes to send"))
        size -> {
          use _ <- result.try(send(socket, chunk))
          send_file(socket, source, offset + size, count - size)
        }
      }
    }
  }
}

const file_chunk_bytes = 65_536

fn from_file(error: file.FileError) -> TlsError {
  case error {
    file.Closed -> Failed("the file is closed")
    file.NotFound -> Failed("not found")
    file.PermissionDenied -> Failed("permission denied")
    file.IsDirectory -> Failed("is a directory")
    file.Failed(reason:) -> Failed(reason:)
  }
}

/// Waits up to `timeout` milliseconds for bytes, and returns those that
/// came (at least one).
pub fn receive(
  from socket: Socket,
  within timeout: Int,
) -> Result(BitArray, TlsError) {
  tls_receive(socket.handle, timeout)
}

/// Waits as long as it takes for bytes, and returns those that came.
pub fn receive_forever(from socket: Socket) -> Result(BitArray, TlsError) {
  tls_receive(socket.handle, -1)
}

/// Has `Nil` sent to `subject` once the socket may have bytes to receive:
/// as `tcp.notify_readable` does. The message can come with nothing to
/// receive (such as when the peer sent TLS's own messages): ask again then.
pub fn notify_readable(
  socket: Socket,
  subject: Subject(Nil),
) -> Result(Nil, TlsError) {
  case tls_pending(socket.handle) {
    True -> Ok(process.send(subject, Nil))
    False ->
      tcp.notify_readable(socket.tcp, subject)
      |> result.map_error(from_tcp)
  }
}

/// The application protocol chosen in the handshake (ALPN), if any.
pub fn protocol(socket: Socket) -> Result(String, Nil) {
  tls_protocol(socket.handle)
}

/// The address and port of the other side.
pub fn peer_address(socket: Socket) -> Result(#(String, Int), TlsError) {
  tcp.peer_address(socket.tcp) |> result.map_error(from_tcp)
}

/// Tells the peer this side is done sending (TLS's close_notify), and stops
/// sending: receiving still works.
pub fn shutdown(socket: Socket) -> Result(Nil, TlsError) {
  use _ <- result.try(tls_shutdown(socket.handle))
  tcp.shutdown(socket.tcp) |> result.map_error(from_tcp)
}

/// Closes a socket, telling the peer first if it can without waiting.
/// Processes waiting for it get `Closed`.
pub fn close(socket: Socket) -> Nil {
  let _ = tls_shutdown(socket.handle)
  tcp.close(socket.tcp)
}

/// Gives a socket of the running process to another process: see
/// `tcp.give`.
pub fn give(socket: Socket, to pid: Pid) -> Result(Nil, Nil) {
  tcp.give(socket.tcp, pid)
}

fn from_tcp(error: tcp.TcpError) -> TlsError {
  case error {
    tcp.Closed -> Closed
    tcp.Timeout -> Timeout
    tcp.Failed(reason:) -> Failed(reason:)
    tcp.ConnectionRefused -> Failed("connection refused")
    tcp.AddressInUse -> Failed("address in use")
    tcp.HostNotFound -> Failed("host not found")
  }
}

@external(native, "../gust_tls.c", "gust_tls_server_context")
fn tls_server_context(
  certificates: String,
  key: String,
  protocols: List(String),
) -> Result(Int, String)

@external(native, "../gust_tls.c", "gust_tls_client_context")
fn tls_client_context(
  verify: Int,
  authorities: String,
  protocols: List(String),
) -> Result(Int, String)

@external(native, "../gust_tls.c", "gust_tls_accept")
fn tls_accept(context: Int, handle: Int, timeout: Int) -> Result(Nil, TlsError)

@external(native, "../gust_tls.c", "gust_tls_connect")
fn tls_connect(
  context: Int,
  handle: Int,
  host: String,
  timeout: Int,
) -> Result(Nil, TlsError)

@external(native, "../gust_tls.c", "gust_tls_send")
fn tls_send(handle: Int, data: BitArray) -> Result(Nil, TlsError)

@external(native, "../gust_tls.c", "gust_tls_receive")
fn tls_receive(handle: Int, timeout: Int) -> Result(BitArray, TlsError)

@external(native, "../gust_tls.c", "gust_tls_pending")
fn tls_pending(handle: Int) -> Bool

@external(native, "../gust_tls.c", "gust_tls_protocol")
fn tls_protocol(handle: Int) -> Result(String, Nil)

@external(native, "../gust_tls.c", "gust_tls_shutdown")
fn tls_shutdown(handle: Int) -> Result(Nil, TlsError)
