//// A server answering `GET /<name>` with the file `build/bench/<name>`
//// (with `serve_file`), for HTTP benchmarks: `gleam run -m bench/files`,
//// then `wrk http://127.0.0.1:4000/<name>` for instance. It makes
//// `build/bench/small` (1 KiB), `build/bench/medium` (64 KiB) and
//// `build/bench/large` (1 MiB).

import gale
import gleam/native/file
import gleam/native/process
import gleam/string

pub fn main() -> Nil {
  let assert Ok(Nil) =
    file.write_file("build/bench/small", <<string.repeat("a", 1024):utf8>>)
  let assert Ok(Nil) =
    file.write_file("build/bench/medium", <<string.repeat("c", 65_536):utf8>>)
  let assert Ok(Nil) =
    file.write_file("build/bench/large", <<
      string.repeat("b", 1024 * 1024):utf8,
    >>)
  let assert Ok(_) =
    gale.new(fn(request) {
      gale.serve_file(request, "build/bench" <> request.path)
    })
    |> gale.bind("127.0.0.1")
    |> gale.port(4000)
    |> gale.start
  process.sleep_forever()
}
