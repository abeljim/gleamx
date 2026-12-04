//! `compile::llvm` (feature `llvm-compile`): modules built with `Builder`,
//! compiled in process, then linked with the system C compiler and run.
//! Steps that need an external tool skip (or fail, with
//! `GLEAM_LLVM_IR_REQUIRE_TOOLS=1`) when it is missing.

#![cfg(feature = "llvm-compile")]

mod common;

use std::collections::HashSet;
use std::path::Path;
use std::process::Command;

use common::*;
use gleam_llvm_ir::compile::llvm::bindings::{
    self, CodeGenOptLevel, Context, EmitOptions, FloatAbi, GlobalKind, Linkage, Severity,
    TargetMachine, TargetMachineOptions, Visibility,
};
use gleam_llvm_ir::compile::llvm::{
    CompileOptions, DataLayoutSource, Error, GlobalDce, TripleSource, compile_bitcode_to_object,
    compile_to_files, compile_to_object, internalize_except,
};
use gleam_llvm_ir::compile::{CodeModel, OptLevel, RelocModel};

/// Links `objects` into an executable with the C compiler (`cc`, else
/// `clang`) and returns its path, or `None` after [`skip`].
fn link(dir: &TestDir, name: &str, objects: &[&[u8]]) -> Option<std::path::PathBuf> {
    if !host_runs_executables() {
        skip("executables are only linked and run on Linux and macOS");
        return None;
    }
    let cc = tool(&["cc", "clang"])?;
    let mut command = Command::new(cc);
    for (index, object) in objects.iter().enumerate() {
        let path = dir.path(&format!("{name}-{index}.o"));
        std::fs::write(&path, object).unwrap();
        command.arg(path);
    }
    let exe = dir.path(name);
    let output = command.arg("-o").arg(&exe).output().unwrap();
    assert!(
        output.status.success(),
        "linking failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Some(exe)
}

/// Options for an object that links into the host's (PIE) executables.
fn pic() -> CompileOptions {
    CompileOptions {
        reloc_model: RelocModel::Pic,
        ..CompileOptions::default()
    }
}

#[test]
fn object_links_and_runs() {
    let dir = TestDir::new("llvm-hello");
    let bitcode = bitcode(&mut hello_module());
    let object = compile_to_object(&[&bitcode], &pic()).unwrap();
    assert!(contains(&object, "main") && contains(&object, "puts"));
    let Some(exe) = link(&dir, "hello", &[&object]) else {
        return;
    };
    assert_eq!(run(&exe), (HELLO_EXIT, format!("{HELLO}\n")));
}

#[test]
fn every_opt_level_runs() {
    let dir = TestDir::new("llvm-opt");
    let bitcode = bitcode(&mut hello_module());
    for &opt_level in OptLevel::ALL {
        for is_debug in [false, true] {
            let options = CompileOptions {
                emit: EmitOptions {
                    opt_level,
                    is_debug,
                    ..EmitOptions::default()
                },
                ..pic()
            };
            let object = compile_to_object(&[&bitcode], &options).unwrap();
            let Some(exe) = link(&dir, &format!("hello-{opt_level}-{is_debug}"), &[&object]) else {
                return;
            };
            assert_eq!(run(&exe), (HELLO_EXIT, format!("{HELLO}\n")));
        }
    }
}

#[test]
fn linked_modules_run() {
    let dir = TestDir::new("llvm-link");
    let main = bitcode(&mut main_calling_answer());
    let answer = bitcode(&mut answer_module(17));
    let object = compile_to_object(&[&main, &answer], &pic()).unwrap();
    let Some(exe) = link(&dir, "answer", &[&object]) else {
        return;
    };
    assert_eq!(run(&exe), (17, String::new()));
}

#[test]
fn compile_to_files_writes_every_output() {
    let dir = TestDir::new("llvm-files");
    let bitcode = bitcode(&mut hello_module());
    let options = CompileOptions {
        emit: EmitOptions {
            bin_path: Some(dir.path("hello.o")),
            asm_path: Some(dir.path("hello.s")),
            llvm_ir_path: Some(dir.path("hello.ll")),
            bitcode_path: Some(dir.path("hello-opt.bc")),
            time_report: true,
            ..EmitOptions::default()
        },
        ..pic()
    };
    let report = compile_to_files(&[&bitcode], &options).unwrap();
    assert!(report.time_report.is_some());
    let assembly = std::fs::read_to_string(dir.path("hello.s")).unwrap();
    assert!(assembly.contains("main:"), "{assembly}");
    let ir = std::fs::read_to_string(dir.path("hello.ll")).unwrap();
    assert!(ir.contains("define") && ir.contains("@puts"), "{ir}");
    // Darwin targets put the bitcode in LLVM's wrapper header (magic
    // 0x0B17C0DE, little-endian); everything else writes it bare.
    let magic = &std::fs::read(dir.path("hello-opt.bc")).unwrap()[..4];
    assert!(
        magic == b"BC\xc0\xde" || magic == [0xde, 0xc0, 0x17, 0x0b],
        "{magic:?}"
    );
    let object = std::fs::read(dir.path("hello.o")).unwrap();
    let Some(exe) = link(&dir, "hello", &[&object]) else {
        return;
    };
    assert_eq!(run(&exe), (HELLO_EXIT, format!("{HELLO}\n")));
}

#[test]
fn compile_bitcode_to_object_writes_the_object() {
    let dir = TestDir::new("llvm-zig-entry");
    let bitcode = bitcode(&mut hello_module());
    let path = dir.path("hello.o");
    compile_bitcode_to_object(
        &bitcode,
        &bindings::default_target_triple(),
        None,
        None,
        &path,
        OptLevel::O2,
        false,
    )
    .unwrap();
    let object = std::fs::read(&path).unwrap();
    assert!(contains(&object, "puts"));
}

#[test]
fn invalid_ir_is_a_clean_error() {
    let bitcode = bitcode(&mut invalid_module());
    match compile_to_object(&[&bitcode], &CompileOptions::default()) {
        Err(Error::Verify { message }) => {
            assert!(message.contains("nowhere"), "{message}");
        }
        other => panic!(
            "expected a verifier error, got {:?}",
            other.map(|o| o.len())
        ),
    }

    // The same through the bindings.
    let context = Context::new();
    let module = context.parse_bitcode(&bitcode, "invalid").unwrap();
    let error = module.verify().unwrap_err();
    assert!(error.to_string().contains("verifier"), "{error}");
}

#[test]
fn invalid_bitcode_is_a_clean_error() {
    let error =
        compile_to_object(&[b"definitely not bitcode"], &CompileOptions::default()).unwrap_err();
    match &error {
        Error::BitcodeParse { name, message } => {
            assert_eq!(name, "bitcode_0");
            assert!(!message.is_empty());
        }
        other => panic!("unexpected error: {other}"),
    }

    // Truncated bitcode.
    let bitcode = bitcode(&mut hello_module());
    let error = compile_to_object(&[&bitcode[..bitcode.len() / 2]], &CompileOptions::default())
        .unwrap_err();
    assert!(matches!(error, Error::BitcodeParse { .. }), "{error}");
    assert!(matches!(
        compile_to_object(&[], &CompileOptions::default()),
        Err(Error::NoBitcodeModules)
    ));
}

#[test]
fn link_conflict_is_a_clean_error() {
    let a = bitcode(&mut answer_module(1));
    let b = bitcode(&mut answer_module(2));
    match compile_to_object(&[&a, &b], &CompileOptions::default()) {
        Err(Error::Link { message }) => assert!(message.contains("answer"), "{message}"),
        other => panic!("expected a link error, got {:?}", other.map(|o| o.len())),
    }
}

#[test]
fn modules_of_different_contexts_do_not_link() {
    let bitcode = bitcode(&mut hello_module());
    let first = Context::new();
    let second = Context::new();
    let mut a = first.parse_bitcode(&bitcode, "a").unwrap();
    let b = second.parse_bitcode(&bitcode, "b").unwrap();
    assert!(matches!(a.link(b), Err(Error::ContextMismatch)));
}

#[test]
fn unsupported_triple_is_a_clean_error() {
    let bitcode = bitcode(&mut hello_module());
    let options = CompileOptions {
        triple: TripleSource::Explicit("nonsense-unknown-none".into()),
        ..CompileOptions::default()
    };
    match compile_to_object(&[&bitcode], &options) {
        Err(Error::UnsupportedTriple { triple, message }) => {
            assert_eq!(triple, "nonsense-unknown-none");
            assert!(!message.is_empty());
        }
        other => panic!(
            "expected an unsupported triple, got {:?}",
            other.map(|o| o.len())
        ),
    }
}

/// Writes `object` and checks what `llvm-objdump -h` and `file` say about it.
/// (`llvm-objdump -f` rejects wasm objects in LLVM 22.)
fn check_object_format(
    dir: &TestDir,
    name: &str,
    object: &[u8],
    objdump_format: &str,
    file_says: &str,
) {
    let path = dir.path(name);
    std::fs::write(&path, object).unwrap();
    if let Some(headers) = objdump(&path, "-h") {
        assert!(
            headers.contains(&format!("file format {objdump_format}")),
            "{headers}"
        );
        assert!(headers.contains("TEXT"), "{headers}");
    }
    if let Some(description) = file_type(&path) {
        assert!(description.contains(file_says), "{description}");
    }
}

#[test]
fn cross_target_objects() {
    let dir = TestDir::new("llvm-cross");
    let bitcode = bitcode(&mut hello_module());
    let compile = |triple: &str, options: CompileOptions| {
        compile_to_object(
            &[&bitcode],
            &CompileOptions {
                triple: TripleSource::Explicit(triple.into()),
                ..options
            },
        )
        .unwrap()
    };

    let aarch64 = compile(
        "aarch64-unknown-linux-gnu",
        CompileOptions {
            cpu: Some("cortex-a72".into()),
            features: Some("+crc".into()),
            ..pic()
        },
    );
    assert_eq!(elf_machine(&aarch64), Some(EM_AARCH64));
    check_object_format(
        &dir,
        "aarch64.o",
        &aarch64,
        "elf64-littleaarch64",
        "ARM aarch64",
    );

    let wasm = compile("wasm32-unknown-unknown", CompileOptions::default());
    assert_eq!(&wasm[..4], b"\0asm");
    check_object_format(&dir, "wasm.o", &wasm, "wasm", "WebAssembly");

    let riscv = compile(
        "riscv64-unknown-linux-gnu",
        CompileOptions {
            features: Some("+m,+a,+f,+d,+c".into()),
            abi_name: Some("lp64d".into()),
            float_abi: FloatAbi::Hard,
            code_model: CodeModel::Medium,
            ..pic()
        },
    );
    assert_eq!(elf_machine(&riscv), Some(EM_RISCV));
    check_object_format(&dir, "riscv.o", &riscv, "elf64-littleriscv", "RISC-V");

    let x86 = compile(
        "x86_64-unknown-linux-gnu",
        CompileOptions {
            cpu: Some("znver3".into()),
            features: Some("+avx2".into()),
            reloc_model: RelocModel::Static,
            code_model: CodeModel::Large,
            function_sections: false,
            data_sections: false,
            emulated_tls: true,
            ..CompileOptions::default()
        },
    );
    assert_eq!(elf_machine(&x86), Some(EM_X86_64));
    check_object_format(&dir, "x86_64.o", &x86, "elf64-x86-64", "x86-64");

    // The data layout comes from the target machine, not the module.
    let machine =
        TargetMachine::new(&TargetMachineOptions::new("aarch64-unknown-linux-gnu")).unwrap();
    assert!(
        machine.data_layout().starts_with("e-m:e"),
        "{}",
        machine.data_layout()
    );
    assert_eq!(machine.triple(), "aarch64-unknown-linux-gnu");
}

#[test]
fn global_dce_through_the_pipeline() {
    let bitcode = bitcode(&mut dce_module());
    let kept = compile_to_object(&[&bitcode], &pic()).unwrap();
    assert!(contains(&kept, "dce_unused_function"));
    assert!(contains(&kept, "dce_unused_global"));

    let pruned = compile_to_object(
        &[&bitcode],
        &CompileOptions {
            global_dce: GlobalDce::InternalizeExcept(vec!["main".into()]),
            emit: EmitOptions {
                opt_level: OptLevel::O0,
                ..EmitOptions::default()
            },
            ..pic()
        },
    )
    .unwrap();
    assert!(!contains(&pruned, "dce_unused_function"));
    assert!(!contains(&pruned, "dce_unused_global"));
    assert!(contains(&pruned, "main"));

    let dir = TestDir::new("llvm-dce");
    let Some(exe) = link(&dir, "dce", &[&pruned]) else {
        return;
    };
    assert_eq!(run(&exe), (7, String::new()));
}

#[test]
fn global_dce_through_the_bindings() {
    let bitcode = bitcode(&mut dce_module());
    let context = Context::new();
    let mut module = context.parse_bitcode(&bitcode, "dce").unwrap();
    let names = |module: &bindings::Module<'_>| -> Vec<String> {
        module
            .functions()
            .chain(module.global_variables())
            .map(|global| global.name_lossy())
            .collect()
    };

    // Nothing is local yet, so GlobalDCE alone removes nothing.
    module.run_global_dce();
    assert_eq!(
        names(&module),
        [
            "dce_used",
            "dce_unused_function",
            "main",
            "dce_unused_global"
        ]
    );

    let roots: HashSet<&[u8]> = [b"main".as_slice()].into_iter().collect();
    internalize_except(&mut module, &roots);
    let used = module.named_function("dce_used").unwrap();
    assert_eq!(used.linkage(), Linkage::Internal);
    assert_eq!(
        module.named_function("main").unwrap().linkage(),
        Linkage::External
    );
    module.verify().unwrap();
    module.run_global_dce();
    assert_eq!(names(&module), ["dce_used", "main"]);
    assert!(module.named_function("dce_unused_function").is_none());
    assert!(module.named_global("dce_unused_global").is_none());
}

