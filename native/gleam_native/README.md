# gleam_native

The native target's own APIs, for gleamx (see `native/README.md` and
`docs/native-backend.md` in the gleamx repository).

```gleam
import gleam/native/process

pub fn main() {
  let subject = process.new_subject()
  process.spawn(fn() { process.send(subject, "Hello from another process!") })
  let assert Ok(greeting) = process.receive(subject, within: 1000)
  echo greeting
}
```

- `gleam/native/process`: BEAM-style processes, run in parallel on a
  thread per core (`GLEAM_RT_SCHEDULERS` threads, if set).
- `gleam/native/tcp`: TCP sockets on the runtime's event loop: a process
  waiting for one lets the others run, or asks for a message when one is
  readable (`notify_readable`), to wait for it and other messages at once.
- `gleam/native/file`: files, read without stopping other processes (calls
  that can wait for the disk run on the runtime's threads), and sent on
  sockets with `tcp.send_file` (`sendfile` on Linux).
- `gleam/native/actor`: processes holding a state, handling messages one at
  a time.
- `gleam/native/supervisor`, `gleam/native/factory_supervisor` and
  `gleam/native/supervision`: supervisors restarting their children (one
  for one, one for all, rest for one), with children fixed at start or
  started while they run.

`gleam test` runs the tests natively, each in a process of its own;
`gleam run -m bench/ping_pong`, `bench/spawn`, `bench/tcp_echo`,
`bench/parallel_fib` and `bench/parallel_dicts` time messages, spawning,
TCP round trips and work spread over the cores.
