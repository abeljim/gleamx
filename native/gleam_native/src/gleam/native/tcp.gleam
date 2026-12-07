//// TCP sockets, on the native runtime's event loop: a process waiting to
//// accept, connect, send or receive lets the others run.
////
//// A socket belongs to the process that opened (or accepted) it, and closes
//// when that process exits, unless it was given to another one with `give`.
//// Any process can use a socket, but only one at a time can wait to receive
//// from it (and one to send).

import gleam/native/file.{type File}
import gleam/native/process.{type Pid, type Subject}
import gleam/result

/// A socket listening for connections.
pub opaque type ListenSocket {
  ListenSocket(handle: Int)
}

/// A connected socket.
pub opaque type Socket {
  Socket(handle: Int)
}

/// The runtime makes these values: the constructors' order is fixed (see
/// `gleam_native_tcp.c`).
pub type TcpError {
  /// The socket is closed (by this side, or the other).
  Closed
  /// The time given ran out.
  Timeout
  /// Nothing listens at the address connected to.
  ConnectionRefused
  /// Something listens at the address listened at already.
  AddressInUse
  /// The host connected to has no address.
  HostNotFound
  /// Any other error, as the system words it.
  Failed(reason: String)
}

/// Listens for connections at an address (such as `"127.0.0.1"`, or
/// `"0.0.0.0"` and `"::"` for every interface) and a port (0 for any free
/// one: see `listener_port`).
pub fn listen(
  on address: String,
  port port: Int,
) -> Result(ListenSocket, TcpError) {
  tcp_listen(address, port) |> result.map(ListenSocket)
}

/// The port a listening socket listens at.
pub fn listener_port(listener: ListenSocket) -> Int {
  tcp_port(listener.handle)
}

/// The address (such as `"127.0.0.1"` or `"::1"`) and port of the other
/// side of a connected socket.
pub fn peer_address(socket: Socket) -> Result(#(String, Int), TcpError) {
  tcp_peer(socket.handle)
}

/// Waits up to `timeout` milliseconds for a connection to accept.
pub fn accept(
  from listener: ListenSocket,
  within timeout: Int,
) -> Result(Socket, TcpError) {
  tcp_accept(listener.handle, timeout) |> result.map(Socket)
}

/// Waits as long as it takes for a connection to accept.
pub fn accept_forever(from listener: ListenSocket) -> Result(Socket, TcpError) {
  tcp_accept(listener.handle, -1) |> result.map(Socket)
}

/// Connects to a host (a name, looked up, or an address) and port, taking up
/// to `timeout` milliseconds.
pub fn connect(
  to host: String,
  port port: Int,
  within timeout: Int,
) -> Result(Socket, TcpError) {
  tcp_connect(host, port, timeout) |> result.map(Socket)
}

/// Sends bytes, waiting for room as long as it takes.
pub fn send(on socket: Socket, bytes data: BitArray) -> Result(Nil, TcpError) {
  tcp_send(socket.handle, data)
}

/// Sends `count` bytes of a file from `offset`, waiting for room as long as
/// it takes: on Linux, with `sendfile`, from the system's page cache to the
/// socket without copying them. An error if the file has fewer bytes.
///
/// Parts of the file that are not in the page cache are sent by a thread of
/// the runtime's pool, which waits for the disk instead of the scheduler.
pub fn send_file(
  on socket: Socket,
  file source: File,
  at offset: Int,
  bytes count: Int,
) -> Result(Nil, TcpError) {
  tcp_send_file(socket.handle, file.file_handle(source), offset, count)
}

/// Waits up to `timeout` milliseconds for bytes, and returns those that
/// came (at least one).
pub fn receive(
  from socket: Socket,
  within timeout: Int,
) -> Result(BitArray, TcpError) {
  tcp_receive(socket.handle, timeout)
}

/// Waits as long as it takes for bytes, and returns those that came.
pub fn receive_forever(from socket: Socket) -> Result(BitArray, TcpError) {
  tcp_receive(socket.handle, -1)
}

/// Waits up to `timeout` milliseconds for exactly `count` bytes.
pub fn receive_exact(
  from socket: Socket,
  bytes count: Int,
  within timeout: Int,
) -> Result(BitArray, TcpError) {
  tcp_receive_exact(socket.handle, count, timeout)
}

