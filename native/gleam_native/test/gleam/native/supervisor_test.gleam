import gleam/native/actor
import gleam/native/process.{type ExitMessage, type Pid, type Subject}
import gleam/native/supervision.{type ChildSpecification}
import gleam/native/supervisor

/// What the children of these tests tell them.
pub type Event {
  Began(String, Pid)
  Ended(String)
}

pub type Control {
  Exit(ExitMessage)
}

/// A child trapping exits: it tells `events` when it starts, and when it
/// gets an exit signal (stopping with the signal's reason).
pub fn start_child(
  label: String,
  events: Subject(Event),
) -> Result(actor.Started(Nil), actor.StartError) {
  actor.new_with_initialiser(within: 100, run: fn(_) {
    process.trap_exits(True)
    process.send(events, Began(label, process.self()))
    actor.initialised(Nil)
    |> actor.selecting(
      process.new_selector() |> process.select_trapped_exits(Exit),
    )
    |> Ok
  })
  |> actor.on_message(fn(_, message) {
    let Exit(exit) = message
    process.send(events, Ended(label))
    case exit.reason {
      process.Normal -> actor.stop()
      process.Killed -> actor.stop_abnormal("killed")
      process.Abnormal(reason) -> actor.stop_abnormal(reason)
    }
  })
  |> actor.start
}

fn child(label: String, events: Subject(Event)) -> ChildSpecification(Nil) {
  supervision.worker(fn() { start_child(label, events) })
}

pub fn next(events: Subject(Event)) -> Event {
  let assert Ok(event) = process.receive(events, 1000)
  event
}

pub fn began(events: Subject(Event), label: String) -> Pid {
  let assert Began(began, pid) = next(events)
  assert began == label
  pid
}

pub fn ended(events: Subject(Event), label: String) -> Nil {
  assert next(events) == Ended(label)
}

pub fn nothing_more(events: Subject(Event)) -> Nil {
  assert process.receive(events, 20) == Error(Nil)
}

/// Waits for a process to exit, returning its reason.
pub fn exit_reason(pid: Pid) -> process.ExitReason {
  let monitor = process.monitor(pid)
  let assert Ok(reason) =
    process.new_selector()
    |> process.select_specific_monitor(monitor, fn(down) { down.reason })
    |> process.selector_receive(1000)
  reason
}

/// Runs `start` in a process of its own (the supervisor's parent),
/// returning that process and what `start` returned.
pub fn start_from_parent(start: fn() -> a) -> #(Pid, a) {
  let reply = process.new_subject()
  let parent =
    process.spawn_unlinked(fn() {
      process.send(reply, start())
      process.sleep_forever()
    })
  let assert Ok(started) = process.receive(reply, 1000)
  #(parent, started)
}

pub fn one_for_one_test() {
  let events = process.new_subject()
  let assert Ok(_) =
    supervisor.new(supervisor.OneForOne)
    |> supervisor.add(child("a", events))
    |> supervisor.add(child("b", events))
    |> supervisor.start
  let a = began(events, "a")
  let _ = began(events, "b")
  process.kill(a)
  assert began(events, "a") != a
  nothing_more(events)
}

pub fn one_for_all_test() {
  let events = process.new_subject()
  let assert Ok(_) =
    supervisor.new(supervisor.OneForAll)
    |> supervisor.add(child("a", events))
    |> supervisor.add(child("b", events))
    |> supervisor.add(child("c", events))
    |> supervisor.start
  let _ = began(events, "a")
  let b = began(events, "b")
  let _ = began(events, "c")
  process.kill(b)
  ended(events, "c")
  ended(events, "a")
  let _ = began(events, "a")
  let _ = began(events, "b")
  let _ = began(events, "c")
  nothing_more(events)
}

pub fn rest_for_one_test() {
  let events = process.new_subject()
  let assert Ok(_) =
    supervisor.new(supervisor.RestForOne)
    |> supervisor.add(child("a", events))
    |> supervisor.add(child("b", events))
    |> supervisor.add(child("c", events))
    |> supervisor.start
  let _ = began(events, "a")
  let b = began(events, "b")
  let _ = began(events, "c")
  process.kill(b)
  ended(events, "c")
  let _ = began(events, "b")
  let _ = began(events, "c")
  nothing_more(events)
}

pub fn too_many_restarts_test() {
  let events = process.new_subject()
  let assert Ok(actor.Started(pid: supervisor, ..)) =
    supervisor.new(supervisor.OneForOne)
    |> supervisor.restart_tolerance(intensity: 1, period: 10_000)
    |> supervisor.add(child("a", events))
    |> supervisor.add(child("b", events))
    |> supervisor.start
  // Its exit would end the test.
  process.unlink(supervisor)
  let monitor = process.monitor(supervisor)
  let a = began(events, "a")
  let _ = began(events, "b")
  process.kill(a)
  let a = began(events, "a")
  process.kill(a)
  ended(events, "b")
  let assert Ok(process.Abnormal("too many restarts")) =
    process.new_selector()
    |> process.select_specific_monitor(monitor, fn(down) { down.reason })
    |> process.selector_receive(1000)
}

