//// Factory supervisors: supervisors of children started while they run,
//// all from one template given an argument (a connection's socket, say),
//// and restarted one for one.
////
//// ```gleam
//// import gleam/native/factory_supervisor as factory
//// import gleam/native/supervision
////
//// pub fn main() {
////   let assert Ok(handlers) =
////     factory.worker_child(start_handler)
////     |> factory.restart_strategy(supervision.Temporary)
////     |> factory.start
////   let assert Ok(_) = factory.start_child(handlers.data, socket)
//// }
//// ```
////
//// Like a supervisor (`gleam/native/supervisor`), it traps exits, stops its
//// children (all at once) and exits when its parent does, and allows 2
//// restarts in 5 seconds by default.

import gleam/dict.{type Dict}
import gleam/list
import gleam/native/actor.{type Next, type StartError, type Started}
import gleam/native/internal/supervising.{type Tolerance}
import gleam/native/process.{
  type ExitMessage, type ExitReason, type Name, type Pid, type Subject,
}
import gleam/native/supervision.{
  type ChildSpecification, type ChildType, type Restart,
}
import gleam/option.{type Option, None, Some}

/// How to start a factory supervisor of children started with `argument`,
/// whose starting returns `data`.
pub opaque type Builder(argument, data) {
  Builder(
    template: fn(argument) -> Result(Started(data), StartError),
    restart: Restart,
    child_type: ChildType,
    intensity: Int,
    period: Int,
    name: Option(Name(Message(argument, data))),
  )
}

/// A started factory supervisor.
pub opaque type Supervisor(argument, data) {
  Supervisor(subject: Subject(Message(argument, data)))
}

/// What a factory supervisor receives.
pub opaque type Message(argument, data) {
  StartChild(
    argument: argument,
    reply: Subject(Result(Started(data), StartError)),
  )
  Exited(ExitMessage)
}

/// Children that are permanent workers, given 5 seconds to stop: `template`
/// starts one, linked to the running process, as `actor.start` does.
pub fn worker_child(
  template: fn(argument) -> Result(Started(data), StartError),
) -> Builder(argument, data) {
  Builder(
    template:,
    restart: supervision.Permanent,
    child_type: supervision.Worker(shutdown_ms: 5000),
    intensity: 2,
    period: 5000,
    name: None,
  )
}

/// Children that are permanent supervisors.
pub fn supervisor_child(
  template: fn(argument) -> Result(Started(data), StartError),
) -> Builder(argument, data) {
  Builder(..worker_child(template), child_type: supervision.Supervisor)
}

/// Which exits the children are restarted after (with the same argument).
pub fn restart_strategy(
  builder: Builder(argument, data),
  restart: Restart,
) -> Builder(argument, data) {
  Builder(..builder, restart:)
}

/// How long worker children are given to stop, in milliseconds, before
/// they are killed.
pub fn timeout(
  builder: Builder(argument, data),
  milliseconds: Int,
) -> Builder(argument, data) {
  case builder.child_type {
    supervision.Worker(_) ->
      Builder(..builder, child_type: supervision.Worker(milliseconds))
    supervision.Supervisor -> builder
  }
}

/// Allows at most `intensity` restarts in any `period` milliseconds: one
/// more stops the supervisor.
pub fn restart_tolerance(
  builder: Builder(argument, data),
  intensity intensity: Int,
  period period: Int,
) -> Builder(argument, data) {
  Builder(..builder, intensity:, period:)
}

/// Registers the supervisor under `name` (see `get_by_name`).
pub fn named(
  builder: Builder(argument, data),
  name: Name(Message(argument, data)),
) -> Builder(argument, data) {
  Builder(..builder, name: Some(name))
}

/// The supervisor registered under `name`, across its restarts.
pub fn get_by_name(
  name: Name(Message(argument, data)),
) -> Supervisor(argument, data) {
  Supervisor(process.named_subject(name))
}

