//! Bitcode output: `Producer` and `toBitcode` (Builder.zig 14602-16674).
//!
//! Ported from the Zig compiler's `lib/std/zig/llvm/Builder.zig` (Zig 0.17.1),
//! https://codeberg.org/ziglang/zig, MIT licensed. See `UPSTREAM.md`.

use super::*;

/// `Producer`: the IDENTIFICATION block's producer name and version.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Producer<'a> {
    pub name: &'a [u8],
    /// `std.SemanticVersion`; `toBitcode` reads only the numeric part.
    pub version: SemanticVersion,
}

impl Builder {
    /// `toBitcode`: serializes the module as LLVM bitcode, returned as
    /// little-endian 32-bit words. Upstream's `allocator` parameter is dropped
    /// and `bitcode_writer.Error` (only OutOfMemory) cannot occur.
    ///
    /// Upstream writes through `bitcode` directly while a block is open; in
    /// Rust that is `block.bitcode`, since the block writer borrows the
    /// `BitcodeWriter`.
    pub fn to_bitcode(&mut self, producer: Producer<'_>) -> Vec<u32> {
        todo!("port: Builder.zig:14607 toBitcode")
    }
}
