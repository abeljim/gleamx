//// Lightweight processes, BEAM-style, on the native runtime.
////
//// Each process has its own heap and stack. Processes share nothing:
//// sending a message copies it into the receiver's heap. A process runs
//// until it waits for a message, sleeps or exits, or has run for 10 ms, then
//// another one runs. When a process panics (or runs out of stack), it exits
//// abnormally, and its links and monitors are told.
////
//// The program exits when `main` returns, whatever other processes are
//// doing.
////
//// See "Processes" in gleamx's `docs/native-backend.md` for how this works.

import gleam/dict.{type Dict}
import gleam/option.{type Option, None, Some}

// --- Processes ---------------------------------------------------------------

/// A process's identifier.
pub type Pid

/// The running process.
@external(native, "../../gleam_native_ffi.c", "gleam_native_self")
pub fn self() -> Pid

/// Starts a process running `running`, linked to the running one: when
/// either exits abnormally, so does the other (unless it traps exits).
@external(native, "../../gleam_native_ffi.c", "gleam_native_spawn")
pub fn spawn(running: fn() -> anything) -> Pid

/// Starts a process running `running`, not linked to the running one.
@external(native, "../../gleam_native_ffi.c", "gleam_native_spawn_unlinked")
pub fn spawn_unlinked(running: fn() -> anything) -> Pid

/// Whether a process has not exited yet.
@external(native, "../../gleam_native_ffi.c", "gleam_native_is_alive")
pub fn is_alive(pid: Pid) -> Bool

/// Waits `milliseconds`, leaving messages in the mailbox.
@external(native, "../../gleam_native_ffi.c", "gleam_native_sleep")
pub fn sleep(milliseconds: Int) -> Nil

/// Waits forever (until an exit signal ends the process).
@external(native, "../../gleam_native_ffi.c", "gleam_native_sleep_forever")
pub fn sleep_forever() -> Nil

// --- Subjects ------------------------------------------------------------------

/// A channel to a process: messages sent to a subject go to its owner's
/// mailbox, and only its owner receives them. A process can have any number
/// of subjects, of different message types.
pub opaque type Subject(message) {
  Subject(owner: Pid, tag: Int)
  NamedSubject(name: Name(message))
}

/// A new subject owned by the running process.
pub fn new_subject() -> Subject(message) {
  Subject(owner: self(), tag: unique_integer())
}

/// The process receiving a subject's messages: for a named subject, the
/// process registered under its name, if any.
pub fn subject_owner(subject: Subject(message)) -> Result(Pid, Nil) {
  case subject {
    Subject(owner:, ..) -> Ok(owner)
    NamedSubject(name:) -> named(name)
  }
}

/// Sends a message to a subject's owner. Nothing happens if it has exited.
///
/// Panics if `subject` is a named subject whose name is not registered.
pub fn send(subject: Subject(message), message: message) -> Nil {
  case subject {
    Subject(owner:, tag:) -> send_tagged(owner, tag, message)
    NamedSubject(name:) ->
      case send_named(name, message) {
        True -> Nil
        False -> panic as "Sending to an unregistered name"
      }
  }
}

/// Takes the first message of a subject from the mailbox, waiting for one
/// for up to `within` milliseconds.
///
/// Panics if the subject is owned by another process.
pub fn receive(
  from subject: Subject(message),
  within timeout: Int,
) -> Result(message, Nil) {
  receive_tag(own_tag(subject), timeout)
}

/// Takes the first message of a subject from the mailbox, waiting for one
/// as long as it takes.
///
/// Panics if the subject is owned by another process.
pub fn receive_forever(from subject: Subject(message)) -> message {
  receive_tag_forever(own_tag(subject))
}

/// The tag of a subject's messages: for the native code of other packages,
/// which sends them (as `gleam_rt_notify_fd` does).
///
/// Panics if the subject is owned by another process.
@internal
pub fn own_subject_tag(subject: Subject(message)) -> Int {
  own_tag(subject)
}

fn own_tag(subject: Subject(message)) -> Int {
  case subject {
    Subject(owner:, tag:) ->
      case owner == self() {
        True -> tag
        False ->
          panic as "Cannot receive with a subject owned by another process"
      }
    NamedSubject(name:) -> name_tag(name)
  }
}

/// Drops every message of the running process's mailbox.
@external(native, "../../gleam_native_ffi.c", "gleam_native_flush_messages")
pub fn flush_messages() -> Nil

/// Sends a request made with a new subject to `subject`'s owner, and waits
/// up to `timeout` milliseconds for the reply on that subject.
///
/// Panics if the owner exits or does not reply in time.
pub fn call(
  subject: Subject(message),
  waiting timeout: Int,
  sending make_request: fn(Subject(reply)) -> message,
) -> reply {
  perform_call(subject, make_request, selector_receive(_, timeout))
}

