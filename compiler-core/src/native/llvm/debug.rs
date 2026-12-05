//! DWARF debug info (see "Debug info" in the design document): a compile
//! unit per module, a subprogram per function, a source location on every
//! instruction, and the Gleam variables as `gleam_value` (or `Float`)
//! locals.

use gleam_llvm_ir::builder::{
    Builder, DebugLocation, DebugLocationLocation, FastMathKind, FunctionAttributes, FunctionIndex,
    Intrinsic, Metadata, MetadataCompileUnitOptions, MetadataDIFlags, MetadataOptional,
    MetadataSubprogramDISPFlags, MetadataSubprogramOptions, Type, Value, WipFunction,
};

use crate::native::nir;

/// The source file of a module, for its debug info.
#[derive(Clone, Debug)]
pub struct SourceFile {
    /// The file, relative to `directory`.
    pub path: String,
    /// An absolute directory.
    pub directory: String,
}

/// The module-wide debug info metadata.
pub(super) struct DebugInfo {
    file: Metadata,
    unit: Metadata,
    /// The type of every function: no types are described.
    function_type: Metadata,
    /// A word (`gleam_value` in `gleam_rt.h`).
    word: Metadata,
    /// An unboxed `Float`.
    float: Metadata,
}

impl DebugInfo {
    /// Adds the compile unit of `source` to the module, and the module flag
    /// without which LLVM drops the debug info.
    pub fn new(b: &mut Builder, source: &SourceFile) -> Self {
        let path = b.metadata_string(source.path.as_bytes());
        let directory = b.metadata_string(source.directory.as_bytes());
        let file = b.debug_file(Some(path), Some(directory));
        let producer = b.metadata_string(b"gleam");
        let unit = b.debug_compile_unit(
            Some(file),
            Some(producer),
            None,
            None,
            MetadataCompileUnitOptions { optimized: true },
        );
        let name = b.string(b"llvm.dbg.cu");
        b.add_named_metadata(name, &[unit]);

        // The DWARF version clang uses for the C runtime and FFI files: a
        // module without one gets DWARF 4, and GNU ld garbles the string
        // offsets of a program mixing DWARF 4 and 5. Modules are compiled
        // for the host (there is no cross-compilation yet).
        let dwarf_version = if cfg!(target_vendor = "apple") { 4 } else { 5 };
        let flags = [
            module_flag(b, MODULE_FLAG_WARNING, b"Debug Info Version", 3),
            module_flag(b, MODULE_FLAG_MAX, b"Dwarf Version", dwarf_version),
        ];
        let name = b.string(b"llvm.module.flags");
        b.add_named_metadata(name, &flags);

        let function_type = b.debug_subroutine_type(Some(Metadata::EMPTY_TUPLE));
        let word_name = b.metadata_string(b"gleam_value");
        let word = b.debug_unsigned_type(Some(word_name), 64);
        let float_name = b.metadata_string(b"Float");
        let float = b.debug_float_type(Some(float_name), 64);
        DebugInfo {
            file,
            unit,
            function_type,
            word,
            float,
        }
    }

    /// The subprogram of `function`, attached to its definition `index`. It
    /// is named after the Gleam function, so debuggers show and break on
    /// `module.f` for every compiled variant of it (`f$borrow`,
    /// `f$unique1`, `f$boxed`, see [`gleam_name`]). It has no linkage name,
    /// which gdb would show instead: the symbol table has the symbol.
    pub fn subprogram(
        &self,
        b: &mut Builder,
        function: &nir::Function,
        index: FunctionIndex,
    ) -> Metadata {
        let name = b.metadata_string(gleam_name(&function.symbol).as_bytes());
        let subprogram = b.debug_subprogram(
            Some(self.file),
            Some(name),
            None,
            function.line,
            function.line,
            Some(self.function_type),
            MetadataSubprogramOptions {
                di_flags: MetadataDIFlags::default(),
                sp_flags: MetadataSubprogramDISPFlags {
                    local_to_unit: function.linkage == nir::Linkage::Private,
                    definition: true,
                    optimized: true,
                    ..MetadataSubprogramDISPFlags::default()
                },
            },
            Some(self.unit),
        );
        index.set_subprogram(subprogram, b);
        subprogram
    }

