//! `compile::driver`: modules built with `Builder`, compiled by an external
//! clang or llc. Tests skip (or fail, with `GLEAM_LLVM_IR_REQUIRE_TOOLS=1`)
//! when the tool is missing or older than LLVM 22. Not built for wasm, which
//! has no processes (`driver.rs` unit-tests `DriverError::Unsupported`).
#![cfg(not(target_family = "wasm"))]

mod common;

use std::ffi::OsString;

use common::*;
use gleam_llvm_ir::compile::driver::{
    Driver, DriverError, DriverOptions, Input, OutputKind, ToolKind,
};
use gleam_llvm_ir::compile::{CodeModel, OptLevel, RelocModel};

/// A driver for `tool`, or `None` after [`skip`] when it is unavailable.
fn driver(options: DriverOptions) -> Option<Driver> {
    let tool = options.tool;
    match Driver::new(options) {
        Ok(driver) => Some(driver),
        Err(
            error @ (DriverError::NotFound { .. }
            | DriverError::TooOld { .. }
            | DriverError::UnknownVersion { .. }),
        ) => {
            skip(&format!("no usable {tool}: {error}"));
            None
        }
        Err(error) => panic!("{error}"),
    }
}

fn clang() -> Option<Driver> {
    driver(DriverOptions::default())
}

fn llc() -> Option<Driver> {
    driver(DriverOptions {
        tool: ToolKind::Llc,
        ..DriverOptions::default()
    })
}

#[test]
fn clang_executable_runs() {
    let Some(driver) = clang() else { return };
    assert!(driver.tool().version().major >= 22);
    let dir = TestDir::new("driver-clang-exe");
    let exe = dir.path("hello");
    let mut b = hello_module();
    let bitcode = bitcode(&mut b);
    let compiled = driver
        .compile(Input::Bitcode(&bitcode), OutputKind::Executable, &exe)
        .unwrap();
    assert_eq!(compiled.path, exe);
    assert_eq!(run(&exe), (HELLO_EXIT, format!("{HELLO}\n")));
}

#[test]
fn clang_executable_from_words_and_text() {
    let Some(driver) = clang() else { return };
    let dir = TestDir::new("driver-clang-inputs");

    let mut b = hello_module();
    let words = b.to_bitcode(gleam_llvm_ir::builder::Producer {
        name: b"words",
        version: gleam_llvm_ir::builder::SemanticVersion {
            major: 0,
            minor: 0,
            patch: 1,
        },
    });
    let exe = dir.path("from-words");
    driver
        .compile(Input::BitcodeWords(&words), OutputKind::Executable, &exe)
        .unwrap();
    assert_eq!(run(&exe), (HELLO_EXIT, format!("{HELLO}\n")));

    let mut b = hello_module();
    let ir = text(&mut b);
    let exe = dir.path("from-text");
    driver
        .compile(Input::Ir(&ir), OutputKind::Executable, &exe)
        .unwrap();
    assert_eq!(run(&exe), (HELLO_EXIT, format!("{HELLO}\n")));

    let file = dir.path("hello.bc");
    std::fs::write(&file, bitcode(&mut hello_module())).unwrap();
    let exe = dir.path("from-file");
    driver
        .compile(Input::File(&file), OutputKind::Executable, &exe)
        .unwrap();
    assert_eq!(run(&exe), (HELLO_EXIT, format!("{HELLO}\n")));
}

#[test]
fn clang_object_and_assembly() {
    let Some(driver) = clang() else { return };
    let dir = TestDir::new("driver-clang-obj");
    let bitcode = bitcode(&mut hello_module());

    let object = dir.path("hello.o");
    driver
        .compile(Input::Bitcode(&bitcode), OutputKind::Object, &object)
        .unwrap();
    let bytes = std::fs::read(&object).unwrap();
    assert!(contains(&bytes, "main") && contains(&bytes, "puts"));
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        assert_eq!(elf_machine(&bytes), Some(EM_X86_64));
    }

    let assembly = dir.path("hello.s");
    driver
        .compile(Input::Bitcode(&bitcode), OutputKind::Assembly, &assembly)
        .unwrap();
    let assembly = std::fs::read_to_string(&assembly).unwrap();
    assert!(assembly.contains("main:"), "{assembly}");
    assert!(assembly.contains("puts"), "{assembly}");
    assert!(assembly.contains(HELLO), "{assembly}");

    // The object links and runs.
    let exe = dir.path("hello");
    let cc = std::process::Command::new(driver.tool().path())
        .arg(&object)
        .arg("-o")
        .arg(&exe)
        .status()
        .unwrap();
    assert!(cc.success());
    assert_eq!(run(&exe), (HELLO_EXIT, format!("{HELLO}\n")));
}

