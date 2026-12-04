//! LLVM IR builder and bitcode writer.
//!
//! Ported from the Zig compiler's `lib/std/zig/llvm/Builder.zig`, `ir.zig` and
//! `bitcode_writer.zig` (Zig 0.17.1), https://codeberg.org/ziglang/zig, MIT
//! licensed. See `UPSTREAM.md`.
//!
//! Builds a module, then prints it as textual IR or writes it as LLVM 22
//! bitcode, without linking LLVM. `compile` turns either into object files
//! (see `README.md`).
//!
//! ```
//! use gleam_llvm_ir::builder::*;
//!
//! let target = Target::x86_64_linux_gnu();
//! let mut b = Builder::init(Options {
//!     name: b"example",
//!     ..Options::new(&target)
//! });
//!
//! // define i32 @add(i32 %0, i32 %1) { ret i32 (add %0, %1) }
//! let ty = b.fn_type(Type::I32, &[Type::I32, Type::I32], TypeFunctionKind::Normal);
//! let name = b.strtab_string(b"add");
//! let add = b.add_function(ty, name, AddrSpace::DEFAULT);
//! let mut wip = WipFunction::init(
//!     &mut b,
//!     WipFunctionInitOptions { function: add, strip: true },
//! );
//! let entry = wip.block(0, b"entry");
//! wip.cursor = WipFunctionCursor { block: entry, instruction: 0 };
//! let (lhs, rhs) = (wip.arg(0), wip.arg(1));
//! let sum = wip.bin(FunctionInstructionTag::Add, lhs, rhs, b"");
//! wip.ret(sum);
//! wip.finish();
//! wip.deinit();
//!
//! let mut text = std::string::String::new();
//! b.print(&mut text).unwrap();
//! assert!(text.contains("define i32 @add(i32 %0, i32 %1)"));
//!
//! let words = b.to_bitcode(Producer {
//!     name: b"example",
//!     version: SemanticVersion { major: 1, minor: 0, patch: 0 },
//! });
//! assert_eq!(words[0], gleam_llvm_ir::ir::MAGIC);
//! ```

pub mod bitcode_writer;
pub mod builder;
pub mod compile;
pub mod intern;
pub mod ir;
pub mod packed;

pub use builder::Builder;
