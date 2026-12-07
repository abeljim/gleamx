import gleam/bit_array
import gleam/int
import gleam/list
import gleam/native/file
import gleam/native/process
import gleam/native/tcp
import gleam/native/tcp_test

/// A path in the build directory for a test's file.
fn path(name: String) -> String {
  "build/file_test_" <> name
}

/// `size` bytes, not all the same.
fn content(size: Int) -> BitArray {
  let pattern =
    int.range(from: 250, to: -1, with: <<>>, run: fn(bytes, byte) {
      <<byte, bytes:bits>>
    })
  repeat(pattern, size, <<>>)
}

fn repeat(pattern: BitArray, size: Int, got: BitArray) -> BitArray {
  let length = bit_array.byte_size(got)
  case length >= size {
    True -> {
      let assert Ok(bytes) = bit_array.slice(got, 0, size)
      bytes
    }
    False ->
      case length {
        0 -> repeat(pattern, size, pattern)
        _ -> repeat(pattern, size, bit_array.append(got, got))
      }
  }
}

pub fn write_read_and_delete_test() {
  let path = path("whole")
  let bytes = content(300_000)
  let assert Ok(Nil) = file.write_file(path, bytes)
  let assert Ok(read) = file.read_file(path)
  assert read == bytes
  let assert Ok(file.FileInfo(size: 300_000, kind: file.RegularFile, modified:)) =
    file.path_info(path)
  assert modified > 1_700_000_000
  let assert Ok(Nil) = file.delete(path)
  let assert Error(file.NotFound) = file.read_file(path)
  let assert Error(file.NotFound) = file.delete(path)
}

pub fn empty_file_test() {
  let path = path("empty")
  let assert Ok(Nil) = file.write_file(path, <<>>)
  let assert Ok(<<>>) = file.read_file(path)
  let assert Ok(opened) = file.open(path)
  let assert Ok(<<>>) = file.read(opened, at: 0, bytes: 10)
  file.close(opened)
  let assert Ok(Nil) = file.delete(path)
}

pub fn read_at_offsets_test() {
  let path = path("offsets")
  let bytes = content(100_000)
  let assert Ok(Nil) = file.write_file(path, bytes)
  let assert Ok(opened) = file.open(path)
  let assert Ok(file.FileInfo(size: 100_000, kind: file.RegularFile, ..)) =
    file.info(opened)
  let assert Ok(start) = file.read(opened, at: 0, bytes: 10)
  let assert Ok(expected) = bit_array.slice(bytes, 0, 10)
  assert start == expected
  let assert Ok(middle) = file.read(opened, at: 54_321, bytes: 7000)
  let assert Ok(expected) = bit_array.slice(bytes, 54_321, 7000)
  assert middle == expected
  // Fewer at the end, none past it.
  let assert Ok(end) = file.read(opened, at: 99_990, bytes: 100)
  assert bit_array.byte_size(end) == 10
  let assert Ok(<<>>) = file.read(opened, at: 200_000, bytes: 100)
  let assert Error(file.Failed(_)) = file.read(opened, at: -1, bytes: 1)
  file.close(opened)
  let assert Error(file.Closed) = file.read(opened, at: 0, bytes: 1)
  let assert Error(file.Closed) = file.info(opened)
  let assert Ok(Nil) = file.delete(path)
}

pub fn not_found_test() {
  let assert Error(file.NotFound) = file.open("build/no such file")
  let assert Error(file.NotFound) = file.open("build/no such directory/file")
  let assert Error(file.NotFound) = file.path_info("build/no such file")
  let assert Error(file.NotFound) =
    file.write_file("build/no such directory/file", <<>>)
}

pub fn directory_test() {
  let assert Error(file.IsDirectory) = file.open("src")
  let assert Error(file.IsDirectory) = file.read_file("src")
  let assert Ok(file.FileInfo(kind: file.Directory, ..)) = file.path_info("src")
}

pub fn other_kinds_test() {
  let assert Ok(file.FileInfo(kind: file.Other, ..)) =
    file.path_info("/dev/null")
  let assert Ok(null) = file.open("/dev/null")
  let assert Ok(<<>>) = file.read(null, at: 0, bytes: 10)
  file.close(null)
}

