//// Unique arguments: loops passing themselves a new state run in a variant
//// whose resets do not check the state is unique; states that are shared
//// are left intact.
import exec_io

pub type State {
  State(count: Int, total: Int, label: String)
}

fn step(state: State, n: Int) -> State {
  case n {
    0 -> state
    _ ->
      step(State(..state, count: state.count + 1, total: state.total + n), n - 1)
  }
}

fn fib(state: #(Int, Int), n: Int) -> #(Int, Int) {
  case n {
    0 -> state
    _ -> {
      let #(a, b) = state
      fib(#(b, a + b), n - 1)
    }
  }
}

fn reverse(list: List(a), acc: List(a)) -> List(a) {
  case list {
    [] -> acc
    [first, ..rest] -> reverse(rest, [first, ..acc])
  }
}

fn squares(n: Int, acc: List(Int)) -> List(Int) {
  case n {
    0 -> reverse(acc, [])
    _ -> squares(n - 1, [n * n, ..acc])
  }
}

/// The state is rebuilt in a branch, then passed on after the `case`.
fn walk(state: State, n: Int) -> State {
  case n {
    0 -> state
    _ -> {
      let next = case n % 2 {
        0 -> State(..state, count: state.count + 1)
        _ -> State(..state, total: state.total + n)
      }
      walk(next, n - 1)
    }
  }
}

fn show(state: State) -> String {
  state.label
  <> " "
  <> exec_io.int(state.count)
  <> " "
  <> exec_io.int(state.total)
}

pub fn main() {
  exec_io.println(show(step(State(0, 0, "fresh"), 100)))
  // Shared: the first iteration must copy it.
  let shared = State(0, 0, "shared")
  exec_io.println(show(step(shared, 10)))
  exec_io.println(show(shared))
  let #(a, b) = fib(#(0, 1), 80)
  exec_io.println(exec_io.int(a) <> " " <> exec_io.int(b))
  exec_io.println(exec_io.ints(squares(6, [])))
  let list = [1, 2, 3]
  exec_io.println(exec_io.ints(reverse(list, [])))
  exec_io.println(exec_io.ints(list))
  exec_io.println(show(walk(State(0, 0, "walk"), 9)))
  exec_io.println(show(walk(shared, 4)))
}
