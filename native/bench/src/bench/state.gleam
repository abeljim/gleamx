//// A loop threading a record state through its iterations.
import gleam/int
import gleam/io

pub type State {
  State(count: Int, total: Int, max: Int, label: String)
}

fn step(state: State, n: Int) -> State {
  case n {
    0 -> state
    _ -> {
      let total = state.total + n % 7
      step(
        State(..state, count: state.count + 1, total: total, max: int.max(state.max, total % 1000)),
        n - 1,
      )
    }
  }
}

pub fn main() {
  let state = step(State(0, 0, 0, "state"), 50_000_000)
  io.println(int.to_string(state.count + state.total + state.max))
}
