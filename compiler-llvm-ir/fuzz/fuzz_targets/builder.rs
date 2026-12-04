//! Decodes arbitrary bytes into a builder call sequence (the generator shared
//! with `tests/proptest_builder.rs`), then checks that interning is idempotent
//! and that `print` and `to_bitcode` don't panic and are repeatable.
//!
//! The first byte's low bit picks the generator mode: `Mode::LlvmValid`
//! (modules LLVM 22 accepts) or `Mode::Any` (also modules that are invalid by
//! construction, such as `x86_amx` parameters and token-typed globals). Run
//! from `compiler-llvm-ir/`:
//!
//! ```sh
//! cargo +nightly fuzz run builder -- -max_total_time=60
//! ```

#![no_main]

use gleam_llvm_ir::builder::{Producer, SemanticVersion};
use libfuzzer_sys::fuzz_target;

#[path = "../../tests/support/random_module.rs"]
mod random_module;

use random_module::{Mode, generate};

const PRODUCER: Producer<'static> = Producer {
    name: b"gleam-llvm-ir-fuzz",
    version: SemanticVersion {
        major: 1,
        minor: 0,
        patch: 0,
    },
};

fuzz_target!(|data: &[u8]| {
    let mode = match data.first() {
        Some(byte) if byte & 1 == 1 => Mode::LlvmValid,
        _ => Mode::Any,
    };
    let mut generated = generate(data.get(1..).unwrap_or_default(), mode);
    if let Err(error) = generated.check_interning() {
        panic!("interning is not idempotent: {error}");
    }
    let b = &mut generated.builder;
    let mut text = String::new();
    b.print(&mut text).unwrap();
    let words = b.to_bitcode(PRODUCER);
    let mut again = String::new();
    b.print(&mut again).unwrap();
    assert!(text == again, "print is not repeatable");
    assert!(
        b.to_bitcode(PRODUCER) == words,
        "to_bitcode is not repeatable"
    );
});