    /// Describes `var`, holding `value`, as the Gleam variable it is named
    /// after, if any: parameter `argument` (1-based) or a local. Emitted where
    /// the variable is defined, after any phis of the block.
    ///
    /// Locals are one debug variable per name and function, declared at the
    /// function's line: a shadowing `let x` updates `x`. A variable per
    /// definition makes LLVM's variable location analysis (quadratic in the
    /// number of variables) take minutes on long functions.
    pub fn variable(
        &self,
        wip: &mut WipFunction<'_>,
        scope: Metadata,
        function: &nir::Function,
        var: nir::Var,
        value: Value,
        argument: Option<u32>,
    ) {
        let Some(info) = function.vars.get(var.0 as usize) else {
            return;
        };
        let Some(name) = &info.name else {
            return;
        };
        let name = wip.builder.metadata_string(name.as_bytes());
        let ty = if info.repr == nir::Repr::Float {
            self.float
        } else {
            self.word
        };
        let variable = match argument {
            Some(argument) => wip.builder.debug_parameter(
                Some(name),
                Some(self.file),
                Some(scope),
                function.line,
                Some(ty),
                argument,
            ),
            None => wip.builder.debug_local_var(
                Some(name),
                Some(self.file),
                Some(scope),
                function.line,
                Some(ty),
            ),
        };
        let value = wip.debug_value(value);
        let Some(value) = value.unwrap() else {
            return;
        };
        let expression = wip.builder.debug_expression(&[]);
        let _ = wip.call_intrinsic(
            FastMathKind::Normal,
            FunctionAttributes::NONE,
            Intrinsic::DbgValue,
            &[],
            &[value.to_value(), variable.to_value(), expression.to_value()],
            b"",
        );
    }
}

/// The Gleam function a symbol is compiled from: without the suffixes of
/// borrow workers (`$borrow`), unique variants (`$unique<mask>`) and boxed
/// wrappers (`$boxed`). Anonymous functions keep theirs (`f$1`).
fn gleam_name(symbol: &str) -> &str {
    let mut name = symbol;
    while let Some((rest, suffix)) = name.rsplit_once('$') {
        let variant = suffix == "borrow"
            || suffix == "boxed"
            || suffix
                .strip_prefix("unique")
                .is_some_and(|mask| !mask.is_empty() && mask.bytes().all(|b| b.is_ascii_digit()));
        if !variant {
            break;
        }
        name = rest;
    }
    name
}

/// The `llvm.module.flags` behaviors: warn when modules disagree, or take
/// the largest value.
const MODULE_FLAG_WARNING: i64 = 2;
const MODULE_FLAG_MAX: i64 = 7;

/// `!{i32 behavior, !"key", i32 value}`, an `llvm.module.flags` entry.
fn module_flag(b: &mut Builder, behavior: i64, key: &[u8], value: i64) -> Metadata {
    let behavior = b.int_const(Type::I32, behavior);
    let behavior = b.metadata_constant(behavior);
    let key = b.metadata_string(key).to_metadata();
    let value = b.int_const(Type::I32, value);
    let value = b.metadata_constant(value);
    b.metadata_tuple(&[behavior, key, value])
}

/// `location` in `scope`, or `line` (the function's) when it is not known.
pub(super) fn location(scope: Metadata, location: nir::Location, line: u32) -> DebugLocation {
    let (line, column) = if location.is_none() {
        (line, 0)
    } else {
        (location.line, location.column)
    };
    DebugLocation::Location(DebugLocationLocation {
        line,
        column,
        scope: scope.to_optional(),
        inlined_at: MetadataOptional::NONE,
    })
}

#[cfg(test)]
mod tests {
    use super::gleam_name;

    #[test]
    fn gleam_names() {
        assert_eq!(gleam_name("m.f"), "m.f");
        assert_eq!(gleam_name("m.f$borrow"), "m.f");
        assert_eq!(gleam_name("m.f$borrow$unique12"), "m.f");
        assert_eq!(gleam_name("m.f$boxed"), "m.f");
        assert_eq!(gleam_name("m.f$1"), "m.f$1");
        assert_eq!(gleam_name("m.f$1$borrow"), "m.f$1");
        assert_eq!(gleam_name("m.f$unique"), "m.f$unique");
    }
}
