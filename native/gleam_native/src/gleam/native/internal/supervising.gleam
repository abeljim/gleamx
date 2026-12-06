//// What `gleam/native/supervisor` and `gleam/native/factory_supervisor`
//// share: stopping children, deciding on restarts, and counting them.

import gleam/int
import gleam/list
import gleam/native/actor.{type StartError}
import gleam/native/process.{type ExitReason, type Pid}
import gleam/native/supervision.{
  type ChildType, type Restart, Permanent, Supervisor, Temporary, Transient,
  Worker,
}
import gleam/string

/// Stops children all at once (each as its type says) and waits for them
/// to exit. They are unlinked first, so that their exits are not trapped.
pub fn stop(children: List(#(Pid, ChildType))) -> Nil {
  let monitored =
    list.map(children, fn(child) {
      let #(pid, child_type) = child
      let monitor = process.monitor(pid)
      process.unlink(pid)
      case child_type {
        Worker(shutdown_ms: 0) -> process.kill(pid)
        _ -> process.send_abnormal_exit(pid, "shutdown")
      }
      #(pid, child_type, monitor)
    })
  let start = monotonic_time()
  list.each(monitored, fn(child) {
    let #(pid, child_type, monitor) = child
    let timeout = case child_type {
      Worker(shutdown_ms:) -> int.max(0, start + shutdown_ms - monotonic_time())
      Supervisor -> -1
    }
    case wait_down(monitor, timeout) {
      Ok(Nil) -> Nil
      Error(Nil) -> {
        process.kill(pid)
        let assert Ok(Nil) = wait_down(monitor, -1)
        Nil
      }
    }
  })
}

fn wait_down(monitor: process.Monitor, timeout: Int) -> Result(Nil, Nil) {
  process.new_selector()
  |> process.select_specific_monitor(monitor, fn(_) { Nil })
  |> process.selector_receive(timeout)
}

/// Whether a child exiting with `reason` is restarted.
pub fn restarts(restart: Restart, reason: ExitReason) -> Bool {
  case restart, reason {
    Permanent, _ -> True
    Transient, process.Normal -> False
    Transient, _ -> True
    Temporary, _ -> False
  }
}

/// The restarts of a supervisor's children: at most `intensity` of them
/// in any `period` milliseconds.
pub opaque type Tolerance {
  Tolerance(intensity: Int, period: Int, times: List(Int))
}

pub fn tolerance(intensity intensity: Int, period period: Int) -> Tolerance {
  Tolerance(intensity:, period:, times: [])
}

/// Counts a restart: an error if there are too many.
pub fn add_restart(tolerance: Tolerance) -> Result(Tolerance, Nil) {
  let now = monotonic_time()
  let times =
    [now, ..tolerance.times]
    |> list.take_while(fn(time) { now - time < tolerance.period })
  case list.length(times) > tolerance.intensity {
    True -> Error(Nil)
    False -> Ok(Tolerance(..tolerance, times:))
  }
}

/// The exit reason of a supervisor with too many restarts.
pub const too_many_restarts = "too many restarts"

/// Why a child did not start, for an `actor.InitFailed`.
pub fn describe(error: StartError) -> String {
  "a child did not start: "
  <> case error {
    actor.InitTimeout -> "timeout"
    actor.InitFailed(reason) -> reason
    actor.InitExited(reason) -> "exited: " <> string.inspect(reason)
  }
}

@external(native, "../../../gleam_native_ffi.c", "gleam_native_monotonic_time")
fn monotonic_time() -> Int
