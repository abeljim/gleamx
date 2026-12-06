//// Processes beyond the upstream tests, written for the native runtime
//// (see "Processes" in the gleamx repository's docs/native-backend.md):
//// scheduling, preemption, copying messages, exits. They pass on Erlang too,
//// but for the `@target(native)` ones.

import gleam/dict
import gleam/erlang/process.{type Subject}
import gleam/int
import gleam/list

pub fn ping_pong_test() {
  let parent = process.new_subject()
  let pid =
    process.spawn_unlinked(fn() {
      let inbox = process.new_subject()
      process.send(parent, inbox)
      pong(inbox)
    })
  let assert Ok(child) = process.receive(parent, 1000)
  let assert 10_000 = ping(child, process.new_subject(), 0)
  process.kill(pid)
}

fn pong(inbox: Subject(#(Int, Subject(Int)))) -> Nil {
  let #(n, reply) = process.receive_forever(inbox)
  process.send(reply, n + 1)
  pong(inbox)
}

fn ping(
  child: Subject(#(Int, Subject(Int))),
  inbox: Subject(Int),
  n: Int,
) -> Int {
  case n {
    10_000 -> n
    _ -> {
      process.send(child, #(n, inbox))
      let assert Ok(m) = process.receive(inbox, 1000)
      ping(child, inbox, m)
    }
  }
}

pub fn many_processes_test() {
  let parent = process.new_subject()
  range(1, 10_000)
  |> list.each(fn(i) { process.spawn(fn() { process.send(parent, i) }) })
  let assert 50_005_000 = sum_messages(parent, 10_000, 0)
}

fn sum_messages(inbox: Subject(Int), count: Int, sum: Int) -> Int {
  case count {
    0 -> sum
    _ -> {
      let assert Ok(n) = process.receive(inbox, 1000)
      sum_messages(inbox, count - 1, sum + n)
    }
  }
}

pub type Shape {
  Circle(radius: Float, centre: #(Float, Float))
  Polygon(points: List(#(Float, Float)), name: String)
}

/// Messages are copied into the receiver's heap: every kind of value
/// survives the trip there and back, and a value shared within a message
/// stays equal.
pub fn copy_test() {
  let shared = range(1, 100)
  let big = int.bitwise_shift_left(1, 100)
  let value = #(
    Circle(1.5, #(2.0, -0.0)),
    Polygon([#(0.0, 0.0), #(1.0, 2.5)], "triangle-ish"),
    #(shared, shared),
    dict.from_list(list.map(range(1, 50), fn(i) { #(int.to_string(i), i) })),
    big,
    <<1, 2, 3, 4, 5:3>>,
    "a string with ünïcödé",
    fn(x) { x + list.length(shared) },
  )
  let parent = process.new_subject()
  process.spawn(fn() {
    let inbox = process.new_subject()
    process.send(parent, inbox)
    let assert Ok(#(value, reply)) = process.receive(inbox, 1000)
    let #(_, _, _, _, _, _, _, f) = value
    process.send(reply, #(value, f(1)))
  })
  let assert Ok(child) = process.receive(parent, 1000)
  let reply = process.new_subject()
  process.send(child, #(value, reply))
  let assert Ok(#(back, 101)) = process.receive(reply, 1000)
  let #(a, b, c, d, e, f, g, _) = value
  let #(a2, b2, c2, d2, e2, f2, g2, _) = back
  assert #(a, b, c, d, e, f, g) == #(a2, b2, c2, d2, e2, f2, g2)
}

/// A process looping forever without receiving is preempted: the others
/// still run, and their timers fire.
pub fn preemption_test() {
  let pid = process.spawn_unlinked(fn() { spin(0) })
  let parent = process.new_subject()
  process.spawn(fn() { process.send(parent, "still running") })
  let assert Ok("still running") = process.receive(parent, 1000)
  process.sleep(20)
  process.kill(pid)
  let assert False = process.is_alive(pid)
}

fn spin(n: Int) -> Nil {
  spin(n + 1)
}

/// An exit spreads along a chain of links; the process trapping exits gets
/// it as a message.
pub fn exit_through_links_test() {
  process.trap_exits(True)
  let parent = process.new_subject()
  let first =
    process.spawn(fn() {
      let last = spawn_chain(5)
      process.send(parent, last)
      process.sleep_forever()
    })
  let assert Ok(last) = process.receive(parent, 1000)
  process.send_abnormal_exit(last, "boom")
  let assert Ok(process.ExitMessage(pid, process.Abnormal(_))) =
    process.new_selector()
    |> process.select_trapped_exits(fn(x) { x })
    |> process.selector_receive(1000)
  assert pid == first
  process.trap_exits(False)
}

fn spawn_chain(n: Int) -> process.Pid {
  case n {
    0 -> process.self()
    _ -> {
      let parent = process.new_subject()
      process.spawn(fn() {
        process.send(parent, spawn_chain(n - 1))
        process.sleep_forever()
      })
      let assert Ok(last) = process.receive(parent, 1000)
      last
    }
  }
}

/// Killing a process ends the processes linked to it, through chains of
/// links, back to the one that killed it.
pub fn kill_through_links_test() {
  let parent = process.new_subject()
  let killer =
    process.spawn_unlinked(fn() {
      let inbox = process.new_subject()
      // killer - a - b
      let a =
        process.spawn(fn() {
          process.send(inbox, process.spawn(process.sleep_forever))
          process.sleep_forever()
        })
      let assert Ok(b) = process.receive(inbox, 1000)
      let go = process.new_subject()
      process.send(parent, #(a, b, go))
      let assert Ok(Nil) = process.receive(go, 1000)
      process.kill(b)
      process.sleep_forever()
    })
  let monitor = process.monitor(killer)
  let assert Ok(#(a, b, go)) = process.receive(parent, 1000)
  process.send(go, Nil)
  let assert Ok(process.ProcessDown(m, _, process.Killed)) =
    process.new_selector()
    |> process.select_monitors(fn(x) { x })
    |> process.selector_receive(1000)
  assert m == monitor
  assert !process.is_alive(a)
  assert !process.is_alive(b)
}

pub fn monitor_dead_process_test() {
  let pid = process.spawn_unlinked(fn() { Nil })
  process.sleep(5)
  let monitor = process.monitor(pid)
  let assert Ok(process.ProcessDown(m, p, process.Abnormal(_))) =
    process.new_selector()
    |> process.select_monitors(fn(x) { x })
    |> process.selector_receive(1000)
  assert m == monitor
  assert p == pid
}

pub fn send_after_name_test() {
  let name = process.new_name("send_after")
  let assert Ok(Nil) = process.register(process.self(), name)
  let subject = process.named_subject(name)
  process.send_after(subject, 5, "later")
  let assert Error(Nil) = process.receive(subject, 0)
  let assert Ok("later") = process.receive(subject, 1000)
  let assert Ok(Nil) = process.unregister(name)
}

/// A panicking process exits with a reason; its monitors see it.
pub fn panic_exit_reason_test() {
  let pid = process.spawn_unlinked(fn() { panic as "on purpose" })
  let monitor = process.monitor(pid)
  let assert Ok(process.ProcessDown(m, _, process.Abnormal(_))) =
    process.new_selector()
    |> process.select_monitors(fn(x) { x })
    |> process.selector_receive(1000)
  assert m == monitor
}

@target(native)
/// Running out of stack ends the process (on Erlang the stack grows until
/// memory runs out).
pub fn stack_overflow_test() {
  let pid = process.spawn_unlinked(fn() { deep(0) })
  let monitor = process.monitor(pid)
  let assert Ok(process.ProcessDown(m, _, process.Abnormal(_))) =
    process.new_selector()
    |> process.select_monitors(fn(x) { x })
    |> process.selector_receive(10_000)
  assert m == monitor
}

@target(native)
fn deep(n: Int) -> Int {
  1 + deep(n + 1)
}

/// The Ints from `from` to `to`.
fn range(from: Int, to: Int) -> List(Int) {
  int.range(from: to, to: from - 1, with: [], run: list.prepend)
}
