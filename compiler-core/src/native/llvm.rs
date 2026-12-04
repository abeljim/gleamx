//! NIR to LLVM bitcode, through `gleam_llvm_ir`.

use super::nir;

/// The bitcode of a module with reference counting inserted.
pub fn module(module: &nir::Module) -> Vec<u8> {
    unimplemented!("native codegen for {}", module.name)
}

/// The bitcode of the entry module, defining `gleam_main` to call `main`.
pub fn entry(main: &nir::Symbol) -> Vec<u8> {
    unimplemented!("native entry module for {main}")
}
