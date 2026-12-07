//// TCP and TLS servers: each connection is handled by a process of its own,
//// running a loop over the bytes that come and the messages it is sent.
////
//// ```gleam
//// import gleam/bytes_tree
//// import gleam/option.{None}
//// import gust
////
//// pub fn main() {
////   // An echo server.
////   let assert Ok(_) =
////     gust.new(fn(_connection) { #(Nil, None) }, fn(state, message, connection) {
////       let assert gust.Packet(bytes) = message
////       let assert Ok(Nil) =
////         gust.send(connection, bytes_tree.from_bit_array(bytes))
////       gust.continue(state)
////     })
////     |> gust.start(on: 4000)
//// }
//// ```
////
//// A server is an actor accepting connections, which it is linked to: when
//// it exits (stopped by its supervisor, say), they close. A connection's
//// process exiting (panicking, say) does not stop the server.

import gleam/bytes_tree.{type BytesTree}
import gleam/native/actor
import gleam/native/file.{type File}
import gleam/native/process.{
  type ExitMessage, type Pid, type Selector, type Subject,
}
import gleam/native/supervision
import gleam/native/tcp.{type ListenSocket}
import gleam/option.{type Option, None, Some}
import gleam/result
import gust/tls
import gust/transport.{type Socket, type SocketError}

/// What a connection's loop is given.
pub type Message(user_message) {
  /// Bytes that came.
  Packet(BitArray)
  /// A message sent to the connection's subject, or selected by the
  /// selector it gave.
  User(user_message)
}

/// A connection, as its process sees it.
pub opaque type Connection(user_message) {
  Connection(socket: Socket, subject: Subject(user_message))
}

/// What a connection's loop does next.
pub opaque type Next(state, user_message) {
  Continue(state: state, selector: Option(Selector(user_message)))
  NormalStop
  AbnormalStop(reason: String)
}

/// Goes on with `state`.
pub fn continue(state: state) -> Next(state, user_message) {
  Continue(state:, selector: None)
}

/// Receives user messages with `selector` from now on (as well as with the
/// connection's subject).
pub fn with_selector(
  next: Next(state, user_message),
  selector: Selector(user_message),
) -> Next(state, user_message) {
  case next {
    Continue(state:, ..) -> Continue(state:, selector: Some(selector))
    _ -> next
  }
}

/// Closes the connection: its process exits normally.
pub fn stop() -> Next(state, user_message) {
  NormalStop
}

/// Closes the connection: its process exits with `Abnormal(reason)`.
pub fn stop_abnormal(reason: String) -> Next(state, user_message) {
  AbnormalStop(reason)
}

