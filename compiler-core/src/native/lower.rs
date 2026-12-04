//! Typed AST to NIR: A-normal form, closure conversion, decision trees to
//! switches and join points. Produces NIR without `Dup`/`Drop`.

use super::{Error, ModuleConfig, nir};

pub fn module(config: &ModuleConfig<'_>) -> Result<nir::Module, Error> {
    let _ = config;
    Err(Error::Unsupported {
        feature: "native lowering is not implemented yet".into(),
        location: Default::default(),
    })
}