#[test]
fn module_api() {
    let bitcode = bitcode(&mut hello_module());
    let context = Context::new();
    let mut module = context.parse_bitcode(&bitcode, "hello").unwrap();
    assert_eq!(module.target_triple(), "");
    module
        .set_target_triple("x86_64-unknown-linux-gnu")
        .unwrap();
    assert_eq!(module.target_triple(), "x86_64-unknown-linux-gnu");
    module
        .set_data_layout("e-m:e-i64:64-n8:16:32:64-S128")
        .unwrap();
    assert_eq!(module.data_layout(), "e-m:e-i64:64-n8:16:32:64-S128");
    assert!(matches!(
        module.set_target_triple("x86\0"),
        Err(Error::InteriorNul { .. })
    ));

    let functions: Vec<_> = module
        .functions()
        .map(|f| (f.name_lossy(), f.is_declaration(), f.kind()))
        .collect();
    assert_eq!(
        functions,
        [
            ("puts".to_owned(), true, GlobalKind::Function),
            ("main".to_owned(), false, GlobalKind::Function),
        ]
    );
    assert_eq!(module.aliases().count(), 0);
    let message = module.named_global("message").unwrap();
    assert_eq!(message.linkage(), Linkage::Private);
    assert_eq!(message.visibility(), Visibility::Default);

    // `message` is used by `main`, so it is not deleted.
    assert!(!module.delete_unused_global("message"));
    assert!(module.named_global("message").is_some());

    // The cursor API: protect `main`, strip a (missing) attribute.
    let mut cursor = module.first_function_mut();
    while let Some(mut function) = cursor {
        if function.as_ref().name() == b"main" {
            function.set_visibility(Visibility::Protected);
            assert!(function.remove_function_string_attribute("target-cpu"));
            assert!(!function.replace_uses_with_aliasee());
        }
        cursor = function.next();
    }
    assert_eq!(
        module.named_function("main").unwrap().visibility(),
        Visibility::Protected
    );
    assert!(
        module
            .print_to_string()
            .contains("define protected i32 @main()")
    );
    module.verify().unwrap();

    // An unused global can be deleted.
    let unused = bitcode_of_unused_global();
    let other = context.parse_bitcode(&unused, "unused").unwrap();
    module.link(other).unwrap();
    assert!(module.named_global("dce_unused_global").is_some());
    assert!(module.delete_unused_global("dce_unused_global"));
    assert!(module.named_global("dce_unused_global").is_none());
    assert!(!module.delete_unused_global("dce_unused_global"));
    // Linking a module without a data layout is only a warning, which the
    // context collected instead of printing.
    let diagnostics = context.take_diagnostics();
    assert!(
        diagnostics
            .iter()
            .all(|diagnostic| diagnostic.severity == Severity::Warning),
        "{diagnostics:?}"
    );
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message.contains("different data layouts")),
        "{diagnostics:?}"
    );
    assert!(context.take_diagnostics().is_empty());
}