/// `call`, waiting as long as it takes.
pub fn call_forever(
  subject: Subject(message),
  sending make_request: fn(Subject(reply)) -> message,
) -> reply {
  perform_call(subject, make_request, fn(selector) {
    Ok(selector_receive_forever(selector))
  })
}

fn perform_call(
  subject: Subject(message),
  make_request: fn(Subject(reply)) -> message,
  run_selector: fn(Selector(reply)) -> Result(reply, Nil),
) -> reply {
  let reply_subject = new_subject()
  let assert Ok(callee) = subject_owner(subject)
    as "The callee subject has no owner"
  let monitor = monitor(callee)
  send(subject, make_request(reply_subject))
  let reply =
    new_selector()
    |> select(reply_subject)
    |> select_specific_monitor(monitor, fn(_) {
      panic as "The callee exited before replying"
    })
    |> run_selector
  let assert Ok(reply) = reply as "The callee did not reply in time"
  demonitor(monitor)
  reply
}

// --- Selectors --------------------------------------------------------------

/// Receives from several subjects (and monitors and trapped exits) at once,
/// mapping each one's messages to a common type, `payload`.
pub opaque type Selector(payload) {
  Selector(
    subjects: Dict(Int, fn(Message) -> payload),
    monitors: Dict(Int, fn(Down) -> payload),
    any_monitor: Option(fn(Down) -> payload),
    exits: Option(fn(ExitMessage) -> payload),
  )
}

/// A message of any type, as it is in a mailbox.
type Message

/// A selector selecting nothing.
pub fn new_selector() -> Selector(payload) {
  Selector(
    subjects: dict.new(),
    monitors: dict.new(),
    any_monitor: None,
    exits: None,
  )
}

/// Selects a subject's messages.
pub fn select(
  selector: Selector(payload),
  for subject: Subject(payload),
) -> Selector(payload) {
  select_map(selector, subject, fn(message) { message })
}

/// Selects a subject's messages, mapping them with `transform`.
pub fn select_map(
  selector: Selector(payload),
  for subject: Subject(message),
  mapping transform: fn(message) -> payload,
) -> Selector(payload) {
  let handler = fn(message: Message) { transform(coerce(message)) }
  Selector(
    ..selector,
    subjects: dict.insert(selector.subjects, subject_tag(subject), handler),
  )
}

/// Stops selecting a subject's messages.
pub fn deselect(
  selector: Selector(payload),
  for subject: Subject(message),
) -> Selector(payload) {
  Selector(
    ..selector,
    subjects: dict.delete(selector.subjects, subject_tag(subject)),
  )
}

fn subject_tag(subject: Subject(message)) -> Int {
  case subject {
    Subject(tag:, ..) -> tag
    NamedSubject(name:) -> name_tag(name)
  }
}

/// Selects the `Down` messages of every monitor.
pub fn select_monitors(
  selector: Selector(payload),
  mapping handler: fn(Down) -> payload,
) -> Selector(payload) {
  Selector(..selector, any_monitor: Some(handler))
}

/// Selects the `Down` message of one monitor.
pub fn select_specific_monitor(
  selector: Selector(payload),
  monitor: Monitor,
  mapping handler: fn(Down) -> payload,
) -> Selector(payload) {
  Selector(
    ..selector,
    monitors: dict.insert(selector.monitors, monitor_tag(monitor), handler),
  )
}

/// Stops selecting the `Down` message of one monitor.
pub fn deselect_specific_monitor(
  selector: Selector(payload),
  monitor: Monitor,
) -> Selector(payload) {
  Selector(
    ..selector,
    monitors: dict.delete(selector.monitors, monitor_tag(monitor)),
  )
}

/// Selects the `ExitMessage`s of a process trapping exits.
pub fn select_trapped_exits(
  selector: Selector(payload),
  mapping handler: fn(ExitMessage) -> payload,
) -> Selector(payload) {
  Selector(..selector, exits: Some(handler))
}

/// Maps everything a selector selects.
pub fn map_selector(
  selector: Selector(a),
  mapping transform: fn(a) -> b,
) -> Selector(b) {
  Selector(
    subjects: dict.map_values(selector.subjects, fn(_, handler) {
      fn(message) { transform(handler(message)) }
    }),
    monitors: dict.map_values(selector.monitors, fn(_, handler) {
      fn(down) { transform(handler(down)) }
    }),
    any_monitor: option.map(selector.any_monitor, fn(handler) {
      fn(down) { transform(handler(down)) }
    }),
    exits: option.map(selector.exits, fn(handler) {
      fn(exit) { transform(handler(exit)) }
    }),
  )
}

