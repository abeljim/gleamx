import gale
import gale/client
import gleam/bit_array
import gleam/bytes_tree
import gleam/http
import gleam/http/request.{type Request}
import gleam/http/response
import gleam/int
import gleam/list
import gleam/native/file
import gleam/native/process
import gleam/option.{None, Some}
import gleam/string
import gleam/yielder

/// A server on a free port of the loopback interface: returns the port.
fn serve(
  handler: fn(Request(gale.Connection)) -> response.Response(gale.ResponseData),
) -> Int {
  let assert Ok(started) =
    gale.new(handler)
    |> gale.bind("127.0.0.1")
    |> gale.port(0)
    |> gale.after_start(fn(_, _, _) { Nil })
    |> gale.start
  started.data.port
}

fn text(status: Int, body: String) -> response.Response(gale.ResponseData) {
  response.new(status)
  |> response.set_body(gale.Bytes(bytes_tree.from_string(body)))
}

/// Answers with what it was asked, and the body it read.
fn describe(
  request: Request(gale.Connection),
) -> response.Response(gale.ResponseData) {
  case gale.read_body(request, 1000) {
    Ok(request) -> {
      let assert Ok(body) = bit_array.to_string(request.body)
      text(
        200,
        string.join(
          [
            http.method_to_string(request.method),
            request.host,
            string.inspect(request.port),
            request.path,
            string.inspect(request.query),
            string.inspect(request.get_header(request, "x-test")),
            body,
          ],
          "|",
        ),
      )
    }
    Error(gale.ExcessBody) -> text(413, "too large")
    Error(gale.MalformedBody) -> text(400, "malformed")
  }
}

pub fn hello_test() {
  let port = serve(fn(_) { text(200, "Hello!") })
  let socket = client.connect(port)
  let response = client.get(socket, "/")
  let assert 200 = response.status
  let assert <<"Hello!":utf8>> = response.body
  let assert Ok("6") = list.key_find(response.headers, "content-length")
  client.close(socket)
}

pub fn request_parts_test() {
  let port = serve(describe)
  let socket = client.connect(port)
  let response =
    client.request(
      socket,
      "GET /a/b?c=1&d HTTP/1.1\r\nHost: example.com:8080\r\nX-Test:  value \r\n\r\n",
    )
  let assert <<
    "GET|example.com|Some(8080)|/a/b|Some(\"c=1&d\")|Ok(\"value\")|":utf8,
  >> = response.body
  let response =
    client.request(socket, "DELETE /x HTTP/1.1\r\nHost: [::1]:99\r\n\r\n")
  let assert <<"DELETE|[::1]|Some(99)|/x|None|Error(Nil)|":utf8>> =
    response.body
  // Absolute form.
  let response =
    client.request(
      socket,
      "GET http://other/y?z HTTP/1.1\r\nHost: other\r\n\r\n",
    )
  let assert <<"GET|other|None|/y|Some(\"z\")|Error(Nil)|":utf8>> =
    response.body
  client.close(socket)
}

/// Requests on one connection, one after the other or all at once.
pub fn keep_alive_test() {
  let count = fn(request: Request(gale.Connection)) { text(200, request.path) }
  let port = serve(count)
  let socket = client.connect(port)
  list.each(["/1", "/2", "/3"], fn(path) {
    let response = client.get(socket, path)
    let assert True = response.body == <<path:utf8>>
  })
  // Pipelined.
  client.send_text(
    socket,
    "GET /a HTTP/1.1\r\nHost: x\r\n\r\nGET /b HTTP/1.1\r\nHost: x\r\n\r\nGET /c HTTP/1.1\r\nHost: x\r\n\r\n",
  )
  let #(a, rest) = client.read_response(socket, <<>>, False)
  let #(b, rest) = client.read_response(socket, rest, False)
  let #(c, _) = client.read_response(socket, rest, False)
  let assert [<<"/a":utf8>>, <<"/b":utf8>>, <<"/c":utf8>>] = [
    a.body,
    b.body,
    c.body,
  ]
  client.close(socket)
}