/// A module with just `@dce_unused_global = global i32 9`.
fn bitcode_of_unused_global() -> Vec<u8> {
    let mut b = host_builder("unused.gleam");
    let name = b.strtab_string(b"dce_unused_global");
    let v = b.add_variable(
        name,
        gleam_llvm_ir::builder::Type::I32,
        gleam_llvm_ir::builder::AddrSpace::DEFAULT,
    );
    let nine = b.int_const(gleam_llvm_ir::builder::Type::I32, 9);
    v.set_initializer(nine, &mut b);
    bitcode(&mut b)
}

#[test]
fn target_machine_options() {
    let triple = bindings::default_target_triple();
    assert!(!triple.is_empty());
    for opt_level in [
        CodeGenOptLevel::None,
        CodeGenOptLevel::Less,
        CodeGenOptLevel::Default,
        CodeGenOptLevel::Aggressive,
    ] {
        for reloc_model in [RelocModel::Default, RelocModel::Static, RelocModel::Pic] {
            let machine = TargetMachine::new(&TargetMachineOptions {
                opt_level,
                reloc_model,
                code_model: CodeModel::JitDefault,
                ..TargetMachineOptions::new(triple.clone())
            })
            .unwrap();
            assert!(!machine.data_layout().is_empty());
        }
    }
    assert!(matches!(
        TargetMachine::new(&TargetMachineOptions::new("bogus-arch-none")),
        Err(Error::UnsupportedTriple { .. })
    ));
}

