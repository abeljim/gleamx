//// Actors: processes that hold a state and handle the messages sent to
//// them one at a time, each message giving the next state.
////
//// ```gleam
//// import gleam/native/actor
//// import gleam/native/process.{type Subject}
////
//// pub type Message {
////   Add(Int)
////   Get(reply: Subject(Int))
//// }
////
//// pub fn main() {
////   let assert Ok(counter) =
////     actor.new(0)
////     |> actor.on_message(fn(count, message) {
////       case message {
////         Add(n) -> actor.continue(count + n)
////         Get(reply) -> {
////           process.send(reply, count)
////           actor.continue(count)
////         }
////       }
////     })
////     |> actor.start
////   process.send(counter.data, Add(2))
////   echo process.call(counter.data, waiting: 100, sending: Get)
//// }
//// ```
////
//// `start` waits for the actor to be initialised, so that a supervisor (see
//// `gleam/native/supervisor`) starts its children one after the other.

import gleam/native/process.{
  type ExitReason, type Name, type Pid, type Selector, type Subject,
}
import gleam/option.{type Option, None, Some}

// --- Handling messages -------------------------------------------------------

/// What an actor does after handling a message.
pub opaque type Next(state, message) {
  Continue(state: state, selector: Option(Selector(message)))
  Stop(reason: ExitReason)
}

/// Handles the next message with this state.
pub fn continue(state: state) -> Next(state, message) {
  Continue(state:, selector: None)
}

/// Stops the actor, normally.
pub fn stop() -> Next(state, message) {
  Stop(process.Normal)
}

/// Stops the actor abnormally, with reason `Abnormal(reason)`: its links
/// exit too (unless they trap exits), and a supervisor restarts it.
pub fn stop_abnormal(reason: String) -> Next(state, message) {
  Stop(process.Abnormal(reason))
}

/// Receives the next messages with `selector` as well as with the actor's
/// subject, in place of the selector given before (if any).
pub fn with_selector(
  next: Next(state, message),
  selector: Selector(message),
) -> Next(state, message) {
  case next {
    Continue(state:, ..) -> Continue(state:, selector: Some(selector))
    Stop(..) -> next
  }
}

// --- Building and starting ---------------------------------------------------

/// How to start an actor whose state is `state`, receiving `message`s,
/// and what `start` returns of it: `data`.
pub opaque type Builder(state, message, data) {
  Builder(
    initialise: fn(Subject(message)) ->
      Result(Initialised(state, message, data), String),
    timeout: Int,
    on_message: fn(state, message) -> Next(state, message),
    name: Option(Name(message)),
  )
}

/// An actor starting with `state`. `start` returns its subject.
pub fn new(state: state) -> Builder(state, message, Subject(message)) {
  Builder(
    initialise: fn(subject) { Ok(initialised(state) |> returning(subject)) },
    timeout: 1000,
    on_message: fn(state, _) { continue(state) },
    name: None,
  )
}

/// An actor initialised by `initialise`, run in its process when it starts:
/// it is given the actor's subject, and returns the initial state (and
/// what `start` returns) or an error. `start` waits for it for up to
/// `timeout` milliseconds (as long as it takes if negative).
pub fn new_with_initialiser(
  within timeout: Int,
  run initialise: fn(Subject(message)) ->
    Result(Initialised(state, message, data), String),
) -> Builder(state, message, data) {
  Builder(
    initialise:,
    timeout:,
    on_message: fn(state, _) { continue(state) },
    name: None,
  )
}

/// What an initialiser made: the actor's state, a selector to receive
/// with (besides its subject), and what `start` returns.
pub opaque type Initialised(state, message, data) {
  Initialised(state: state, selector: Option(Selector(message)), data: data)
}

/// The initial state, `start` returning `Nil`.
pub fn initialised(state: state) -> Initialised(state, message, Nil) {
  Initialised(state:, selector: None, data: Nil)
}

/// Receives messages with `selector` as well as with the actor's subject.
pub fn selecting(
  initialised: Initialised(state, message, data),
  selector: Selector(message),
) -> Initialised(state, message, data) {
  Initialised(..initialised, selector: Some(selector))
}

/// What `start` returns.
pub fn returning(
  initialised: Initialised(state, message, old),
  data: data,
) -> Initialised(state, message, data) {
  Initialised(state: initialised.state, selector: initialised.selector, data:)
}

