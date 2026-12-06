//// Supervisors: processes that start children, in order, and restart them
//// when they exit, as their restart strategy says.
////
//// ```gleam
//// import gleam/native/supervisor
//// import gleam/native/supervision
////
//// pub fn main() {
////   let assert Ok(_) =
////     supervisor.new(supervisor.OneForOne)
////     |> supervisor.add(supervision.worker(start_database))
////     |> supervisor.add(supervision.worker(start_web_server))
////     |> supervisor.start
//// }
//// ```
////
//// A child that restarts gets a new `Pid`: others find it by its name
//// (`actor.named`, `process.named_subject`) rather than keeping it.
////
//// A supervisor traps exits. When its parent (the process that started
//// it) exits, it stops its children, in reverse order, and exits with the
//// same reason. When too many restarts happen (more than 2 in 5 seconds,
//// by default), it stops its children and exits with
//// `Abnormal("too many restarts")`, for its own supervisor to restart it.

import gleam/list
import gleam/native/actor.{type Next, type StartError, type Started}
import gleam/native/internal/supervising.{type Tolerance}
import gleam/native/process.{type ExitMessage, type ExitReason, type Pid}
import gleam/native/supervision.{type ChildSpecification, Temporary}

/// Which children a supervisor restarts when one exits and must restart.
pub type Strategy {
  /// That child.
  OneForOne
  /// Every child: the others are stopped first, in reverse order, and all
  /// started again in order. Temporary ones are not started again.
  OneForAll
  /// That child and the ones added after it, stopped and started again
  /// the same way.
  RestForOne
}

/// When the exits of significant children (`supervision.significant`) that
/// are not restarted stop their supervisor, normally.
pub type AutoShutdown {
  Never
  /// When one of them exits.
  AnySignificant
  /// When none of them remain.
  AllSignificant
}

/// How to start a supervisor.
pub opaque type Builder {
  Builder(
    strategy: Strategy,
    intensity: Int,
    period: Int,
    auto_shutdown: AutoShutdown,
    /// In reverse order.
    children: List(ChildSpecification(Nil)),
  )
}

/// A started supervisor.
pub type Supervisor {
  Supervisor(pid: Pid)
}

/// A supervisor without children, allowing 2 restarts in 5 seconds.
pub fn new(strategy: Strategy) -> Builder {
  Builder(
    strategy:,
    intensity: 2,
    period: 5000,
    auto_shutdown: Never,
    children: [],
  )
}

/// Allows at most `intensity` restarts in any `period` milliseconds: one
/// more stops the supervisor.
pub fn restart_tolerance(
  builder: Builder,
  intensity intensity: Int,
  period period: Int,
) -> Builder {
  Builder(..builder, intensity:, period:)
}

/// When significant children's exits stop the supervisor (`Never`, by
/// default).
pub fn auto_shutdown(builder: Builder, auto_shutdown: AutoShutdown) -> Builder {
  Builder(..builder, auto_shutdown:)
}

/// Adds a child, started after the ones added before.
pub fn add(builder: Builder, child: ChildSpecification(data)) -> Builder {
  let child = supervision.map_data(child, fn(_) { Nil })
  Builder(..builder, children: [child, ..builder.children])
}

/// Starts a supervisor, linked to the running process, and its children.
/// If a child does not start, the ones started already are stopped and
/// this is an `InitFailed`.
pub fn start(builder: Builder) -> Result(Started(Supervisor), StartError) {
  let parent = process.self()
  actor.new_with_initialiser(within: -1, run: fn(_) {
    initialise(builder, parent)
  })
  |> actor.on_message(on_exit)
  |> actor.start
}

/// The supervisor as the child of another one.
pub fn supervised(builder: Builder) -> ChildSpecification(Supervisor) {
  supervision.supervisor(fn() { start(builder) })
}

// --- The supervisor's process -----------------------------------------------

type Child {
  Child(specification: ChildSpecification(Nil), pid: Pid)
}

type State {
  State(
    strategy: Strategy,
    auto_shutdown: AutoShutdown,
    parent: Pid,
    /// In the order they started.
    children: List(Child),
    tolerance: Tolerance,
  )
}

fn initialise(
  builder: Builder,
  parent: Pid,
) -> Result(actor.Initialised(State, ExitMessage, Supervisor), String) {
  process.trap_exits(True)
  case start_children(list.reverse(builder.children), []) {
    Ok(children) -> {
      let state =
        State(
          strategy: builder.strategy,
          auto_shutdown: builder.auto_shutdown,
          parent:,
          children:,
          tolerance: supervising.tolerance(
            intensity: builder.intensity,
            period: builder.period,
          ),
        )
      let exits =
        process.new_selector()
        |> process.select_trapped_exits(fn(exit) { exit })
      actor.initialised(state)
      |> actor.selecting(exits)
      |> actor.returning(Supervisor(process.self()))
      |> Ok
    }
    Error(reason) -> Error(reason)
  }
}

