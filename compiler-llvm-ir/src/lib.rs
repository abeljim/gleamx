//! LLVM IR builder and bitcode writer.
//!
//! Ported from the Zig compiler's `lib/std/zig/llvm/Builder.zig`, `ir.zig` and
//! `bitcode_writer.zig` (Zig 0.17.1), https://codeberg.org/ziglang/zig, MIT
//! licensed. See `UPSTREAM.md`.

pub mod bitcode_writer;
pub mod builder;
pub mod compile;
pub mod intern;
pub mod ir;
pub mod packed;

pub use builder::Builder;