#[test]
fn clang_shared_library() {
    if !host_runs_executables() {
        return skip("shared library loading is only tested on Linux and macOS");
    }
    let Some(driver) = clang() else { return };
    let dir = TestDir::new("driver-clang-shared");
    let library = dir.path(if cfg!(target_os = "macos") {
        "libanswer.dylib"
    } else {
        "libanswer.so"
    });
    let bitcode = bitcode(&mut answer_module(33));
    driver
        .compile(
            Input::Bitcode(&bitcode),
            OutputKind::SharedLibrary,
            &library,
        )
        .unwrap();

    // An executable linked against the library through `link_args`.
    let driver = Driver::new(DriverOptions {
        link_args: vec![
            library.clone().into(),
            format!("-Wl,-rpath,{}", dir.0.display()).into(),
        ],
        ..DriverOptions::default()
    })
    .unwrap();
    let exe = dir.path("main");
    let bitcode = common::bitcode(&mut main_calling_answer());
    driver
        .compile(Input::Bitcode(&bitcode), OutputKind::Executable, &exe)
        .unwrap();
    assert_eq!(run(&exe), (33, String::new()));
}

#[test]
fn clang_every_opt_level() {
    let Some(_) = clang() else { return };
    let dir = TestDir::new("driver-clang-opt");
    let bitcode = bitcode(&mut hello_module());
    for &opt_level in OptLevel::ALL {
        let driver = Driver::new(DriverOptions {
            opt_level,
            ..DriverOptions::default()
        })
        .unwrap();
        let exe = dir.path(&format!("hello-{opt_level}"));
        let compiled = driver
            .compile(Input::Bitcode(&bitcode), OutputKind::Executable, &exe)
            .unwrap();
        assert!(
            compiled.commands[0].contains(&format!(" -{opt_level} ")),
            "{:?}",
            compiled.commands
        );
        assert_eq!(run(&exe), (HELLO_EXIT, format!("{HELLO}\n")));
    }
}

#[test]
fn clang_target_options() {
    let Some(_) = clang() else { return };
    let dir = TestDir::new("driver-clang-target");
    let bitcode = bitcode(&mut hello_module());

    let driver = Driver::new(DriverOptions {
        triple: Some("aarch64-unknown-linux-gnu".into()),
        cpu: Some("cortex-a72".into()),
        features: Some("+crc,-sve".into()),
        opt_level: OptLevel::O1,
        reloc_model: RelocModel::Pic,
        code_model: CodeModel::Small,
        extra_args: vec![OsString::from("-fno-asynchronous-unwind-tables")],
        ..DriverOptions::default()
    })
    .unwrap();
    let object = dir.path("hello-aarch64.o");
    let compiled = driver
        .compile(Input::Bitcode(&bitcode), OutputKind::Object, &object)
        .unwrap();
    let command = &compiled.commands[0];
    for flag in [
        "--target=aarch64-unknown-linux-gnu",
        "-target-cpu -Xclang cortex-a72",
        "-target-feature -Xclang +crc",
        "-target-feature -Xclang -sve",
        "-fPIC",
        "-mcmodel=small",
        "-fno-asynchronous-unwind-tables",
    ] {
        assert!(command.contains(flag), "{flag} missing from {command}");
    }
    assert_eq!(
        elf_machine(&std::fs::read(&object).unwrap()),
        Some(EM_AARCH64)
    );

    let assembly = dir.path("hello-riscv.s");
    let driver = Driver::new(DriverOptions {
        triple: Some("riscv64-unknown-linux-gnu".into()),
        features: Some("+m,+a,+c".into()),
        ..DriverOptions::default()
    })
    .unwrap();
    driver
        .compile(Input::Bitcode(&bitcode), OutputKind::Assembly, &assembly)
        .unwrap();
    let assembly = std::fs::read_to_string(&assembly).unwrap();
    assert!(
        assembly.contains("call\tputs") || assembly.contains("puts"),
        "{assembly}"
    );
}