/// How to start a server.
pub opaque type Builder(state, user_message) {
  Builder(
    on_init: fn(Connection(user_message)) ->
      #(state, Option(Selector(user_message))),
    loop: fn(state, Message(user_message), Connection(user_message)) ->
      Next(state, user_message),
    on_close: Option(fn(state) -> Nil),
    interface: String,
    tls: Option(#(String, String)),
    protocols: List(String),
    handshake_timeout: Int,
  )
}

/// A server whose connections start with `on_init`, run in the
/// connection's process (returning its state, and maybe a selector for
/// user messages), and are handled by `loop`.
pub fn new(
  on_init: fn(Connection(user_message)) ->
    #(state, Option(Selector(user_message))),
  loop: fn(state, Message(user_message), Connection(user_message)) ->
    Next(state, user_message),
) -> Builder(state, user_message) {
  Builder(
    on_init:,
    loop:,
    on_close: None,
    interface: "0.0.0.0",
    tls: None,
    protocols: [],
    handshake_timeout: 10_000,
  )
}

/// Runs `on_close` with a connection's state when the other side closes it,
/// or the loop stops.
pub fn with_close(
  builder: Builder(state, user_message),
  on_close: fn(state) -> Nil,
) -> Builder(state, user_message) {
  Builder(..builder, on_close: Some(on_close))
}

/// Listens on `interface`, an address: `"0.0.0.0"` (every IPv4 interface,
/// the default), `"::"` (every interface), `"127.0.0.1"`...
pub fn bind(
  builder: Builder(state, user_message),
  interface: String,
) -> Builder(state, user_message) {
  Builder(..builder, interface:)
}

/// Serves TLS, with the certificate chain of a PEM file (the server's
/// certificate first) and the private key of another.
pub fn with_tls(
  builder: Builder(state, user_message),
  certificates certificates: String,
  key key: String,
) -> Builder(state, user_message) {
  Builder(..builder, tls: Some(#(certificates, key)))
}

/// The application protocols (ALPN) a TLS server speaks, in order of
/// preference, such as `["http/1.1"]`: see `protocol`.
pub fn with_protocols(
  builder: Builder(state, user_message),
  protocols: List(String),
) -> Builder(state, user_message) {
  Builder(..builder, protocols:)
}

/// How long a TLS handshake can take, in milliseconds (10 seconds by
/// default).
pub fn with_handshake_timeout(
  builder: Builder(state, user_message),
  timeout: Int,
) -> Builder(state, user_message) {
  Builder(..builder, handshake_timeout: timeout)
}

/// A started server.
pub type Server {
  Server(pid: Pid, interface: String, port: Int)
}

/// Starts a server listening on `port` (0 for any free one: see
/// `Server`), linked to the running process.
pub fn start(
  builder: Builder(state, user_message),
  on port: Int,
) -> Result(actor.Started(Server), actor.StartError) {
  let parent = process.self()
  use context <- result.try(
    tls_context(builder) |> result.map_error(actor.InitFailed),
  )
  actor.new_with_initialiser(5000, fn(_) {
    use listener <- result.try(
      tcp.listen(on: builder.interface, port:)
      |> result.map_error(fn(error) { "cannot listen: " <> describe(error) }),
    )
    process.trap_exits(True)
    let acceptable = process.new_subject()
    let state = Acceptor(listener:, acceptable:, parent:, builder:, context:)
    let selector =
      process.new_selector()
      |> process.select_map(acceptable, fn(_) { Acceptable })
      |> process.select_trapped_exits(Exited)
    let assert Ok(Nil) = tcp.notify_acceptable(listener, acceptable)
    let server =
      Server(
        pid: process.self(),
        interface: builder.interface,
        port: tcp.listener_port(listener),
      )
    actor.initialised(state)
    |> actor.selecting(selector)
    |> actor.returning(server)
    |> Ok
  })
  |> actor.on_message(acceptor_message)
  |> actor.start
}

/// A server for a supervisor, started on `port`.
pub fn supervised(
  builder: Builder(state, user_message),
  on port: Int,
) -> supervision.ChildSpecification(Server) {
  supervision.worker(fn() { start(builder, port) })
}

fn tls_context(
  builder: Builder(state, user_message),
) -> Result(Option(tls.Context), String) {
  case builder.tls {
    None -> Ok(None)
    Some(#(certificates, key)) ->
      tls.server_context(certificates:, key:, protocols: builder.protocols)
      |> result.map(Some)
  }
}

fn describe(error: tcp.TcpError) -> String {
  case error {
    tcp.AddressInUse -> "address in use"
    tcp.Failed(reason:) -> reason
    tcp.Closed -> "closed"
    tcp.Timeout -> "timeout"
    tcp.ConnectionRefused -> "connection refused"
    tcp.HostNotFound -> "host not found"
  }
}

// --- Connections ------------------------------------------------------------

/// Sends bytes, waiting for room as long as it takes.
pub fn send(
  connection: Connection(user_message),
  bytes: BytesTree,
) -> Result(Nil, SocketError) {
  transport.send(connection.socket, bytes_tree.to_bit_array(bytes))
}

/// Sends `count` bytes of a file from `offset`: with `sendfile` over TCP
/// (see `tcp.send_file`), read and encrypted a chunk at a time over TLS.
pub fn send_file(
  connection: Connection(user_message),
  file source: File,
  at offset: Int,
  bytes count: Int,
) -> Result(Nil, SocketError) {
  transport.send_file(connection.socket, source, offset, count)
}

/// Waits up to `timeout` milliseconds for bytes, and returns those that
/// came (at least one), instead of the loop being given them: to receive
/// the rest of something in the loop, say.
pub fn receive(
  connection: Connection(user_message),
  within timeout: Int,
) -> Result(BitArray, SocketError) {
  transport.receive(connection.socket, timeout)
}

/// The connection's socket.
pub fn socket(connection: Connection(user_message)) -> Socket {
  connection.socket
}

/// The subject whose messages the loop is given (as `User` messages).
pub fn subject(connection: Connection(user_message)) -> Subject(user_message) {
  connection.subject
}

/// The client's address and port.
pub type ClientInfo {
  ClientInfo(address: String, port: Int)
}

pub fn get_client_info(
  connection: Connection(user_message),
) -> Result(ClientInfo, Nil) {
  transport.peer_address(connection.socket)
  |> result.map(fn(peer) { ClientInfo(address: peer.0, port: peer.1) })
  |> result.replace_error(Nil)
}

/// The application protocol a TLS connection's handshake chose (see
/// `with_protocols`), if any.
pub fn protocol(connection: Connection(user_message)) -> Result(String, Nil) {
  case connection.socket {
    transport.Tls(socket) -> tls.protocol(socket)
    transport.Tcp(_) -> Error(Nil)
  }
}

// --- The acceptor -------------------------------------------------------------

type Acceptor(state, user_message) {
  Acceptor(
    listener: ListenSocket,
    acceptable: Subject(Nil),
    parent: Pid,
    builder: Builder(state, user_message),
    context: Option(tls.Context),
  )
}

type AcceptorMessage {
  Acceptable
  Exited(ExitMessage)
}

fn acceptor_message(
  acceptor: Acceptor(state, user_message),
  message: AcceptorMessage,
) -> actor.Next(Acceptor(state, user_message), AcceptorMessage) {
  case message {
    Acceptable -> {
      accept_all(acceptor)
      actor.continue(acceptor)
    }
    // The parent exiting stops the server (and its connections), with the
    // same reason; its connections exiting is nothing to it.
    Exited(process.ExitMessage(pid:, reason:)) if pid == acceptor.parent ->
      process.exit(reason)
    Exited(_) -> actor.continue(acceptor)
  }
}

/// Accepts the connections waiting, and asks to be told of the next ones.
fn accept_all(acceptor: Acceptor(state, user_message)) -> Nil {
  case tcp.accept(acceptor.listener, within: 0) {
    Ok(socket) -> {
      start_connection(acceptor, socket)
      accept_all(acceptor)
    }
    Error(tcp.Timeout) -> {
      let assert Ok(Nil) =
        tcp.notify_acceptable(acceptor.listener, acceptor.acceptable)
      Nil
    }
    Error(_) -> {
      // Out of descriptors, say: try again a little later.
      process.send_after(acceptor.acceptable, 50, Nil)
      Nil
    }
  }
}

/// Starts a connection's process, linked to the acceptor, and gives it the
/// socket. It may be done with the socket before it is given: giving it
/// fails then, and the socket is closed (again).
fn start_connection(
  acceptor: Acceptor(state, user_message),
  socket: tcp.Socket,
) -> Nil {
  let builder = acceptor.builder
  let context = acceptor.context
  let pid = process.spawn(fn() { connection_main(builder, context, socket) })
  case tcp.give(socket, pid) {
    Ok(Nil) -> Nil
    Error(Nil) -> tcp.close(socket)
  }
}

// --- A connection's process ---------------------------------------------------

type Event(user_message) {
  Readable
  Received(user_message)
}

type Handler(state, user_message) {
  Handler(
    builder: Builder(state, user_message),
    connection: Connection(user_message),
    readable: Subject(Nil),
    own: Selector(Event(user_message)),
  )
}

fn connection_main(
  builder: Builder(state, user_message),
  context: Option(tls.Context),
  socket: tcp.Socket,
) -> Nil {
  case handshake(builder, context, socket) {
    Error(Nil) -> tcp.close(socket)
    Ok(socket) -> {
      let subject = process.new_subject()
      let connection = Connection(socket:, subject:)
      let readable = process.new_subject()
      let own =
        process.new_selector()
        |> process.select_map(readable, fn(_) { Readable })
        |> process.select_map(subject, Received)
      let handler = Handler(builder:, connection:, readable:, own:)
      let #(state, selector) = builder.on_init(connection)
      wait(handler, state, selecting(handler, selector))
    }
  }
}

fn handshake(
  builder: Builder(state, user_message),
  context: Option(tls.Context),
  socket: tcp.Socket,
) -> Result(Socket, Nil) {
  case context {
    None -> Ok(transport.Tcp(socket))
    Some(context) ->
      tls.accept(context, socket, within: builder.handshake_timeout)
      |> result.map(transport.Tls)
      |> result.replace_error(Nil)
  }
}

fn selecting(
  handler: Handler(state, user_message),
  selector: Option(Selector(user_message)),
) -> Selector(Event(user_message)) {
  case selector {
    None -> handler.own
    Some(selector) ->
      process.merge_selector(
        process.map_selector(selector, Received),
        handler.own,
      )
  }
}

/// Asks to be told when bytes come, and waits for them or a message.
fn wait(
  handler: Handler(state, user_message),
  state: state,
  selector: Selector(Event(user_message)),
) -> Nil {
  case transport.notify_readable(handler.connection.socket, handler.readable) {
    Ok(Nil) -> handle(handler, state, selector)
    Error(_) -> close(handler, state)
  }
}

fn handle(
  handler: Handler(state, user_message),
  state: state,
  selector: Selector(Event(user_message)),
) -> Nil {
  case process.selector_receive_forever(selector) {
    Readable ->
      case transport.receive(handler.connection.socket, 0) {
        Ok(bytes) -> next(handler, state, selector, Packet(bytes))
        // Nothing yet after all.
        Error(transport.Timeout) -> wait(handler, state, selector)
        Error(_) -> close(handler, state)
      }
    Received(message) -> next(handler, state, selector, User(message))
  }
}

fn next(
  handler: Handler(state, user_message),
  state: state,
  selector: Selector(Event(user_message)),
  message: Message(user_message),
) -> Nil {
  case handler.builder.loop(state, message, handler.connection) {
    Continue(state:, selector: None) -> wait(handler, state, selector)
    Continue(state:, selector: Some(new)) ->
      wait(handler, state, selecting(handler, Some(new)))
    NormalStop -> close(handler, state)
    AbnormalStop(reason) -> {
      close(handler, state)
      process.exit(process.Abnormal(reason))
    }
  }
}

fn close(handler: Handler(state, user_message), state: state) -> Nil {
  case handler.builder.on_close {
    Some(on_close) -> on_close(state)
    None -> Nil
  }
  transport.close(handler.connection.socket)
}
