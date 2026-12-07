//// A server answering `GET /<name>` with the file `build/bench/<name>`, for
//// HTTP benchmarks: `gleam run -m bench/files`, then
//// `wrk http://127.0.0.1:4000/<name>` for instance. It makes
//// `build/bench/small` (1 KiB) and `build/bench/large` (1 MiB).

import gale
import gleam/bytes_tree
import gleam/http/response
import gleam/native/file
import gleam/native/process
import gleam/option.{None}
import gleam/string

pub fn main() -> Nil {
  let assert Ok(Nil) =
    file.write_file("build/bench/small", <<string.repeat("a", 1024):utf8>>)
  let assert Ok(Nil) =
    file.write_file("build/bench/large", <<
      string.repeat("b", 1024 * 1024):utf8,
    >>)
  let assert Ok(_) =
    gale.new(fn(request) {
      case
        gale.send_file("build/bench" <> request.path, offset: 0, limit: None)
      {
        Ok(body) ->
          response.new(200)
          |> response.set_header("content-type", "application/octet-stream")
          |> response.set_body(body)
        Error(_) ->
          response.new(404)
          |> response.set_body(gale.Bytes(bytes_tree.new()))
      }
    })
    |> gale.bind("127.0.0.1")
    |> gale.port(4000)
    |> gale.start
  process.sleep_forever()
}
