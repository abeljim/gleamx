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

`gleam test` runs the tests natively, each in a process of its own;
`gleam run -m bench/ping_pong` and `gleam run -m bench/spawn` time messages and
spawning.
