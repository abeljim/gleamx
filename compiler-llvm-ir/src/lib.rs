//! LLVM IR builder and bitcode writer.
//!
//! Ported from the Zig compiler's `lib/std/zig/llvm/Builder.zig`, `ir.zig` and
//! `bitcode_writer.zig` (Zig 0.17.1), https://codeberg.org/ziglang/zig, MIT
//! licensed. See `UPSTREAM.md`.

// Phase 1 of the port declares every item and stubs most function bodies with
// `todo!("port: ...")`, which leaves many items and parameters unused. Phase 2
// fills in the bodies and removes this allow.
#![allow(dead_code, unused)]

pub mod bitcode_writer;
pub mod builder;
pub mod compile;
pub mod intern;
pub mod ir;
pub mod packed;

pub use builder::Builder;
