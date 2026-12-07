# gale

An HTTP/1.1 server, with WebSockets and TLS, for the native target of
gleamx, on gust (as mist is on glisten), with `gleam_http`'s requests and
responses.

```gleam
import gale
import gleam/bytes_tree
import gleam/http/request
import gleam/http/response
import gleam/native/process

pub fn main() {
  let assert Ok(_) =
    gale.new(fn(request) {
      case request.path_segments(request) {
        ["echo"] -> {
          let assert Ok(request) = gale.read_body(request, 1_000_000)
          response.new(200)
          |> response.set_body(gale.Bytes(bytes_tree.from_bit_array(request.body)))
        }
        _ ->
          response.new(200)
          |> response.set_body(gale.Bytes(bytes_tree.from_string("Hello!")))
      }
    })
    |> gale.port(4000)
    |> gale.start
  process.sleep_forever()
}
```

- Requests: keep-alive and pipelining, bodies with `Content-Length` or
  chunked (read with `read_body`; a body not read is skipped), `Expect:
  100-continue`, `HEAD`.
- Responses: `Bytes`, `Chunked` from a `Yielder` (sent as they are
  made), or a file's bytes (`send_file(path, offset:, limit:)`, like
  mist's), sent with `sendfile` over HTTP.
- Static files: `serve_file(request, path)` answers with a file, its
  `content-type` from its extension (`mime_type`), `last-modified` and
  `etag`, 304 Not Modified for conditional requests, and `range` requests
  (206 Partial Content, or 416).
- WebSockets: `websocket(request:, on_init:, handler:, on_close:)` runs one
  in the connection's process, with text, binary and custom messages
  (selected with the selector `on_init` gives), fragments, pings and
  close codes.
- TLS: `with_tls(certificates:, key:)`, through gust (OpenSSL).

Not yet: idle connection timeouts, HTTP/2.

`gleam run -m bench/hello` serves "Hello, World!" on port 4000, for HTTP
benchmarks such as `wrk -t8 -c256 http://127.0.0.1:4000/`; `bench/files`
serves files (`/small`, 1 KiB, `/medium`, 64 KiB, and `/large`, 1 MiB)
with `serve_file` the same way.
