//// A server answering every request with "Hello, World!", for HTTP
//// benchmarks: `gleam run -m bench/hello`, then `wrk http://127.0.0.1:4000/`
//// for instance.

import gale
import gleam/bytes_tree
import gleam/http/response
import gleam/native/process

pub fn main() -> Nil {
  let body = bytes_tree.from_string("Hello, World!")
  let assert Ok(_) =
    gale.new(fn(_) {
      response.new(200)
      |> response.set_header("content-type", "text/plain")
      |> response.set_body(gale.Bytes(body))
    })
    |> gale.bind("127.0.0.1")
    |> gale.port(4000)
    |> gale.start
  process.sleep_forever()
}