/// Starts a factory supervisor, without children, linked to the running
/// process.
pub fn start(
  builder: Builder(argument, data),
) -> Result(Started(Supervisor(argument, data)), StartError) {
  let parent = process.self()
  let actor =
    actor.new_with_initialiser(within: 1000, run: fn(subject) {
      Ok(initialise(builder, parent, subject))
    })
    |> actor.on_message(on_message)
  case builder.name {
    Some(name) -> actor.named(actor, name)
    None -> actor
  }
  |> actor.start
}

/// The supervisor as the child of another one.
pub fn supervised(
  builder: Builder(argument, data),
) -> ChildSpecification(Supervisor(argument, data)) {
  supervision.supervisor(fn() { start(builder) })
}

/// Starts a child with `argument`, waiting as long as it takes (its
/// template's start has its own timeout).
///
/// Panics if the supervisor is not running.
pub fn start_child(
  supervisor: Supervisor(argument, data),
  argument: argument,
) -> Result(Started(data), StartError) {
  process.call_forever(supervisor.subject, StartChild(argument, _))
}

// --- The supervisor's process -----------------------------------------------

type State(argument, data) {
  State(
    template: fn(argument) -> Result(Started(data), StartError),
    restart: Restart,
    child_type: ChildType,
    parent: Pid,
    children: Dict(Pid, argument),
    tolerance: Tolerance,
  )
}

fn initialise(
  builder: Builder(argument, data),
  parent: Pid,
  subject: Subject(Message(argument, data)),
) -> actor.Initialised(
  State(argument, data),
  Message(argument, data),
  Supervisor(argument, data),
) {
  process.trap_exits(True)
  let state =
    State(
      template: builder.template,
      restart: builder.restart,
      child_type: builder.child_type,
      parent:,
      children: dict.new(),
      tolerance: supervising.tolerance(
        intensity: builder.intensity,
        period: builder.period,
      ),
    )
  actor.initialised(state)
  |> actor.selecting(
    process.new_selector() |> process.select_trapped_exits(Exited),
  )
  |> actor.returning(Supervisor(subject))
}

fn on_message(
  state: State(argument, data),
  message: Message(argument, data),
) -> Next(State(argument, data), Message(argument, data)) {
  case message {
    StartChild(argument:, reply:) ->
      case state.template(argument) {
        Ok(started) -> {
          process.send(reply, Ok(started))
          let children = dict.insert(state.children, started.pid, argument)
          actor.continue(State(..state, children:))
        }
        Error(error) -> {
          process.send(reply, Error(error))
          actor.continue(state)
        }
      }
    Exited(exit) if exit.pid == state.parent -> shut_down(state, exit.reason)
    Exited(exit) ->
      case dict.get(state.children, exit.pid) {
        Ok(argument) -> {
          let state =
            State(..state, children: dict.delete(state.children, exit.pid))
          case supervising.restarts(state.restart, exit.reason) {
            True -> restart(state, argument)
            False -> actor.continue(state)
          }
        }
        // A child that did not start.
        Error(Nil) -> actor.continue(state)
      }
  }
}

/// Stops the children and exits with `reason`.
fn shut_down(state: State(argument, data), reason: ExitReason) -> anything {
  dict.keys(state.children)
  |> list.map(fn(pid) { #(pid, state.child_type) })
  |> supervising.stop
  process.exit(reason)
}

/// Starts a child again with `argument`, as many times as the restart
/// tolerance allows.
fn restart(
  state: State(argument, data),
  argument: argument,
) -> Next(State(argument, data), Message(argument, data)) {
  case supervising.add_restart(state.tolerance) {
    Error(Nil) ->
      shut_down(state, process.Abnormal(supervising.too_many_restarts))
    Ok(tolerance) -> {
      let state = State(..state, tolerance:)
      case state.template(argument) {
        Ok(started) -> {
          let children = dict.insert(state.children, started.pid, argument)
          actor.continue(State(..state, children:))
        }
        Error(_) -> restart(state, argument)
      }
    }
  }
}