/// Has `Nil` sent to `subject` once the socket has bytes to receive, or is
/// closed: the running process (which must own `subject`) can then wait for
/// them and for other messages at once, with a selector, and `receive` with
/// a timeout of 0 once the message comes. Like Erlang's `{active, once}`.
///
/// The message can come with nothing to receive yet (`receive` times out):
/// ask again. Asking again, or receiving before the message comes, cancels
/// the request. An error if another process waits to receive from the
/// socket.
pub fn notify_readable(
  socket: Socket,
  subject: Subject(Nil),
) -> Result(Nil, TcpError) {
  tcp_notify(socket.handle, process.own_subject_tag(subject))
}

/// Has `Nil` sent to `subject` once the listener may have a connection to
/// accept (`accept` with a timeout of 0 then), as `notify_readable` does
/// for bytes to receive.
pub fn notify_acceptable(
  listener: ListenSocket,
  subject: Subject(Nil),
) -> Result(Nil, TcpError) {
  tcp_notify(listener.handle, process.own_subject_tag(subject))
}

/// The runtime's handle of a socket: for the native code of other packages
/// (gleam_rt.h).
@internal
pub fn socket_handle(socket: Socket) -> Int {
  socket.handle
}

/// Stops sending: the other side receives the end of the stream (`Closed`)
/// once it has the bytes sent before. Receiving still works.
pub fn shutdown(socket: Socket) -> Result(Nil, TcpError) {
  tcp_shutdown(socket.handle)
}

/// Closes a socket. Processes waiting for it get `Closed`.
pub fn close(socket: Socket) -> Nil {
  tcp_close(socket.handle)
}

/// Stops listening.
pub fn close_listener(listener: ListenSocket) -> Nil {
  tcp_close(listener.handle)
}

/// Gives a socket of the running process to another process, so that it
/// closes when that one exits instead. An error if the socket is closed or
/// not the running process's, or the process is not alive.
///
/// Processes run in parallel: a process should only use a socket it is
/// given once it is told that it has it, or it could be done with it, and
/// close it, before this returns.
pub fn give(socket: Socket, to pid: Pid) -> Result(Nil, Nil) {
  case tcp_give(socket.handle, pid) {
    True -> Ok(Nil)
    False -> Error(Nil)
  }
}

@external(native, "../../gleam_native_tcp.c", "gleam_native_tcp_listen")
fn tcp_listen(address: String, port: Int) -> Result(Int, TcpError)

@external(native, "../../gleam_native_tcp.c", "gleam_native_tcp_port")
fn tcp_port(handle: Int) -> Int

@external(native, "../../gleam_native_tcp.c", "gleam_native_tcp_accept")
fn tcp_accept(handle: Int, timeout: Int) -> Result(Int, TcpError)

@external(native, "../../gleam_native_tcp.c", "gleam_native_tcp_connect")
fn tcp_connect(host: String, port: Int, timeout: Int) -> Result(Int, TcpError)

@external(native, "../../gleam_native_tcp.c", "gleam_native_tcp_send")
fn tcp_send(handle: Int, data: BitArray) -> Result(Nil, TcpError)

@external(native, "../../gleam_native_tcp.c", "gleam_native_tcp_send_file")
fn tcp_send_file(
  handle: Int,
  file: Int,
  offset: Int,
  count: Int,
) -> Result(Nil, TcpError)

@external(native, "../../gleam_native_tcp.c", "gleam_native_tcp_receive")
fn tcp_receive(handle: Int, timeout: Int) -> Result(BitArray, TcpError)

@external(native, "../../gleam_native_tcp.c", "gleam_native_tcp_receive_exact")
fn tcp_receive_exact(
  handle: Int,
  count: Int,
  timeout: Int,
) -> Result(BitArray, TcpError)

@external(native, "../../gleam_native_tcp.c", "gleam_native_tcp_shutdown")
fn tcp_shutdown(handle: Int) -> Result(Nil, TcpError)

@external(native, "../../gleam_native_tcp.c", "gleam_native_tcp_close")
fn tcp_close(handle: Int) -> Nil

@external(native, "../../gleam_native_tcp.c", "gleam_native_tcp_give")
fn tcp_give(handle: Int, pid: Pid) -> Bool

@external(native, "../../gleam_native_tcp.c", "gleam_native_tcp_notify")
fn tcp_notify(handle: Int, tag: Int) -> Result(Nil, TcpError)

@external(native, "../../gleam_native_tcp.c", "gleam_native_tcp_peer")
fn tcp_peer(handle: Int) -> Result(#(String, Int), TcpError)