/// A request's head coming a few bytes at a time.
pub fn slow_head_test() {
  let port = serve(describe)
  let socket = client.connect(port)
  let request =
    "POST /slow HTTP/1.1\r\nHost: h\r\nContent-Length: 5\r\n\r\nhello"
  string.to_graphemes(request)
  |> list.sized_chunk(7)
  |> list.each(fn(part) { client.send_text(socket, string.concat(part)) })
  let #(response, _) = client.read_response(socket, <<>>, False)
  let assert <<"POST|h|None|/slow|None|Error(Nil)|hello":utf8>> = response.body
  client.close(socket)
}

pub fn content_length_body_test() {
  let port = serve(describe)
  let socket = client.connect(port)
  let response =
    client.request(
      socket,
      "POST / HTTP/1.1\r\nHost: h\r\nContent-Length: 11\r\n\r\nhello world",
    )
  let assert <<"POST|h|None|/|None|Error(Nil)|hello world":utf8>> =
    response.body
  // And the connection goes on.
  let response = client.get(socket, "/next")
  let assert 200 = response.status
  client.close(socket)
}

pub fn chunked_body_test() {
  let port = serve(describe)
  let socket = client.connect(port)
  let response =
    client.request(
      socket,
      "PUT / HTTP/1.1\r\nHost: h\r\nTransfer-Encoding: chunked\r\n\r\n5;ext=1\r\nhello\r\n6\r\n world\r\n0\r\nTrailer: x\r\n\r\n",
    )
  let assert <<"PUT|h|None|/|None|Error(Nil)|hello world":utf8>> = response.body
  let response = client.get(socket, "/next")
  let assert 200 = response.status
  client.close(socket)
}

pub fn excess_body_test() {
  let port = serve(describe)
  let socket = client.connect(port)
  let body = string.repeat("x", 2000)
  let response =
    client.request(
      socket,
      "POST / HTTP/1.1\r\nHost: h\r\nContent-Length: 2000\r\n\r\n" <> body,
    )
  let assert 413 = response.status
  // The unread body is skipped.
  let response = client.get(socket, "/next")
  let assert 200 = response.status
  client.close(socket)
}

/// A body the handler does not read is skipped.
pub fn unread_body_test() {
  let port =
    serve(fn(request: Request(gale.Connection)) { text(200, request.path) })
  let socket = client.connect(port)
  let response =
    client.request(
      socket,
      "POST /first HTTP/1.1\r\nHost: h\r\nContent-Length: 4\r\n\r\nbody",
    )
  let assert <<"/first":utf8>> = response.body
  let response =
    client.request(
      socket,
      "POST /second HTTP/1.1\r\nHost: h\r\nTransfer-Encoding: chunked\r\n\r\n4\r\nbody\r\n0\r\n\r\n",
    )
  let assert <<"/second":utf8>> = response.body
  let response = client.get(socket, "/third")
  let assert <<"/third":utf8>> = response.body
  client.close(socket)
}

pub fn expect_continue_test() {
  let port = serve(describe)
  let socket = client.connect(port)
  client.send_text(
    socket,
    "POST / HTTP/1.1\r\nHost: h\r\nContent-Length: 2\r\nExpect: 100-continue\r\n\r\n",
  )
  let #(continue, rest) = client.read_response(socket, <<>>, False)
  let assert 100 = continue.status
  client.send_text(socket, "ok")
  let #(response, _) = client.read_response(socket, rest, False)
  let assert <<"POST|h|None|/|None|Error(Nil)|ok":utf8>> = response.body
  client.close(socket)
}

pub fn head_test() {
  let port = serve(fn(_) { text(200, "a body") })
  let socket = client.connect(port)
  let response = client.request(socket, "HEAD / HTTP/1.1\r\nHost: h\r\n\r\n")
  let assert 200 = response.status
  let assert Ok("6") = list.key_find(response.headers, "content-length")
  let assert <<>> = response.body
  let response = client.get(socket, "/")
  let assert <<"a body":utf8>> = response.body
  client.close(socket)
}