/// A selector selecting what both select: `b`'s handlers win where both
/// select the same thing.
pub fn merge_selector(
  a: Selector(payload),
  b: Selector(payload),
) -> Selector(payload) {
  Selector(
    subjects: dict.merge(a.subjects, b.subjects),
    monitors: dict.merge(a.monitors, b.monitors),
    any_monitor: option.or(b.any_monitor, a.any_monitor),
    exits: option.or(b.exits, a.exits),
  )
}

/// Takes the first message of the mailbox the selector selects, waiting for
/// one for up to `within` milliseconds.
pub fn selector_receive(
  from selector: Selector(payload),
  within timeout: Int,
) -> Result(payload, Nil) {
  case
    select_message(
      selector.subjects,
      selector.monitors,
      option.is_some(selector.any_monitor),
      option.is_some(selector.exits),
      timeout,
    )
  {
    Ok(#(kind, key, message)) -> Ok(dispatch(selector, kind, key, message))
    Error(Nil) -> Error(Nil)
  }
}

/// Takes the first message of the mailbox the selector selects, waiting for
/// one as long as it takes.
pub fn selector_receive_forever(from selector: Selector(payload)) -> payload {
  let assert Ok(payload) = selector_receive(selector, -1)
  payload
}

/// Runs the handler of a message `select_message` took: `kind` is its
/// GLEAM_MESSAGE_* kind (gleam_rt.h), `key` its subject's tag or monitor.
fn dispatch(
  selector: Selector(payload),
  kind: Int,
  key: Int,
  message: Message,
) -> payload {
  case kind {
    0 -> {
      let assert Ok(handler) = dict.get(selector.subjects, key)
      handler(message)
    }
    1 -> {
      let down: Down = coerce(message)
      case dict.get(selector.monitors, key), selector.any_monitor {
        Ok(handler), _ | Error(_), Some(handler) -> handler(down)
        Error(_), None -> panic as "unreachable: no handler for a Down"
      }
    }
    _ -> {
      let assert Some(handler) = selector.exits
      handler(coerce(message))
    }
  }
}

// --- Exits, links and monitors ------------------------------------------

/// Why a process exited.
///
/// The runtime makes these values: the constructors' order is fixed (see
/// "Processes" in `gleam_rt.h`).
pub type ExitReason {
  /// It returned, or was sent a normal exit.
  Normal
  /// It was killed.
  Killed
  /// It panicked (`reason` is the panic's message), ran out of stack
  /// ("stack overflow"), was not alive when monitored ("not alive"), or was
  /// sent an abnormal exit.
  Abnormal(reason: String)
}

/// A monitored process exited.
pub type Down {
  Down(monitor: Monitor, pid: Pid, reason: ExitReason)
}

/// A linked process exited, for a process trapping exits.
pub type ExitMessage {
  ExitMessage(pid: Pid, reason: ExitReason)
}

/// A monitor of a process.
pub type Monitor

/// Monitors a process: when it exits, the running process gets a `Down`
/// message (selected with `select_monitors` or `select_specific_monitor`),
/// right away if it is not alive.
@external(native, "../../gleam_native_ffi.c", "gleam_native_monitor")
pub fn monitor(pid: Pid) -> Monitor

/// Stops a monitor, removing its `Down` message if it came.
@external(native, "../../gleam_native_ffi.c", "gleam_native_demonitor")
pub fn demonitor(monitor: Monitor) -> Nil

/// Links the running process with another: when either exits abnormally,
/// so does the other, unless it traps exits. False if it is not alive.
@external(native, "../../gleam_native_ffi.c", "gleam_native_link")
pub fn link(pid: Pid) -> Bool

/// Removes the link between the running process and another, if any.
@external(native, "../../gleam_native_ffi.c", "gleam_native_unlink")
pub fn unlink(pid: Pid) -> Nil

/// Whether exit signals from links become `ExitMessage`s instead of ending
/// the running process (but for `kill`, which always does).
@external(native, "../../gleam_native_ffi.c", "gleam_native_trap_exits")
pub fn trap_exits(trap: Bool) -> Nil

/// Ends a process, whether it traps exits or not. Its reason is `Killed`.
@external(native, "../../gleam_native_ffi.c", "gleam_native_kill")
pub fn kill(pid: Pid) -> Nil

/// Ends the running process with `reason`, whether it traps exits or not:
/// its links and monitors are told, as when it returns (`Normal`) or
/// panics. Ending the main process with `Normal` stops the program.
@external(native, "../../gleam_native_ffi.c", "gleam_native_exit_self")
pub fn exit(reason: ExitReason) -> anything

/// Sends a normal exit signal to a process: one trapping exits gets an
/// `ExitMessage`, others ignore it.
pub fn send_exit(to pid: Pid) -> Nil {
  send_exit_signal(pid, Normal)
}

/// Sends an abnormal exit signal to a process: one trapping exits gets an
/// `ExitMessage`, others exit with `Abnormal(reason)`.
pub fn send_abnormal_exit(pid: Pid, reason: String) -> Nil {
  send_exit_signal(pid, Abnormal(reason))
}

@external(native, "../../gleam_native_ffi.c", "gleam_native_exit")
fn send_exit_signal(pid: Pid, reason: ExitReason) -> Nil

// --- Timers ------------------------------------------------------------------

/// A message waiting to be sent.
pub type Timer

/// Sends a message to a subject after `delay` milliseconds.
pub fn send_after(
  subject: Subject(message),
  delay: Int,
  message: message,
) -> Timer {
  case subject {
    Subject(owner:, tag:) -> send_tagged_after(owner, tag, delay, message)
    NamedSubject(name:) ->
      send_tagged_after(coerce(name), name_tag(name), delay, message)
  }
}

pub type Cancelled {
  /// It was sent already, or cancelled.
  TimerNotFound
  Cancelled(time_remaining: Int)
}

/// Cancels a timer, if its message was not sent yet.
pub fn cancel_timer(timer: Timer) -> Cancelled {
  case cancel(timer) {
    -1 -> TimerNotFound
    remaining -> Cancelled(remaining)
  }
}

// --- Names -------------------------------------------------------------------

/// A name a process can be registered under, so that others can send to
/// it without its `Pid`: its message type is the type of the messages of
/// its subject (`named_subject`).
pub type Name(message)

/// A new name, unique to this run of the program.
@external(native, "../../gleam_native_ffi.c", "gleam_native_new_reference")
pub fn new_name() -> Name(message)

/// The subject of a name: its messages go to the process registered under
/// the name, which receives them with this subject.
pub fn named_subject(name: Name(message)) -> Subject(message) {
  NamedSubject(name)
}

/// The name of a named subject.
pub fn subject_name(subject: Subject(message)) -> Result(Name(message), Nil) {
  case subject {
    NamedSubject(name:) -> Ok(name)
    Subject(..) -> Error(Nil)
  }
}

/// Registers a process under a name. An error if the name is taken, or
/// the process is not alive or registered under another name.
pub fn register(pid: Pid, name: Name(message)) -> Result(Nil, Nil) {
  case register_name(name, pid) {
    True -> Ok(Nil)
    False -> Error(Nil)
  }
}

/// Unregisters a name. An error if it is not registered.
pub fn unregister(name: Name(message)) -> Result(Nil, Nil) {
  case unregister_name(name) {
    True -> Ok(Nil)
    False -> Error(Nil)
  }
}

/// The process registered under a name.
@external(native, "../../gleam_native_ffi.c", "gleam_native_whereis")
pub fn named(name: Name(message)) -> Result(Pid, Nil)

// --- Externals ----------------------------------------------------------------

@external(native, "../../gleam_native_ffi.c", "gleam_native_unique_integer")
fn unique_integer() -> Int

@external(native, "../../gleam_native_ffi.c", "gleam_native_reference_id")
fn name_tag(name: Name(message)) -> Int

@external(native, "../../gleam_native_ffi.c", "gleam_native_reference_id")
fn monitor_tag(monitor: Monitor) -> Int

@external(native, "../../gleam_native_ffi.c", "gleam_native_send")
fn send_tagged(owner: Pid, tag: Int, message: message) -> Nil

@external(native, "../../gleam_native_ffi.c", "gleam_native_send_named")
fn send_named(name: Name(message), message: message) -> Bool

@external(native, "../../gleam_native_ffi.c", "gleam_native_receive")
fn receive_tag(tag: Int, timeout: Int) -> Result(message, Nil)

@external(native, "../../gleam_native_ffi.c", "gleam_native_receive_forever")
fn receive_tag_forever(tag: Int) -> message

@external(native, "../../gleam_native_ffi.c", "gleam_native_select")
fn select_message(
  subjects: Dict(Int, a),
  monitors: Dict(Int, b),
  any_monitor: Bool,
  exits: Bool,
  timeout: Int,
) -> Result(#(Int, Int, Message), Nil)

@external(native, "../../gleam_native_ffi.c", "gleam_native_send_after")
fn send_tagged_after(
  destination: Pid,
  tag: Int,
  delay: Int,
  message: message,
) -> Timer

@external(native, "../../gleam_native_ffi.c", "gleam_native_cancel_timer")
fn cancel(timer: Timer) -> Int

@external(native, "../../gleam_native_ffi.c", "gleam_native_register")
fn register_name(name: Name(message), pid: Pid) -> Bool

@external(native, "../../gleam_native_ffi.c", "gleam_native_unregister")
fn unregister_name(name: Name(message)) -> Bool

@external(native, "../../gleam_native_ffi.c", "gleam_native_coerce")
fn coerce(value: a) -> b