/// Starts children in order, after `started` (in reverse order): if one
/// does not start, stops the others.
fn start_children(
  specifications: List(ChildSpecification(Nil)),
  started: List(Child),
) -> Result(List(Child), String) {
  case specifications {
    [] -> Ok(list.reverse(started))
    [specification, ..rest] ->
      case specification.start() {
        Ok(actor.Started(pid:, ..)) ->
          start_children(rest, [Child(specification:, pid:), ..started])
        Error(error) -> {
          stop_in_order(started)
          Error(supervising.describe(error))
        }
      }
  }
}

/// Stops children one after the other, in the order given.
fn stop_in_order(children: List(Child)) -> Nil {
  list.each(children, fn(child) {
    supervising.stop([#(child.pid, child.specification.child_type)])
  })
}

fn on_exit(state: State, exit: ExitMessage) -> Next(State, ExitMessage) {
  case exit.pid == state.parent {
    True -> shut_down(state.children, exit.reason)
    False ->
      case list.find(state.children, fn(child) { child.pid == exit.pid }) {
        Ok(child) -> child_exited(state, child, exit.reason)
        // A child it stopped, or one that did not start.
        Error(Nil) -> actor.continue(state)
      }
  }
}

/// Stops the children, in reverse order, and exits with `reason`.
fn shut_down(children: List(Child), reason: ExitReason) -> anything {
  stop_in_order(list.reverse(children))
  process.exit(reason)
}

fn child_exited(
  state: State,
  child: Child,
  reason: ExitReason,
) -> Next(State, ExitMessage) {
  let #(before, after) =
    list.split_while(state.children, fn(other) { other.pid != child.pid })
  let after = list.drop(after, 1)
  case supervising.restarts(child.specification.restart, reason) {
    True ->
      case supervising.add_restart(state.tolerance) {
        Ok(tolerance) ->
          restart(State(..state, tolerance:), child, before, after)
        Error(Nil) ->
          shut_down(
            list.append(before, after),
            process.Abnormal(supervising.too_many_restarts),
          )
      }
    False -> {
      let children = list.append(before, after)
      let state = State(..state, children:)
      let significant = fn(child: Child) { child.specification.significant }
      case significant(child), state.auto_shutdown {
        True, AnySignificant -> shut_down(children, process.Normal)
        True, AllSignificant ->
          case list.any(children, significant) {
            True -> actor.continue(state)
            False -> shut_down(children, process.Normal)
          }
        _, _ -> actor.continue(state)
      }
    }
  }
}

/// Restarts `child`, which exited, and the ones the strategy says (stopping
/// them first): `before` and `after` are the children before and after it.
fn restart(
  state: State,
  child: Child,
  before: List(Child),
  after: List(Child),
) -> Next(State, ExitMessage) {
  let restarted = fn(children: List(Child)) {
    stop_in_order(list.reverse(children))
    children
    |> list.filter(fn(child) { child.specification.restart != Temporary })
    |> list.map(fn(child) { child.specification })
  }
  case state.strategy {
    OneForOne ->
      start_again(state, list.reverse(before), [child.specification], after)
    RestForOne -> {
      let after = restarted(after)
      start_again(
        state,
        list.reverse(before),
        [child.specification, ..after],
        [],
      )
    }
    OneForAll -> {
      let after = restarted(after)
      let before = restarted(before)
      start_again(
        state,
        [],
        list.flatten([before, [child.specification], after]),
        [],
      )
    }
  }
}

/// Starts `specifications` again in order, between `started` (running, in
/// reverse order) and `after` (running). A child that does not start counts
/// as another restart, and is tried again.
fn start_again(
  state: State,
  started: List(Child),
  specifications: List(ChildSpecification(Nil)),
  after: List(Child),
) -> Next(State, ExitMessage) {
  case specifications {
    [] ->
      actor.continue(
        State(..state, children: list.reverse(started) |> list.append(after)),
      )
    [specification, ..rest] ->
      case specification.start() {
        Ok(actor.Started(pid:, ..)) ->
          start_again(
            state,
            [Child(specification:, pid:), ..started],
            rest,
            after,
          )
        Error(_) ->
          case supervising.add_restart(state.tolerance) {
            Ok(tolerance) ->
              start_again(
                State(..state, tolerance:),
                started,
                specifications,
                after,
              )
            Error(Nil) ->
              shut_down(
                list.reverse(started) |> list.append(after),
                process.Abnormal(supervising.too_many_restarts),
              )
          }
      }
  }
}