pub fn chunked_response_test() {
  let port =
    serve(fn(_) {
      response.new(200)
      |> response.set_body(gale.Chunked(
        yielder.from_list(["one", "", "two", "three"])
        |> yielder.map(bytes_tree.from_string),
      ))
    })
  let socket = client.connect(port)
  let response = client.get(socket, "/")
  let assert Ok("chunked") =
    list.key_find(response.headers, "transfer-encoding")
  let assert <<"onetwothree":utf8>> = response.body
  // Keep-alive still.
  let response = client.get(socket, "/")
  let assert <<"onetwothree":utf8>> = response.body
  client.close(socket)
  // HTTP/1.0 has no chunks: the body ends with the connection.
  let socket = client.connect(port)
  let response = client.request(socket, "GET / HTTP/1.0\r\n\r\n")
  let assert <<"onetwothree":utf8>> = response.body
  client.close(socket)
}

pub fn connection_close_test() {
  let port = serve(fn(_) { text(200, "bye") })
  let socket = client.connect(port)
  let response =
    client.request(
      socket,
      "GET / HTTP/1.1\r\nHost: h\r\nConnection: close\r\n\r\n",
    )
  let assert Ok("close") = list.key_find(response.headers, "connection")
  let assert True = client.closed(socket)
  client.close(socket)
  // HTTP/1.0 closes unless asked not to.
  let socket = client.connect(port)
  let response = client.request(socket, "GET / HTTP/1.0\r\n\r\n")
  let assert <<"bye":utf8>> = response.body
  let assert True = client.closed(socket)
  client.close(socket)
  let socket = client.connect(port)
  let response =
    client.request(socket, "GET / HTTP/1.0\r\nConnection: keep-alive\r\n\r\n")
  let assert Ok("keep-alive") = list.key_find(response.headers, "connection")
  let response =
    client.request(socket, "GET / HTTP/1.0\r\nConnection: keep-alive\r\n\r\n")
  let assert <<"bye":utf8>> = response.body
  client.close(socket)
}

pub fn bad_requests_test() {
  let port = serve(fn(_) { text(200, "fine") })
  list.each(
    [
      "NOT HTTP\r\n\r\n",
      "GET / HTTP/1.1\r\n\r\n",
      "GET / HTTP/1.1\r\nHost: h\r\nBad header\r\n\r\n",
      "GET / HTTP/1.1\r\nHost: h\r\nContent-Length: x\r\n\r\n",
      "GET / HTTP/1.1\r\nHost: h\r\nContent-Length: 1\r\nTransfer-Encoding: chunked\r\n\r\n",
      "GET nowhere HTTP/1.1\r\nHost: h\r\n\r\n",
    ],
    fn(request) {
      let socket = client.connect(port)
      let response = client.request(socket, request)
      let assert 400 = response.status
      let assert True = client.closed(socket)
      client.close(socket)
    },
  )
  let socket = client.connect(port)
  let response =
    client.request(
      socket,
      "GET / HTTP/1.1\r\nHost: h\r\nX-Big: "
        <> string.repeat("x", 70_000)
        <> "\r\n\r\n",
    )
  let assert 431 = response.status
  client.close(socket)
}

pub fn https_test() {
  let assert Ok(started) =
    gale.new(fn(request: Request(gale.Connection)) {
      text(200, http.scheme_to_string(request.scheme) <> " " <> request.path)
    })
    |> gale.bind("127.0.0.1")
    |> gale.port(0)
    |> gale.with_tls(
      certificates: "test/certificates/server.pem",
      key: "test/certificates/server.key",
    )
    |> gale.after_start(fn(_, scheme, _) {
      let assert http.Https = scheme
      Nil
    })
    |> gale.start
  let socket = client.connect_tls(started.data.port)
  let response = client.get(socket, "/secure")
  let assert <<"https /secure":utf8>> = response.body
  let response = client.get(socket, "/again")
  let assert <<"https /again":utf8>> = response.body
  client.close(socket)
}

pub fn client_info_test() {
  let port =
    serve(fn(request: Request(gale.Connection)) {
      let assert Ok(info) = gale.get_client_info(request.body)
      text(200, info.address)
    })
  let socket = client.connect(port)
  let response = client.get(socket, "/")
  let assert <<"127.0.0.1":utf8>> = response.body
  client.close(socket)
}