pub fn files_close_with_their_process_test() {
  let path = path("owned")
  let assert Ok(Nil) = file.write_file(path, <<"owned":utf8>>)
  let reply = process.new_subject()
  let owner =
    process.spawn_unlinked(fn() {
      let assert Ok(opened) = file.open(path)
      let done = process.new_subject()
      process.send(reply, #(opened, done))
      process.receive_forever(done)
    })
  let #(opened, done) = process.receive_forever(reply)
  let assert Ok(<<"owned":utf8>>) = file.read(opened, at: 0, bytes: 5)
  let monitor = process.monitor(owner)
  process.send(done, Nil)
  let _ =
    process.new_selector()
    |> process.select_specific_monitor(monitor, fn(_) { Nil })
    |> process.selector_receive_forever
  let assert Error(file.Closed) = file.read(opened, at: 0, bytes: 5)
  let assert Ok(Nil) = file.delete(path)
}

/// Many processes reading at once.
pub fn many_readers_test() {
  let path = path("shared")
  let bytes = content(50_000)
  let assert Ok(Nil) = file.write_file(path, bytes)
  let parent = process.new_subject()
  let readers = 100
  list.each(list.repeat(Nil, readers), fn(_) {
    process.spawn_unlinked(fn() {
      let assert Ok(opened) = file.open(path)
      let assert Ok(read) = file.read(opened, at: 0, bytes: 50_000)
      process.send(parent, read == bytes && file.read_file(path) == Ok(bytes))
    })
  })
  let results =
    list.map(list.repeat(Nil, readers), fn(_) { process.receive(parent, 5000) })
  assert list.all(results, fn(result) { result == Ok(True) })
  let assert Ok(Nil) = file.delete(path)
}

// --- Sending files ---------------------------------------------------------------

/// A connected pair of sockets: the accepted one is the running process's.
fn pair() -> #(tcp.Socket, tcp.Socket) {
  let assert Ok(listener) = tcp.listen(on: "127.0.0.1", port: 0)
  let port = tcp.listener_port(listener)
  let assert Ok(client) = tcp.connect(to: "127.0.0.1", port:, within: 1000)
  let assert Ok(server) = tcp.accept(listener, 1000)
  tcp.close_listener(listener)
  #(server, client)
}

pub fn send_file_test() {
  let path = path("send")
  let bytes = content(3_000_000)
  let assert Ok(Nil) = file.write_file(path, bytes)
  let assert Ok(opened) = file.open(path)
  let #(server, client) = pair()
  // The client receives in a process of its own, while the server sends
  // more than the socket's buffers hold.
  let reply = process.new_subject()
  let assert Ok(_) =
    tcp_test.start_with(client, fn(client) {
      let whole = tcp.receive_exact(client, 3_000_000, 5000)
      let part = tcp.receive_exact(client, 1000, 5000)
      process.send(reply, #(whole, part))
    })
  let assert Ok(Nil) = tcp.send_file(server, opened, at: 0, bytes: 3_000_000)
  let assert Ok(Nil) = tcp.send_file(server, opened, at: 123_456, bytes: 1000)
  let assert Ok(#(Ok(whole), Ok(part))) = process.receive(reply, 5000)
  assert whole == bytes
  let assert Ok(expected) = bit_array.slice(bytes, 123_456, 1000)
  assert part == expected
  // More than the file has.
  let assert Error(tcp.Failed(_)) =
    tcp.send_file(server, opened, at: 2_999_000, bytes: 2000)
  file.close(opened)
  let assert Error(tcp.Failed(_)) =
    tcp.send_file(server, opened, at: 0, bytes: 10)
  tcp.close(server)
  let assert Ok(Nil) = file.delete(path)
}

/// Sending to a peer that is gone is an error, not SIGPIPE ending the
/// program.
pub fn send_file_to_closed_peer_test() {
  let path = path("send_closed")
  let assert Ok(Nil) = file.write_file(path, content(4_000_000))
  let assert Ok(opened) = file.open(path)
  let #(server, client) = pair()
  tcp.close(client)
  let assert Error(tcp.Closed) = send_until_error(server, opened, 10)
  tcp.close(server)
  file.close(opened)
  let assert Ok(Nil) = file.delete(path)
}

fn send_until_error(
  socket: tcp.Socket,
  opened: file.File,
  tries: Int,
) -> Result(Nil, tcp.TcpError) {
  case tcp.send_file(socket, opened, at: 0, bytes: 4_000_000), tries {
    Ok(Nil), 0 -> Ok(Nil)
    Ok(Nil), _ -> send_until_error(socket, opened, tries - 1)
    error, _ -> error
  }
}

@external(native, "../../gleam_native_test_ffi.c", "gleam_native_test_evict")
fn evict(path: String) -> Nil

/// Reading and sending a file that is not in the page cache: on the
/// runtime's pool.
pub fn not_cached_test() {
  let path = path("not_cached")
  let bytes = content(6_000_000)
  let assert Ok(Nil) = file.write_file(path, bytes)
  evict(path)
  let assert Ok(opened) = file.open(path)
  let assert Ok(read) = file.read(opened, at: 0, bytes: 6_000_000)
  assert read == bytes
  evict(path)
  let #(server, client) = pair()
  let reply = process.new_subject()
  let assert Ok(_) =
    tcp_test.start_with(client, fn(client) {
      process.send(reply, tcp.receive_exact(client, 6_000_000, 10_000))
    })
  let assert Ok(Nil) = tcp.send_file(server, opened, at: 0, bytes: 6_000_000)
  let assert Ok(Ok(received)) = process.receive(reply, 10_000)
  assert received == bytes
  tcp.close(server)
  file.close(opened)
  let assert Ok(Nil) = file.delete(path)
}
