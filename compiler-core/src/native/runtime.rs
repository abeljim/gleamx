//! The C runtime native programs are linked with.

/// The runtime's implementation, compiled with every native program.
/// It is `gleam_rt.c`, then `gleam_rt_int.c` (arbitrary precision `Int`s),
/// `gleam_rt_bits.c` (bit arrays), which uses `gleam_rt_int.c`'s static
/// helpers, `gleam_rt_dict.c` (dicts, hashing and ordering), which
/// `gleam_rt.c` calls, `gleam_rt_process.c` (processes and the scheduler)
/// and `gleam_rt_io.c` (the scheduler's I/O): one translation unit.
pub const GLEAM_RT_C: &str = concat!(
    include_str!("runtime/gleam_rt.c"),
    "\n",
    include_str!("runtime/gleam_rt_int.c"),
    "\n",
    include_str!("runtime/gleam_rt_bits.c"),
    "\n",
    include_str!("runtime/gleam_rt_dict.c"),
    "\n",
    include_str!("runtime/gleam_rt_process.c"),
    "\n",
    include_str!("runtime/gleam_rt_io.c")
);

/// The runtime's header, for the runtime and for C externals.
pub const GLEAM_RT_H: &str = include_str!("runtime/gleam_rt.h");
