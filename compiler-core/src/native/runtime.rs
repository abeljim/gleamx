//! The C runtime native programs are linked with.

/// The runtime's implementation, compiled with every native program.
pub const GLEAM_RT_C: &str = include_str!("runtime/gleam_rt.c");

/// The runtime's header, for the runtime and for C externals.
pub const GLEAM_RT_H: &str = include_str!("runtime/gleam_rt.h");
