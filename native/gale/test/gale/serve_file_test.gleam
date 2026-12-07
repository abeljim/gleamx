import gale
import gale/client
import gale/internal/date
import gleam/list
import gleam/native/file
import gleam/string

pub fn date_test() {
  assert date.format(784_111_777) == "Sun, 06 Nov 1994 08:49:37 GMT"
  assert date.format(0) == "Thu, 01 Jan 1970 00:00:00 GMT"
  assert date.format(951_782_400) == "Tue, 29 Feb 2000 00:00:00 GMT"
  assert date.format(4_102_444_799) == "Thu, 31 Dec 2099 23:59:59 GMT"
  assert date.parse("Sun, 06 Nov 1994 08:49:37 GMT") == Ok(784_111_777)
  assert date.parse("Tue, 29 Feb 2000 00:00:00 GMT") == Ok(951_782_400)
  assert date.parse("Sunday, 06-Nov-94 08:49:37 GMT") == Error(Nil)
  assert date.parse("garbage") == Error(Nil)
  // Round trips, over many years.
  assert list.all(
    [1, 86_399, 1_000_000_000, 1_700_000_000, 2_000_000_000],
    fn(seconds) { date.parse(date.format(seconds)) == Ok(seconds) },
  )
}

pub fn mime_type_test() {
  assert gale.mime_type("index.html") == "text/html; charset=utf-8"
  assert gale.mime_type("/static/app.JS") == "text/javascript; charset=utf-8"
  assert gale.mime_type("logo.png") == "image/png"
  assert gale.mime_type("archive.tar.gz") == "application/gzip"
  assert gale.mime_type("README") == "application/octet-stream"
  assert gale.mime_type("dir.d/README") == "application/octet-stream"
  assert gale.mime_type("data.unknown") == "application/octet-stream"
}

/// A server answering with `build/` + the request's path, a test file.
fn serve() -> Int {
  let assert Ok(started) =
    gale.new(fn(request) { gale.serve_file(request, "build" <> request.path) })
    |> gale.bind("127.0.0.1")
    |> gale.port(0)
    |> gale.after_start(fn(_, _, _) { Nil })
    |> gale.start
  started.data.port
}

fn request(
  socket: client.Socket,
  method: String,
  path: String,
  headers: List(String),
) -> client.Response {
  client.request(
    socket,
    method
      <> " "
      <> path
      <> " HTTP/1.1\r\nhost: localhost\r\n"
      <> string.concat(list.map(headers, fn(header) { header <> "\r\n" }))
      <> "\r\n",
  )
}

fn header(response: client.Response, name: String) -> Result(String, Nil) {
  list.key_find(response.headers, name)
}

pub fn serve_file_test() {
  let text = string.repeat("0123456789", 100)
  let assert Ok(Nil) =
    file.write_file("build/serve_file_test.html", <<text:utf8>>)
  let socket = client.connect(serve())
  let get = fn(headers) {
    request(socket, "GET", "/serve_file_test.html", headers)
  }

  let whole = get([])
  assert whole.status == 200
  assert whole.body == <<text:utf8>>
  assert header(whole, "content-type") == Ok("text/html; charset=utf-8")
  assert header(whole, "content-length") == Ok("1000")
  assert header(whole, "accept-ranges") == Ok("bytes")
  let assert Ok(etag) = header(whole, "etag")
  let assert Ok(last_modified) = header(whole, "last-modified")
  let assert Ok(_) = date.parse(last_modified)

  // Ranges.
  let part = get(["range: bytes=10-19"])
  assert part.status == 206
  assert part.body == <<"0123456789":utf8>>
  assert header(part, "content-range") == Ok("bytes 10-19/1000")
  assert header(part, "content-length") == Ok("10")
  let part = get(["range: bytes=995-"])
  assert part.status == 206
  assert part.body == <<"56789":utf8>>
  assert header(part, "content-range") == Ok("bytes 995-999/1000")
  let part = get(["range: bytes=-3"])
  assert part.body == <<"789":utf8>>
  let part = get(["range: bytes=990-5000"])
  assert header(part, "content-range") == Ok("bytes 990-999/1000")
  assert part.body == <<"0123456789":utf8>>
  let part = get(["range: bytes=-5000"])
  assert part.status == 206
  assert part.body == <<text:utf8>>

  // Not satisfiable, or not understood.
  let unsatisfiable = get(["range: bytes=1000-"])
  assert unsatisfiable.status == 416
  assert header(unsatisfiable, "content-range") == Ok("bytes */1000")
  assert get(["range: bytes=0-0,5-6"]).status == 200
  assert get(["range: lines=1-2"]).status == 200
  assert get(["range: bytes=abc"]).status == 200
  assert get(["range: bytes=5-2"]).status == 200

  // If-Range.
  assert get(["range: bytes=0-1", "if-range: " <> etag]).status == 206
  assert get(["range: bytes=0-1", "if-range: \"other\""]).status == 200
  assert get(["range: bytes=0-1", "if-range: " <> last_modified]).status == 206
  assert get([
      "range: bytes=0-1",
      "if-range: Thu, 01 Jan 1970 00:00:00 GMT",
    ]).status
    == 200

  // Conditional requests.
  let cached = get(["if-none-match: " <> etag])
  assert cached.status == 304
  assert cached.body == <<>>
  assert header(cached, "etag") == Ok(etag)
  assert get(["if-none-match: \"other\", W/" <> etag]).status == 304
  assert get(["if-none-match: *"]).status == 304
  assert get(["if-none-match: \"other\""]).status == 200
  assert get(["if-modified-since: " <> last_modified]).status == 304
  assert get(["if-modified-since: Thu, 01 Jan 1970 00:00:00 GMT"]).status == 200
  // If-None-Match wins over If-Modified-Since.
  assert get([
      "if-none-match: \"other\"",
      "if-modified-since: " <> last_modified,
    ]).status
    == 200

  // HEAD: the length, no body, and no ranges.
  let head =
    request(socket, "HEAD", "/serve_file_test.html", ["range: bytes=0-9"])
  assert head.status == 200
  assert header(head, "content-length") == Ok("1000")
  assert head.body == <<>>

  // Still serving on the same connection.
  assert get([]).body == <<text:utf8>>
  client.close(socket)
  let assert Ok(Nil) = file.delete("build/serve_file_test.html")
}

pub fn serve_file_missing_test() {
  let socket = client.connect(serve())
  let missing = request(socket, "GET", "/no_such_file.txt", [])
  assert missing.status == 404
  // A directory.
  let directory = request(socket, "GET", "/", [])
  assert directory.status == 404
  client.close(socket)
}

pub fn serve_file_empty_test() {
  let assert Ok(Nil) = file.write_file("build/serve_file_empty.txt", <<>>)
  let socket = client.connect(serve())
  let empty = request(socket, "GET", "/serve_file_empty.txt", [])
  assert empty.status == 200
  assert header(empty, "content-length") == Ok("0")
  let ranged =
    request(socket, "GET", "/serve_file_empty.txt", ["range: bytes=-5"])
  assert ranged.status == 416
  client.close(socket)
  let assert Ok(Nil) = file.delete("build/serve_file_empty.txt")
}