#[test]
fn llc_object_assembly_and_executable() {
    let Some(driver) = llc() else { return };
    assert!(driver.tool().version().major >= 22);
    let dir = TestDir::new("driver-llc");
    let mut b = hello_module();
    let bitcode = bitcode(&mut b);

    let object = dir.path("hello.o");
    let compiled = driver
        .compile(Input::Bitcode(&bitcode), OutputKind::Object, &object)
        .unwrap();
    assert!(compiled.commands[0].contains("-filetype=obj"));
    assert!(contains(&std::fs::read(&object).unwrap(), "puts"));

    let assembly = dir.path("hello.s");
    driver
        .compile(Input::Ir(&text(&mut b)), OutputKind::Assembly, &assembly)
        .unwrap();
    assert!(
        std::fs::read_to_string(&assembly)
            .unwrap()
            .contains("main:")
    );

    if tool(&["cc"]).is_none() {
        return;
    }
    let exe = dir.path("hello");
    let compiled = driver
        .compile(Input::Bitcode(&bitcode), OutputKind::Executable, &exe)
        .unwrap();
    assert_eq!(compiled.commands.len(), 2, "{:?}", compiled.commands);
    assert!(compiled.commands[0].contains("--relocation-model=pic"));
    assert_eq!(run(&exe), (HELLO_EXIT, format!("{HELLO}\n")));
}

#[test]
fn llc_options() {
    let Some(_) = llc() else { return };
    let dir = TestDir::new("driver-llc-options");
    let bitcode = bitcode(&mut hello_module());
    let driver = Driver::new(DriverOptions {
        tool: ToolKind::Llc,
        triple: Some("aarch64-unknown-linux-gnu".into()),
        cpu: Some("cortex-a72".into()),
        features: Some("+crc".into()),
        opt_level: OptLevel::O3,
        reloc_model: RelocModel::Static,
        code_model: CodeModel::Large,
        ..DriverOptions::default()
    })
    .unwrap();
    let object = dir.path("hello.o");
    let compiled = driver
        .compile(Input::Bitcode(&bitcode), OutputKind::Object, &object)
        .unwrap();
    let command = &compiled.commands[0];
    for flag in [
        "-mtriple=aarch64-unknown-linux-gnu",
        "-mcpu=cortex-a72",
        "-mattr=+crc",
        "-O3",
        "--relocation-model=static",
        "--code-model=large",
    ] {
        assert!(command.contains(flag), "{flag} missing from {command}");
    }
    assert_eq!(
        elf_machine(&std::fs::read(&object).unwrap()),
        Some(EM_AARCH64)
    );
}

#[test]
fn tool_failure_reports_stderr() {
    let Some(driver) = clang() else { return };
    let dir = TestDir::new("driver-failure");
    let error = driver
        .compile(
            Input::Ir("define i32 @main() { ret i64 0 }"),
            OutputKind::Object,
            &dir.path("bad.o"),
        )
        .unwrap_err();
    match &error {
        DriverError::Failed {
            command, stderr, ..
        } => {
            assert!(command.contains("-x ir"), "{command}");
            assert!(stderr.contains("error"), "{stderr}");
        }
        other => panic!("unexpected error: {other}"),
    }
}

#[test]
fn missing_tool_is_a_clear_error() {
    let error = Driver::new(DriverOptions {
        tool_path: Some("/nonexistent/gleam-llvm-ir/clang".into()),
        ..DriverOptions::default()
    })
    .unwrap_err();
    assert!(matches!(error, DriverError::ToolMissing { .. }), "{error}");
    assert!(error.to_string().contains("LLVM 22"), "{error}");
}

#[cfg(unix)]
#[test]
fn old_tool_is_rejected() {
    use std::os::unix::fs::PermissionsExt;

    let dir = TestDir::new("driver-old-tool");
    for (kind, name, banner) in [
        (
            ToolKind::Clang,
            "clang",
            "clang version 18.1.8\\nTarget: x86_64-unknown-linux-gnu",
        ),
        (
            ToolKind::Llc,
            "llc",
            "LLVM (http://llvm.org/):\\n  LLVM version 21.1.0",
        ),
    ] {
        let fake = dir.path(name);
        std::fs::write(&fake, format!("#!/bin/sh\nprintf '{banner}\\n'\n")).unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let error = Driver::new(DriverOptions {
            tool: kind,
            tool_path: Some(fake.clone()),
            ..DriverOptions::default()
        })
        .unwrap_err();
        match &error {
            DriverError::TooOld { version, .. } => assert!(version.major < 22),
            other => panic!("unexpected error: {other}"),
        }
        let message = error.to_string();
        assert!(message.contains("bitcode targets LLVM 22"), "{message}");
    }

    let fake = dir.path("not-llvm");
    std::fs::write(&fake, "#!/bin/sh\necho 'gcc (GCC) 15.3.0'\n").unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let error = Driver::new(DriverOptions {
        tool_path: Some(fake),
        ..DriverOptions::default()
    })
    .unwrap_err();
    assert!(
        matches!(error, DriverError::UnknownVersion { .. }),
        "{error}"
    );
}
