//! Property tests over random builder call sequences
//! (`support/random_module.rs` decodes proptest's bytes into a module):
//!
//! - `print` and `to_bitcode` never panic, and give the same output twice;
//! - interning is idempotent: replaying every interning call returns the same
//!   handle and adds nothing to the intern tables;
//! - with LLVM 22 tools on `PATH`, `llvm-as` accepts the text, `llvm-dis` the
//!   bitcode, `opt -passes=verify` both, and both describe the same module
//!   (normalised as `oracle/llvm_check.sh` does). Skipped without the tools,
//!   unless `GLEAM_LLVM_IR_REQUIRE_TOOLS=1`.
//!
//! `GLEAM_LLVM_IR_PROPTEST_CASES` overrides the number of cases.

#[cfg(not(target_family = "wasm"))]
mod common;
#[path = "support/random_module.rs"]
mod random_module;

use gleam_llvm_ir::builder::{Producer, SemanticVersion};
use proptest::prelude::*;
use random_module::{Mode, generate};

const PRODUCER: Producer<'static> = Producer {
    name: b"gleam-llvm-ir-proptest",
    version: SemanticVersion {
        major: 1,
        minor: 0,
        patch: 0,
    },
};

fn cases(default: u32) -> u32 {
    std::env::var("GLEAM_LLVM_IR_PROPTEST_CASES")
        .ok()
        .and_then(|cases| cases.parse().ok())
        .unwrap_or(default)
}

fn tape() -> impl Strategy<Value = Vec<u8>> {
    proptest::collection::vec(any::<u8>(), 0..3000)
}

/// Text and bitcode bytes of `bytes`'s module, checking along the way that
/// printing and writing bitcode are repeatable.
fn outputs(bytes: &[u8], mode: Mode) -> (String, Vec<u8>) {
    let mut generated = generate(bytes, mode);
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
    let bitcode = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    (text, bitcode)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(cases(256)))]

    /// (a) `print` and `to_bitcode` never panic, on anything the generator
    /// builds (including modules that are invalid by construction).
    #[test]
    fn print_and_bitcode_never_panic(bytes in tape()) {
        outputs(&bytes, Mode::Any);
    }

    /// (b) Interning is idempotent, both right after building and after
    /// printing and writing bitcode.
    #[test]
    fn interning_is_idempotent(bytes in tape()) {
        let mut generated = generate(&bytes, Mode::Any);
        generated.check_interning().map_err(TestCaseError::fail)?;
        let mut text = String::new();
        generated.builder.print(&mut text).unwrap();
        let _ = generated.builder.to_bitcode(PRODUCER);
        generated.check_interning().map_err(TestCaseError::fail)?;
    }
}

#[cfg(not(target_family = "wasm"))]
mod llvm {
    use super::*;
    use crate::common;

    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Tools {
        llvm_as: PathBuf,
        llvm_dis: PathBuf,
        opt: PathBuf,
    }

    /// LLVM 22's `llvm-as`, `llvm-dis` and `opt`, or `None` after
    /// `common::skip`.
    fn tools() -> Option<Tools> {
        let llvm_as = common::tool(&["llvm-as", "llvm-as-22"])?;
        let llvm_dis = common::tool(&["llvm-dis", "llvm-dis-22"])?;
        let opt = common::tool(&["opt", "opt-22"])?;
        let version = Command::new(&llvm_as).arg("--version").output().ok()?;
        let version = String::from_utf8_lossy(&version.stdout).into_owned();
        if !version.contains("LLVM version 22.") {
            common::skip(&format!("llvm-as is not LLVM 22: {version}"));
            return None;
        }
        Some(Tools {
            llvm_as,
            llvm_dis,
            opt,
        })
    }

    fn run(command: &mut Command) -> Result<Vec<u8>, String> {
        let output = command
            .output()
            .map_err(|error| format!("{command:?}: {error}"))?;
        if output.status.success() {
            Ok(output.stdout)
        } else {
            Err(format!(
                "{command:?} failed:\n{}",
                String::from_utf8_lossy(&output.stderr)
            ))
        }
    }

    /// `oracle/llvm_check.sh`'s `normalise`: the module reprinted without the
    /// `; ModuleID` line. Value names are compared too: the bitcode's value
    /// symbol tables name arguments, instructions and blocks (a gleamx fix).
    fn normalise(tools: &Tools, module: &Path) -> Result<String, String> {
        let text = run(Command::new(&tools.opt)
            .args(["-S", "-passes=verify"])
            .arg(module)
            .args(["-o", "-"]))?;
        Ok(String::from_utf8_lossy(&text)
            .lines()
            .filter(|line| !line.starts_with("; ModuleID = "))
            .collect::<Vec<_>>()
            .join("\n"))
    }

    /// (c): LLVM reads both forms, verifies them, and they agree.
    fn check(tools: &Tools, dir: &Path, text: &str, bitcode: &[u8]) -> Result<(), String> {
        let ll = dir.join("module.ll");
        let bc = dir.join("module.bc");
        let from_ll = dir.join("from_ll.bc");
        std::fs::write(&ll, text).unwrap();
        std::fs::write(&bc, bitcode).unwrap();
        run(Command::new(&tools.llvm_as)
            .arg(&ll)
            .arg("-o")
            .arg(&from_ll))?;
        run(Command::new(&tools.llvm_dis)
            .arg(&bc)
            .arg("-o")
            .arg(dir.join("from_bc.ll")))?;
        for module in [&ll, &bc] {
            run(Command::new(&tools.opt)
                .args(["-passes=verify", "-disable-output"])
                .arg(module))?;
        }
        let from_text = normalise(tools, &from_ll)?;
        let from_bitcode = normalise(tools, &bc)?;
        if from_text != from_bitcode {
            let diff: Vec<String> = from_text
                .lines()
                .zip(from_bitcode.lines())
                .filter(|(a, b)| a != b)
                .take(10)
                .map(|(a, b)| format!("text:    {a}\nbitcode: {b}"))
                .collect();
            return Err(format!(
                "text and bitcode disagree after normalising:\n{}",
                diff.join("\n")
            ));
        }
        Ok(())
    }

    static CASE: AtomicUsize = AtomicUsize::new(0);

    fn llvm_accepts(tools: &Tools, bytes: &[u8]) -> Result<(), TestCaseError> {
        let (text, bitcode) = outputs(bytes, Mode::LlvmValid);
        let case = CASE.fetch_add(1, Ordering::Relaxed);
        let dir = common::TestDir::new(&format!("proptest-{case}"));
        check(tools, &dir.0, &text, &bitcode)
            .map_err(|error| TestCaseError::fail(format!("{error}\n\nmodule:\n{text}")))
    }

    /// (c) LLVM 22 accepts the module in both forms, and they agree.
    #[test]
    fn llvm_accepts_text_and_bitcode() {
        let Some(tools) = tools() else {
            return;
        };
        let config = ProptestConfig::with_cases(cases(64));
        proptest::test_runner::TestRunner::new(config)
            .run(&tape(), |bytes| llvm_accepts(&tools, &bytes))
            .unwrap();
    }
}
