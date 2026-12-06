import gleam/native/actor
import gleam/native/process.{type Subject}

pub type Message {
  Add(Int)
  Get(reply: Subject(Int))
  Stop
  Crash(reason: String)
}

fn counter(count: Int, message: Message) -> actor.Next(Int, Message) {
  case message {
    Add(n) -> actor.continue(count + n)
    Get(reply) -> {
      process.send(reply, count)
      actor.continue(count)
    }
    Stop -> actor.stop()
    Crash(reason) -> actor.stop_abnormal(reason)
  }
}

fn start_counter() -> actor.Started(Subject(Message)) {
  let assert Ok(started) =
    actor.new(0)
    |> actor.on_message(counter)
    |> actor.start
  started
}

pub fn counter_test() {
  let actor.Started(pid:, data: subject) = start_counter()
  process.send(subject, Add(2))
  process.send(subject, Add(3))
  assert process.call(subject, waiting: 100, sending: Get) == 5
  assert process.subject_owner(subject) == Ok(pid)
}

pub fn stop_test() {
  let actor.Started(pid:, data: subject) = start_counter()
  let monitor = process.monitor(pid)
  process.send(subject, Stop)
  let assert Ok(process.Normal) =
    process.new_selector()
    |> process.select_specific_monitor(monitor, fn(down) { down.reason })
    |> process.selector_receive(1000)
}

pub fn stop_abnormal_test() {
  let parent = process.new_subject()
  // Its link to the actor would end the test: start it in a process
  // trapping exits.
  process.spawn_unlinked(fn() {
    process.trap_exits(True)
    let actor.Started(pid:, data: subject) = start_counter()
    process.send(subject, Crash("boom"))
    let assert Ok(exit) =
      process.new_selector()
      |> process.select_trapped_exits(fn(exit) { exit })
      |> process.selector_receive(1000)
    process.send(parent, #(exit.pid == pid, exit.reason))
  })
  let assert Ok(#(True, process.Abnormal("boom"))) =
    process.receive(parent, 1000)
}

pub fn initialiser_test() {
  let assert Ok(actor.Started(data: #(subject, extra), ..)) =
    actor.new_with_initialiser(within: 100, run: fn(subject) {
      actor.initialised(10)
      |> actor.returning(#(subject, "extra"))
      |> Ok
    })
    |> actor.on_message(counter)
    |> actor.start
  assert extra == "extra"
  assert process.call(subject, waiting: 100, sending: Get) == 10
}

pub fn init_failed_test() {
  let assert Error(actor.InitFailed("no")) =
    actor.new_with_initialiser(within: 100, run: fn(_) { Error("no") })
    |> actor.start
  // The test is still running: the actor was unlinked before it exited.
  process.sleep(1)
}

pub fn init_exited_test() {
  let parent = process.new_subject()
  process.spawn_unlinked(fn() {
    process.trap_exits(True)
    let result =
      actor.new_with_initialiser(within: 100, run: fn(_) { panic as "oops" })
      |> actor.start
    process.send(parent, result)
  })
  let assert Ok(Error(actor.InitExited(process.Abnormal("oops")))) =
    process.receive(parent, 1000)
}

pub fn init_timeout_test() {
  let parent = process.new_subject()
  let assert Error(actor.InitTimeout) =
    actor.new_with_initialiser(within: 10, run: fn(_) {
      process.send(parent, process.self())
      process.sleep_forever()
      Ok(actor.initialised(Nil))
    })
    |> actor.start
  let assert Ok(pid) = process.receive(parent, 0)
  assert !process.is_alive(pid)
}

pub fn named_test() {
  let name = process.new_name()
  let assert Ok(actor.Started(pid:, data: subject)) =
    actor.new(0)
    |> actor.on_message(counter)
    |> actor.named(name)
    |> actor.start
  assert subject == process.named_subject(name)
  assert process.named(name) == Ok(pid)
  process.send(process.named_subject(name), Add(1))
  assert process.call(subject, waiting: 100, sending: Get) == 1

  let assert Error(actor.InitFailed("name already registered")) =
    actor.new(0)
    |> actor.named(name)
    |> actor.start
}

pub type Selected {
  Count(Message)
  Tick(Int)
}

fn selected(count: Int, message: Selected) -> actor.Next(Int, Selected) {
  case message {
    Tick(n) | Count(Add(n)) -> actor.continue(count + n)
    Count(Get(reply)) -> {
      process.send(reply, count)
      actor.continue(count)
    }
    Count(_) -> actor.stop()
  }
}

/// Subjects are owned by the process making them: the actor makes the
/// ones it selects.
pub fn selecting_test() {
  let assert Ok(actor.Started(data: #(subject, ticks), ..)) =
    actor.new_with_initialiser(within: 100, run: fn(subject) {
      let ticks = process.new_subject()
      actor.initialised(0)
      |> actor.selecting(
        process.new_selector() |> process.select_map(ticks, Tick),
      )
      |> actor.returning(#(subject, ticks))
      |> Ok
    })
    |> actor.on_message(selected)
    |> actor.start
  process.send(ticks, 5)
  process.send(subject, Count(Add(1)))
  let get = fn(reply) { Count(Get(reply)) }
  assert process.call(subject, waiting: 100, sending: get) == 6
}

pub fn with_selector_test() {
  let assert Ok(actor.Started(data: #(subject, first, second), ..)) =
    actor.new_with_initialiser(within: 100, run: fn(subject) {
      let first = process.new_subject()
      let second = process.new_subject()
      actor.initialised(#(0, second))
      |> actor.selecting(
        process.new_selector() |> process.select_map(first, Tick),
      )
      |> actor.returning(#(subject, first, second))
      |> Ok
    })
    |> actor.on_message(fn(state, message) {
      let #(count, second) = state
      case message {
        // After the first tick, ticks come from `second` instead.
        Tick(n) ->
          actor.continue(#(count + n, second))
          |> actor.with_selector(
            process.new_selector() |> process.select_map(second, Tick),
          )
        Count(Get(reply)) -> {
          process.send(reply, count)
          actor.continue(state)
        }
        Count(_) -> actor.continue(state)
      }
    })
    |> actor.start
  process.send(first, 1)
  process.send(first, 10)
  process.send(second, 100)
  let get = fn(reply) { Count(Get(reply)) }
  assert process.call(subject, waiting: 100, sending: get) == 101
}

pub fn exit_test() {
  assert exit_reason(fn() { process.exit(process.Normal) }) == process.Normal
  let trapping = fn() {
    process.trap_exits(True)
    process.exit(process.Abnormal("bye"))
  }
  assert exit_reason(trapping) == process.Abnormal("bye")
}

/// Runs `run` in a new process once it is monitored (it runs in parallel:
/// it could exit before), returning the process's exit reason.
pub fn exit_reason(run: fn() -> a) -> process.ExitReason {
  let reply = process.new_subject()
  let pid =
    process.spawn_unlinked(fn() {
      let go = process.new_subject()
      process.send(reply, go)
      let assert Ok(Nil) = process.receive(go, 1000)
      run()
    })
  let assert Ok(go) = process.receive(reply, 1000)
  let monitor = process.monitor(pid)
  process.send(go, Nil)
  let assert Ok(reason) =
    process.new_selector()
    |> process.select_specific_monitor(monitor, fn(down) { down.reason })
    |> process.selector_receive(10_000)
  reason
}