pub fn restart_test() {
  let events = process.new_subject()
  let assert Ok(_) =
    supervisor.new(supervisor.OneForOne)
    |> supervisor.add(
      child("transient", events) |> supervision.restart(supervision.Transient),
    )
    |> supervisor.add(
      child("temporary", events) |> supervision.restart(supervision.Temporary),
    )
    |> supervisor.start
  let transient = began(events, "transient")
  let temporary = began(events, "temporary")

  // A transient child is restarted after an abnormal exit only.
  process.send_abnormal_exit(transient, "crash")
  ended(events, "transient")
  let transient = began(events, "transient")
  process.send_exit(transient)
  ended(events, "transient")
  nothing_more(events)

  // A temporary child is never restarted.
  process.send_abnormal_exit(temporary, "crash")
  ended(events, "temporary")
  nothing_more(events)
}

pub fn auto_shutdown_test() {
  let events = process.new_subject()
  let assert Ok(actor.Started(pid: supervisor, ..)) =
    supervisor.new(supervisor.OneForOne)
    |> supervisor.auto_shutdown(supervisor.AnySignificant)
    |> supervisor.add(child("a", events))
    |> supervisor.add(
      child("b", events)
      |> supervision.restart(supervision.Transient)
      |> supervision.significant(True),
    )
    |> supervisor.start
  let _ = began(events, "a")
  let b = began(events, "b")
  let monitor = process.monitor(supervisor)
  process.send_exit(b)
  ended(events, "b")
  ended(events, "a")
  let assert Ok(process.Normal) =
    process.new_selector()
    |> process.select_specific_monitor(monitor, fn(down) { down.reason })
    |> process.selector_receive(1000)
}

/// When its parent exits, a supervisor stops its children in reverse order,
/// a nested supervisor's included, and exits with the same reason.
pub fn shutdown_test() {
  let events = process.new_subject()
  let inner =
    supervisor.new(supervisor.OneForOne)
    |> supervisor.add(child("b", events))
    |> supervisor.add(child("c", events))
  let #(parent, started) =
    start_from_parent(fn() {
      supervisor.new(supervisor.OneForOne)
      |> supervisor.add(child("a", events))
      |> supervisor.add(supervisor.supervised(inner))
      |> supervisor.add(child("d", events))
      |> supervisor.start
    })
  let assert Ok(actor.Started(pid: supervisor, ..)) = started
  let _ = began(events, "a")
  let _ = began(events, "b")
  let _ = began(events, "c")
  let _ = began(events, "d")
  let monitor = process.monitor(supervisor)
  process.kill(parent)
  ended(events, "d")
  ended(events, "c")
  ended(events, "b")
  ended(events, "a")
  let assert Ok(process.Killed) =
    process.new_selector()
    |> process.select_specific_monitor(monitor, fn(down) { down.reason })
    |> process.selector_receive(1000)
}

/// A worker that does not stop when asked is killed after its timeout.
pub fn shutdown_timeout_test() {
  let stubborn = process.new_subject()
  let #(parent, _) =
    start_from_parent(fn() {
      supervisor.new(supervisor.OneForOne)
      |> supervisor.add(
        supervision.worker(fn() {
          actor.new_with_initialiser(within: 100, run: fn(_) {
            process.trap_exits(True)
            process.send(stubborn, process.self())
            Ok(actor.initialised(Nil))
          })
          |> actor.start
        })
        |> supervision.timeout(10),
      )
      |> supervisor.start
    })
  let assert Ok(worker) = process.receive(stubborn, 1000)
  let monitor = process.monitor(worker)
  process.kill(parent)
  let assert Ok(process.Killed) =
    process.new_selector()
    |> process.select_specific_monitor(monitor, fn(down) { down.reason })
    |> process.selector_receive(1000)
}

pub fn child_start_failure_test() {
  let events = process.new_subject()
  let assert Error(actor.InitFailed("a child did not start: no")) =
    supervisor.new(supervisor.OneForOne)
    |> supervisor.add(child("a", events))
    |> supervisor.add(
      supervision.worker(fn() {
        actor.new_with_initialiser(within: 100, run: fn(_) { Error("no") })
        |> actor.start
      }),
    )
    |> supervisor.add(child("c", events))
    |> supervisor.start
  let _ = began(events, "a")
  ended(events, "a")
  nothing_more(events)
}

/// A named worker can be found across its restarts.
pub fn named_child_test() {
  let name = process.new_name()
  let assert Ok(_) =
    supervisor.new(supervisor.OneForOne)
    |> supervisor.add(
      supervision.worker(fn() {
        actor.new(0)
        |> actor.on_message(fn(count, reply: Subject(Int)) {
          process.send(reply, count)
          actor.continue(count + 1)
        })
        |> actor.named(name)
        |> actor.start
      }),
    )
    |> supervisor.start
  let subject = process.named_subject(name)
  assert process.call(subject, waiting: 100, sending: fn(reply) { reply }) == 0
  assert process.call(subject, waiting: 100, sending: fn(reply) { reply }) == 1
  let assert Ok(pid) = process.named(name)
  process.kill(pid)
  // The restart happens once the supervisor runs: until then, the name is
  // not registered.
  process.sleep(1)
  assert process.call(subject, waiting: 100, sending: fn(reply) { reply }) == 0
}