/// Many clients at once, each sending requests.
pub fn many_clients_test() {
  let port = serve(describe)
  let parent = process.new_subject()
  int.range(from: 0, to: 50, with: Nil, run: fn(_, i) {
    process.spawn(fn() {
      let socket = client.connect(port)
      let path = "/" <> int.to_string(i)
      list.each(list.repeat(Nil, 20), fn(_) {
        let response =
          client.request(
            socket,
            "POST "
              <> path
              <> " HTTP/1.1\r\nHost: h\r\nContent-Length: 3\r\n\r\nabc",
          )
        let expected = "POST|h|None|" <> path <> "|None|Error(Nil)|abc"
        let assert True = response.body == <<expected:utf8>>
      })
      client.close(socket)
      process.send(parent, Nil)
    })
    Nil
  })
  list.each(list.repeat(Nil, 50), fn(_) {
    let assert Ok(Nil) = process.receive(parent, 10_000)
  })
}

/// Serves the file at "build/" + the request's path, with the range of the
/// query "offset,limit" (from 0, to its end by default).
fn file_server(request: Request(gale.Connection)) {
  let #(offset, limit) = case request.query {
    Some(query) -> {
      let assert [offset, limit] = string.split(query, ",")
      let assert Ok(offset) = int.parse(offset)
      #(offset, int.parse(limit) |> option.from_result)
    }
    None -> #(0, None)
  }
  case gale.send_file("build" <> request.path, offset:, limit:) {
    Ok(body) ->
      response.new(200)
      |> response.set_header("content-type", "application/octet-stream")
      |> response.set_body(body)
    Error(file.NotFound) -> text(404, "not found")
    Error(file.IsDirectory) -> text(403, "a directory")
    Error(_) -> text(500, "error")
  }
}

/// `size` bytes, not all the same.
fn content(size: Int) -> BitArray {
  int.range(from: 0, to: size, with: [], run: fn(bytes, i) {
    [<<{ i % 241 }>>, ..bytes]
  })
  |> list.reverse
  |> bit_array.concat
}

pub fn send_file_test() {
  let bytes = content(1_000_000)
  let assert Ok(Nil) = file.write_file("build/gale_send_file_test", bytes)
  let port = serve(file_server)
  let socket = client.connect(port)
  // Whole, then parts, on one connection.
  let response = client.get(socket, "/gale_send_file_test")
  assert response.status == 200
  assert list.key_find(response.headers, "content-length") == Ok("1000000")
  assert response.body == bytes
  let response = client.get(socket, "/gale_send_file_test?1000,10")
  let assert Ok(expected) = bit_array.slice(bytes, 1000, 10)
  assert response.body == expected
  let response = client.get(socket, "/gale_send_file_test?999990,")
  let assert Ok(expected) = bit_array.slice(bytes, 999_990, 10)
  assert response.body == expected
  // Past the end: nothing.
  let response = client.get(socket, "/gale_send_file_test?2000000,5")
  assert response.status == 200
  assert response.body == <<>>
  let response = client.get(socket, "/no_such_file")
  assert response.status == 404
  let response = client.get(socket, "/")
  assert response.status == 403
  // HEAD: the length, no body.
  let response =
    client.request(
      socket,
      "HEAD /gale_send_file_test HTTP/1.1\r\nhost: localhost\r\n\r\n",
    )
  assert list.key_find(response.headers, "content-length") == Ok("1000000")
  let response = client.get(socket, "/gale_send_file_test?5,3")
  let assert Ok(expected) = bit_array.slice(bytes, 5, 3)
  assert response.body == expected
  client.close(socket)
  let assert Ok(Nil) = file.delete("build/gale_send_file_test")
}

pub fn send_file_https_test() {
  let bytes = content(500_000)
  let assert Ok(Nil) = file.write_file("build/gale_send_file_https_test", bytes)
  let assert Ok(started) =
    gale.new(file_server)
    |> gale.bind("127.0.0.1")
    |> gale.port(0)
    |> gale.with_tls(
      certificates: "test/certificates/server.pem",
      key: "test/certificates/server.key",
    )
    |> gale.after_start(fn(_, _, _) { Nil })
    |> gale.start
  let socket = client.connect_tls(started.data.port)
  let response = client.get(socket, "/gale_send_file_https_test")
  assert response.body == bytes
  let response = client.get(socket, "/gale_send_file_https_test?70000,70000")
  let assert Ok(expected) = bit_array.slice(bytes, 70_000, 70_000)
  assert response.body == expected
  client.close(socket)
  let assert Ok(Nil) = file.delete("build/gale_send_file_https_test")
}