#[test]
fn emit_into_a_bad_path_is_a_clean_error() {
    let bitcode = bitcode(&mut hello_module());
    let options = CompileOptions {
        emit: EmitOptions {
            bin_path: Some(Path::new("/nonexistent/gleam-llvm-ir/out.o").to_path_buf()),
            ..EmitOptions::default()
        },
        ..CompileOptions::default()
    };
    match compile_to_files(&[&bitcode], &options) {
        Err(Error::Emit { message }) => assert!(!message.is_empty()),
        other => panic!("expected an emit error, got {other:?}"),
    }
}

#[test]
fn explicit_data_layout_is_used() {
    let dir = TestDir::new("llvm-layout");
    let bitcode = bitcode(&mut hello_module());
    let machine =
        TargetMachine::new(&TargetMachineOptions::new(bindings::default_target_triple())).unwrap();
    let options = CompileOptions {
        data_layout: DataLayoutSource::Explicit(machine.data_layout()),
        emit: EmitOptions {
            llvm_ir_path: Some(dir.path("out.ll")),
            bin_path: Some(dir.path("out.o")),
            ..EmitOptions::default()
        },
        ..pic()
    };
    compile_to_files(&[&bitcode], &options).unwrap();
    let ir = std::fs::read_to_string(dir.path("out.ll")).unwrap();
    assert!(
        ir.contains(&format!(
            "target datalayout = \"{}\"",
            machine.data_layout()
        )),
        "{ir}"
    );
}
