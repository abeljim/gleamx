# Native packages

Packages for the native target (see `docs/native-backend.md`): a fork of the
standard library with implementations for it (`@external(native, "file.c",
"symbol")`), and `gleam_native`, the target's own APIs.

- `gleam_stdlib`: `gleam_stdlib` 1.3.0 (requiring Gleam >= 1.13.0, the version
  of this compiler, instead of 1.14.0) with a native external for each function
  without a Gleam implementation, in `src/gleam_stdlib*.c`. Its tests run with
  `gleam test --target native`, through a native runner in its vendored
  gleeunit (`test/gleeunit_ffi.c`); arguments limit the run to modules whose
  names contain one of them, as in `gleam test --target native -- dict_test`.
  Each test runs in a process of its own, like with eunit.
- `gleam_native`: the native target's own APIs: `gleam/native/process`,
  BEAM-style processes (spawning, subjects, selectors, links, monitors,
  timers, names) on the runtime's schedulers, a thread per core (see
  "Processes" and "Schedulers" in
  `docs/native-backend.md`), `gleam/native/tcp`, TCP sockets on its
  event loop (see "I/O"), and actors and supervisors (`actor`,
  `supervisor`, `factory_supervisor`, `supervision`). Designed for the native target
  rather than compatible with `gleam_erlang`: no atoms or `Dynamic`, and exit
  reasons are `Normal`, `Killed` or `Abnormal(String)`. Its tests run with
  `gleam test` (the package's target is native); `gleam run -m
  bench/ping_pong`, `bench/spawn`, `bench/tcp_echo`, `bench/parallel_fib`
  and `bench/parallel_dicts` measure messages, spawning, TCP round trips
  and work spread over the cores.

- `gust`: TCP and TLS servers, like glisten: a connection's process runs a
  loop over the bytes that come and the messages it is sent. `gust/tls` is
  TLS (servers and clients) with OpenSSL 3, found with pkg-config, the only
  library outside libc the native packages use (see "Linking libraries" in
  `docs/native-backend.md`). Its tests need OpenSSL's headers (`libssl-dev`
  on Debian and Ubuntu) and use `test/certificates`, a test authority's.
- `gale`: an HTTP/1.1 server with WebSockets and TLS, on gust, like mist:
  `gleam_http`'s requests and responses, keep-alive, chunked bodies both
  ways, `Expect: 100-continue`. `gleam run -m bench/hello` serves "Hello,
  World!" on port 4000 for HTTP benchmarks.

To use them, depend on them by path:

```toml
[dependencies]
gleam_stdlib = { path = "<gleamx>/native/gleam_stdlib" }
gleam_native = { path = "<gleamx>/native/gleam_native" }
gale = { path = "<gleamx>/native/gale" }
gust = { path = "<gleamx>/native/gust" }
```
