//! Pin Roc's additions while refreshing the vendored LLVM builder.
//!
//! Ported from Roc's `vendor/llvm_ir/upgrade_test.zig`
//! (`oracle/reference/upgrade_test.zig`), MIT licensed. See `UPSTREAM.md`.

use gleam_llvm_ir::builder::*;
use gleam_llvm_ir::ir;

/// `std.mem.find`: the byte offset of the first `needle` in `haystack`.
fn find(haystack: &str, needle: &str) -> Option<usize> {
    haystack.find(needle)
}

// zig: reference/upgrade_test.zig:5 test "explicit target layout and deferred entry allocations survive serialization" (Roc addition)
#[test]
fn explicit_target_layout_and_deferred_entry_allocations_survive_serialization() {
    let layout: &[u8] = b"e-m:e-p:32:32-i64:64-n8:16:32-S128";
    // Zig defaults `target` to the host; the overrides make it irrelevant
    // here apart from the strings `init` interns.
    let target = Target::x86_64_linux_gnu();
    let mut builder = Builder::init(Options {
        name: b"upgrade.roc",
        triple: b"wasm32-unknown-unknown",
        data_layout: layout,
        strip: false,
        ..Options::new(&target)
    });

    let ty = builder.fn_type(Type::VOID, &[], TypeFunctionKind::Normal);
    let name = builder.strtab_string(b"entry_allocas");
    let function = builder.add_function(ty, name, AddrSpace::DEFAULT);
    let mut wip = WipFunction::init(
        &mut builder,
        WipFunctionInitOptions {
            function,
            strip: false,
        },
    );
    let entry = wip.block(0, b"entry");
    wip.cursor = WipFunctionCursor {
        block: entry,
        instruction: 0,
    };
    wip.alloca_in_entry(
        Type::I32,
        Value::NONE,
        Alignment::from_byte_units(4),
        AddrSpace::DEFAULT,
        b"first",
    );
    wip.alloca_in_entry(
        Type::I64,
        Value::NONE,
        Alignment::from_byte_units(8),
        AddrSpace::DEFAULT,
        b"second",
    );
    wip.ret_void();
    wip.finish();
    wip.deinit();

    let mut ir_text = std::string::String::new();
    builder.print(&mut ir_text).unwrap();
    assert!(find(&ir_text, std::str::from_utf8(layout).unwrap()).is_some());
    assert!(find(&ir_text, "wasm32-unknown-unknown").is_some());
    let second = find(&ir_text, "%second = alloca i64").unwrap();
    let first = find(&ir_text, "%first = alloca i32").unwrap();
    let ret = find(&ir_text, "ret void").unwrap();
    assert!(second < first && first < ret);

    let bitcode = builder.to_bitcode(Producer {
        name: b"Roc",
        version: SemanticVersion {
            major: 0,
            minor: 0,
            patch: 0,
        },
    });
    assert_eq!(bitcode[0], 0xdec04342);
    assert_eq!(bitcode[0], ir::MAGIC);
}

// zig: reference/upgrade_test.zig:49 test "successive module assembly contributions are preserved" (Roc addition)
#[test]
fn successive_module_assembly_contributions_are_preserved() {
    let target = Target::x86_64_linux_gnu();
    let mut builder = Builder::init(Options::new(&target));
    builder.finish_module_asm(b"first".to_vec());
    builder.finish_module_asm(b"second".to_vec());
    assert_eq!(builder.module_asm, b"first\nsecond\n");
}
