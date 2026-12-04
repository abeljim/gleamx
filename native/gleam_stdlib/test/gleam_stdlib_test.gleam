import gleeunit

pub fn main() -> Nil {
  gleeunit.main()
}

pub type Target {
  Erlang
  JavaScript
  Native
}

@target(erlang)
pub const current_target = Erlang

@target(javascript)
pub const current_target = JavaScript

@target(native)
pub const current_target = Native