/// Handles messages with `handler`. Without one, an actor ignores them.
pub fn on_message(
  builder: Builder(state, message, data),
  handler: fn(state, message) -> Next(state, message),
) -> Builder(state, message, data) {
  Builder(..builder, on_message: handler)
}

/// Registers the actor under `name` when it starts: its subject is then
/// `process.named_subject(name)`, which works across restarts.
pub fn named(
  builder: Builder(state, message, data),
  name: Name(message),
) -> Builder(state, message, data) {
  Builder(..builder, name: Some(name))
}

/// A started actor: its process and what its initialiser returned.
pub type Started(data) {
  Started(pid: Pid, data: data)
}

/// Why an actor did not start.
pub type StartError {
  /// Its initialiser took longer than allowed: it was killed.
  InitTimeout
  /// Its initialiser returned an error (or its name was taken).
  InitFailed(String)
  /// It exited while being initialised. The process starting it only sees
  /// this when it traps exits: otherwise their link ends it too.
  InitExited(ExitReason)
}

/// Starts an actor, linked to the running process, and waits for it to be
/// initialised.
pub fn start(
  builder: Builder(state, message, data),
) -> Result(Started(data), StartError) {
  let parent = process.self()
  let acknowledge = process.new_subject()
  let pid = process.spawn(fn() { run(builder, parent, acknowledge) })
  let monitor = process.monitor(pid)
  let result =
    process.new_selector()
    |> process.select_map(acknowledge, Acknowledged)
    |> process.select_specific_monitor(monitor, fn(down) { Exited(down.reason) })
    |> process.selector_receive(builder.timeout)
  process.demonitor(monitor)
  case result {
    Ok(Acknowledged(Ok(data))) -> Ok(Started(pid:, data:))
    Ok(Acknowledged(Error(reason))) -> Error(InitFailed(reason))
    Ok(Exited(reason)) -> Error(InitExited(reason))
    Error(Nil) -> {
      process.unlink(pid)
      process.kill(pid)
      // It may have acknowledged just in time.
      let _ = process.receive(acknowledge, 0)
      Error(InitTimeout)
    }
  }
}

type Initialisation(data) {
  Acknowledged(Result(data, String))
  Exited(ExitReason)
}

/// The actor's process: initialises it, tells `parent`, and handles
/// messages.
fn run(
  builder: Builder(state, message, data),
  parent: Pid,
  acknowledge: Subject(Result(data, String)),
) -> Nil {
  let subject = case builder.name {
    Some(name) -> register(name, parent, acknowledge)
    None -> process.new_subject()
  }
  case builder.initialise(subject) {
    Ok(Initialised(state:, selector:, data:)) -> {
      let own = process.new_selector() |> process.select(subject)
      process.send(acknowledge, Ok(data))
      loop(state, own, with_own(selector, own), builder.on_message)
    }
    Error(reason) -> fail(parent, acknowledge, reason)
  }
}

fn register(
  name: Name(message),
  parent: Pid,
  acknowledge: Subject(Result(data, String)),
) -> Subject(message) {
  case process.register(process.self(), name) {
    Ok(Nil) -> process.named_subject(name)
    Error(Nil) -> fail(parent, acknowledge, "name already registered")
  }
}

/// Tells `parent` initialising failed, and exits with `Abnormal(reason)`,
/// unlinked from `parent` so that it does not exit too.
fn fail(
  parent: Pid,
  acknowledge: Subject(Result(data, String)),
  reason: String,
) -> anything {
  process.unlink(parent)
  process.send(acknowledge, Error(reason))
  process.exit(process.Abnormal(reason))
}

fn with_own(
  selector: Option(Selector(message)),
  own: Selector(message),
) -> Selector(message) {
  case selector {
    Some(selector) -> process.merge_selector(selector, own)
    None -> own
  }
}

fn loop(
  state: state,
  own: Selector(message),
  selector: Selector(message),
  on_message: fn(state, message) -> Next(state, message),
) -> Nil {
  let message = process.selector_receive_forever(selector)
  case on_message(state, message) {
    Continue(state:, selector: None) -> loop(state, own, selector, on_message)
    Continue(state:, selector: Some(new)) ->
      loop(state, own, process.merge_selector(new, own), on_message)
    Stop(process.Normal) -> Nil
    Stop(reason) -> process.exit(reason)
  }
}
