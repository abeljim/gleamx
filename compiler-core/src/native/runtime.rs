//! The C runtime native programs are linked with.

/// The runtime's implementation, compiled with every native program.
/// It is `gleam_rt.c`, then `gleam_rt_int.c` (arbitrary precision `Int`s)
/// and `gleam_rt_bits.c` (bit arrays), which uses `gleam_rt_int.c`'s static
/// helpers: one translation unit.
pub const GLEAM_RT_C: &str = concat!(
    include_str!("runtime/gleam_rt.c"),
    "\n",
    include_str!("runtime/gleam_rt_int.c"),
    "\n",
    include_str!("runtime/gleam_rt_bits.c")
);

/// The runtime's header, for the runtime and for C externals.
pub const GLEAM_RT_H: &str = include_str!("runtime/gleam_rt.h");
