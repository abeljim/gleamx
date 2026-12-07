# gust

TCP and TLS servers for the native target of gleamx, on `gleam_native`'s
processes and sockets: each connection is handled by a process of its own,
running a loop over the bytes that come and the messages it is sent.

```gleam
import gleam/bytes_tree
import gleam/native/process
import gleam/option.{None}
import gust

pub fn main() {
  // An echo server.
  let assert Ok(_) =
    gust.new(fn(_connection) { #(Nil, None) }, fn(state, message, connection) {
      let assert gust.Packet(bytes) = message
      let assert Ok(Nil) =
        gust.send(connection, bytes_tree.from_bit_array(bytes))
      gust.continue(state)
    })
    |> gust.with_tls(certificates: "server.pem", key: "server.key")
    |> gust.start(on: 4000)
  process.sleep_forever()
}
```

- `gust`: servers (`new`, `bind`, `with_tls`, `with_protocols` for ALPN,
  `with_close`, `start`, `supervised`) and their connections (`send`,
  `send_file`, `receive`, `subject`, `get_client_info`, `protocol`).
- `gust/tls`: TLS sockets over `gleam/native/tcp` ones, as a server or a
  client (verifying servers with the system's authorities or a file's).
- `gust/transport`: TCP or TLS sockets, used the same way.

TLS is OpenSSL's (3.0 or newer), found with pkg-config (or linked with
`-lssl -lcrypto` without it): building needs its headers (`libssl-dev` on
Debian and Ubuntu, `openssl` with Nix or Homebrew). The tests use
`test/certificates`: a test certificate authority's (`ca.pem`), and the
`localhost` and `127.0.0.1` certificate it signed (`server.pem`, with
`server.key`), valid until 2126.
