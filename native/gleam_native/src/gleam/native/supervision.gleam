//// How a supervisor (`gleam/native/supervisor`) starts, restarts and stops
//// one of its children.

import gleam/native/actor.{type StartError, type Started}

/// Which exits of a child its supervisor restarts it after.
pub type Restart {
  /// Every exit.
  Permanent
  /// Abnormal exits: not `Normal` ones.
  Transient
  /// None.
  Temporary
}

/// How a child is stopped, when its supervisor stops it.
pub type ChildType {
  /// An abnormal exit signal, `Abnormal("shutdown")`, then a kill if it has
  /// not exited `shutdown_ms` milliseconds later (right away if 0).
  Worker(shutdown_ms: Int)
  /// An abnormal exit signal, `Abnormal("shutdown")`, waiting as long as it
  /// takes for it to stop its own children.
  Supervisor
}

/// A child of a supervisor.
pub type ChildSpecification(data) {
  ChildSpecification(
    /// Starts the child, linked to the running process (its supervisor),
    /// as `actor.start` does.
    start: fn() -> Result(Started(data), StartError),
    restart: Restart,
    /// Whether the child's exit can stop its supervisor: see
    /// `supervisor.auto_shutdown`.
    significant: Bool,
    child_type: ChildType,
  )
}

/// A permanent worker, given 5 seconds to stop.
pub fn worker(
  run start: fn() -> Result(Started(data), StartError),
) -> ChildSpecification(data) {
  ChildSpecification(
    start:,
    restart: Permanent,
    significant: False,
    child_type: Worker(shutdown_ms: 5000),
  )
}

/// A permanent supervisor (a `supervisor.supervised` one, say).
pub fn supervisor(
  run start: fn() -> Result(Started(data), StartError),
) -> ChildSpecification(data) {
  ChildSpecification(
    start:,
    restart: Permanent,
    significant: False,
    child_type: Supervisor,
  )
}

/// Which exits the child is restarted after.
pub fn restart(
  child: ChildSpecification(data),
  restart: Restart,
) -> ChildSpecification(data) {
  ChildSpecification(..child, restart:)
}

/// Whether the child's exit can stop its supervisor. Only a child that is
/// not `Permanent` can be significant.
pub fn significant(
  child: ChildSpecification(data),
  significant: Bool,
) -> ChildSpecification(data) {
  ChildSpecification(..child, significant:)
}

/// How long a worker is given to stop, in milliseconds, before it is
/// killed. It changes nothing for a supervisor.
pub fn timeout(
  child: ChildSpecification(data),
  milliseconds: Int,
) -> ChildSpecification(data) {
  case child.child_type {
    Worker(_) -> ChildSpecification(..child, child_type: Worker(milliseconds))
    Supervisor -> child
  }
}

/// Maps what starting the child returns.
pub fn map_data(
  child: ChildSpecification(a),
  transform: fn(a) -> b,
) -> ChildSpecification(b) {
  ChildSpecification(
    start: fn() {
      case child.start() {
        Ok(actor.Started(pid:, data:)) ->
          Ok(actor.Started(pid:, data: transform(data)))
        Error(error) -> Error(error)
      }
    },
    restart: child.restart,
    significant: child.significant,
    child_type: child.child_type,
  )
}
