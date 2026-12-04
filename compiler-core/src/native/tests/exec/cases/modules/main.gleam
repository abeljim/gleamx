//// Modules: opaque types, private functions with the same names in
//// different modules, a nested module, aliases and unqualified imports.

import alpha
import beta
import exec_io.{int, println}
import nested/deep/stack.{type Stack, push} as st

pub fn main() -> Nil {
  // Each module's private `helper` is its own.
  println(alpha.run(1) <> " " <> beta.run(1))
  println(alpha.closure()(2) <> " " <> beta.closure()(2))
  println(alpha.name <> " " <> beta.name)

  // An opaque type, only built and read through its module.
  let s: Stack(Int) = st.new()
  let s = s |> push(1) |> push(2) |> st.push(3)
  println(int(st.size(s)) <> " " <> exec_io.ints(st.to_list(s)))
  let assert Ok(#(top, rest)) = st.pop(s)
  println(int(top) <> " " <> int(st.size(rest)))
  let assert Error(Nil) = st.pop(st.new())
  println(st.describe(rest))
  let strings = st.new() |> push("a") |> push("b")
  println(exec_io.list(st.to_list(strings), fn(x) { x }))
  println(int(st.default_size))
}
