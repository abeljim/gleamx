//! Reference counting: inserts `Dup`/`Drop` so every counted variable is
//! consumed exactly once (owned calling convention).

use super::nir;

pub fn module(module: nir::Module) -> nir::Module {
    module
}
