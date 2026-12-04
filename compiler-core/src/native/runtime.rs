//! The C runtime native programs are linked with.

/// The runtime's implementation, compiled with every native program.
/// It is `gleam_rt.c` followed by `gleam_rt_bits.c` (bit arrays).
pub const GLEAM_RT_C: &str = concat!(
    include_str!("runtime/gleam_rt.c"),
    "\n",
    include_str!("runtime/gleam_rt_bits.c")
);

/// The runtime's header, for the runtime and for C externals.
pub const GLEAM_RT_H: &str = include_str!("runtime/gleam_rt.h");
