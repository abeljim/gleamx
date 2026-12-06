//! NIR to LLVM bitcode, through `gleam_llvm_ir`.
//!
//! See `docs/native-backend.md` for the value representation, object layout
//! and calling convention. A module has no target triple or data layout:
//! clang compiles it for the target it links for, any 64-bit little-endian
//! one (see "Cross-compilation" in the design document). Every value is an
//! `i64` word.
//!
//! - Gleam functions are `tailcc` with `i64` parameters and result; a call
//!   whose result is returned straight away is a `tail call`, which LLVM
//!   guarantees to be a jump for `tailcc`.
//! - Object headers are written as one little-endian `i64` store
//!   ([`header_word`]): `rc | tag << 32 | kind << 48 | count << 56`.
//! - String, Float and big `Int` literals are private constant objects with
//!   rc 0, one per distinct value in a module. Module constants are constant `i64` globals
//!   `"<symbol>"` holding the word; the objects inside them are private
//!   constant objects with rc 0, referred to with `ptrtoint` constant
//!   expressions.
//! - A function used as a value is the static closure `"<symbol>$closure"`
//!   (rc 0, no captures) whose code `"<symbol>$code"` tail calls the function.
//!   Both are `linkonce_odr`, or internal when the function is private.
//! - Type descriptors (`gleam_type_desc` in `gleam_rt.h`) are private
//!   constants, one per distinct [`nir::TypeDesc`]; each custom type's
//!   `gleam_custom_type_desc` is a public constant `"<module>.<Type>$type"`
//!   defined by its module and declared by the modules referring to it.
//!
//! **Constants across modules.** A constant's initializer must be a link-time
//! constant expression, and the word stored in another module's constant
//! global is not one (only its address is). So [`nir::ConstantValue::ConstantRef`]
//! may only name a constant of the *same* module; such references are folded
//! (and share the referenced constant's static objects). Lowering must inline
//! the value of a constant from another module (the module interface carries
//! its literal). [`module`] panics on a `ConstantRef` to a constant the module
//! does not define. Reading another module's constant from a function body
//! ([`nir::Expr::Constant`]) is fine: it is a load from the declared global.

mod body;
mod debug;
mod descriptor;

pub use debug::SourceFile;

use std::collections::HashMap;

use ecow::EcoString;
use gleam_llvm_ir::builder::{
    AddrSpace, Alignment, Attribute, Builder, CallConv, Constant, ConstantTag, FunctionAttributes,
    FunctionIndex, FunctionInstructionCallKind, Linkage, Mutability, Options, Producer,
    SemanticVersion, String as IrString, Target, Type, TypeFunctionKind, TypeStructureKind,
    UnnamedAddr, VariableIndex, WipFunction, WipFunctionCursor, WipFunctionInitOptions,
};
use num_bigint::{BigInt, Sign};

use super::nir;

/// Object kinds, the `kind` byte of the header.
pub(crate) const KIND_FIELDS: u64 = 0;
pub(crate) const KIND_CLOSURE: u64 = 1;
pub(crate) const KIND_FLOAT: u64 = 2;
pub(crate) const KIND_STRING: u64 = 3;
pub(crate) const KIND_BITS: u64 = 4;
pub(crate) const KIND_INT: u64 = 5;
/// `FIELDS` with raw doubles: the fields, then the mask of the raw ones.
pub(crate) const KIND_RAW_FIELDS: u64 = 7;

/// The kind of a constructed object with the raw field mask `raw`, and its
/// size in bytes: the header, the fields, and the mask when `raw` is not 0.
pub(crate) fn fields_object(raw: u64, count: usize) -> (u64, u64) {
    if raw == 0 {
        (KIND_FIELDS, 8 + 8 * count as u64)
    } else {
        (KIND_RAW_FIELDS, 16 + 8 * count as u64)
    }
}

/// The header of an object, as the little-endian `i64` it is stored as.
pub(crate) fn header_word(rc: u32, tag: u32, kind: u64, count: usize) -> u64 {
    assert!(tag <= u16::MAX as u32, "constructor tag {tag} is too large");
    assert!(
        count <= 255,
        "an object has at most 255 fields, not {count}"
    );
    rc as u64 | (tag as u64) << 32 | kind << 48 | (count as u64) << 56
}

/// The word of a fixnum `Int`. Values outside [-2^62, 2^62) wrap.
pub(crate) fn fixnum(n: i64) -> i64 {
    n.wrapping_shl(1) | 1
}

/// The word of a constructor without fields.
pub(crate) fn immediate(tag: u32) -> i64 {
    ((tag as i64) << 1) | 1
}

pub(crate) const FALSE: i64 = 1;
pub(crate) const TRUE: i64 = 3;

const PRODUCER: Producer<'static> = Producer {
    name: b"gleam",
    version: SemanticVersion {
        major: 1,
        minor: 0,
        patch: 0,
    },
};

/// The bitcode of a module with reference counting inserted.
///
/// Panics on a [`nir::ConstantValue::ConstantRef`] to a constant of another
/// module (see the module documentation).
///
/// With `source`, the module has debug info describing that file.
pub fn module(module: &nir::Module, source: Option<&SourceFile>) -> Vec<u8> {
    let mut b = new_builder(&module.name, source.is_none());
    let mut state = State::new(module);
    state.debug = source.map(|source| debug::DebugInfo::new(&mut b, source));
    state.declare_functions(&mut b);
    state.define_constants(&mut b);
    state.define_custom_types(&mut b);
    for function in &module.functions {
        body::define(&mut state, &mut b, function);
    }
    state.define_closure_codes(&mut b);
    bitcode(&mut b)
}

/// The bitcode of the entry module, defining the C function
/// `void gleam_main(void)` to call the Gleam function `main` (no arguments)
/// and drop its result.
/// The most arguments `gleam_rt_call<n>` takes (besides the closure).
pub const MAX_C_CLOSURE_CALL_ARITY: usize = 8;

/// The entry module: `gleam_main` (called by the runtime's C `main`) calls the
/// Gleam function `main`; `gleam_rt_call0` .. `gleam_rt_call8` let C call
/// closures (the code of a closure uses `tailcc`, which C cannot call); and
/// `gleam_rt_tests` lists the functions `tests` (a module's symbol prefix, a
/// function name, and the symbol of the Gleam function to call, taking no
/// arguments and returning a word) for test runners.
pub fn entry(main: &nir::Symbol, tests: &[(EcoString, EcoString, nir::Symbol)]) -> Vec<u8> {
    let main_symbol = main;
    let mut b = new_builder("gleam_entry", true);
    let main_type = b.fn_type(Type::I64, &[], TypeFunctionKind::Normal);
    let main = add_function(&mut b, main, main_type);
    main.set_call_conv(CallConv::TAILCC, &mut b);
    let drop_type = b.fn_type(Type::VOID, &[Type::I64], TypeFunctionKind::Normal);
    let drop = add_function(&mut b, "gleam_rt_drop", drop_type);
    let gleam_main_type = b.fn_type(Type::VOID, &[], TypeFunctionKind::Normal);
    let gleam_main = add_function(&mut b, "gleam_main", gleam_main_type);

    let main_value = main.to_value(&b);
    let drop_value = drop.to_value(&b);
    let mut wip = start_body(&mut b, gleam_main, true);
    let result = wip.call(
        FunctionInstructionCallKind::Normal,
        CallConv::TAILCC,
        FunctionAttributes::NONE,
        main_type,
        main_value,
        &[],
        b"",
    );
    let _ = wip.call(
        FunctionInstructionCallKind::Normal,
        CallConv::CCC,
        FunctionAttributes::NONE,
        drop_type,
        drop_value,
        &[result],
        b"",
    );
    let _ = wip.ret_void();
    wip.finish();
    wip.deinit();

    for arity in 0..=MAX_C_CLOSURE_CALL_ARITY {
        define_c_closure_call(&mut b, arity);
    }
    define_tests(&mut b, tests, main_symbol, main);
    bitcode(&mut b)
}

/// `i64 gleam_rt_call<arity>(i64 closure, i64 arg1, ...)`: calls the code of
/// `closure` (a pointer at offset 8) with the closure and the arguments, all
/// owned, and returns its owned result.
fn define_c_closure_call(b: &mut Builder, arity: usize) {
    let params = vec![Type::I64; arity + 1];
    let ty = b.fn_type(Type::I64, &params, TypeFunctionKind::Normal);
    let function = add_function(b, &format!("gleam_rt_call{arity}"), ty);
    let code_type = ty;
    let mut wip = start_body(b, function, true);
    let args: Vec<_> = (0..=arity as u32).map(|i| wip.arg(i)).collect();
    let closure = wip.arg(0);
    let pointer = wip.cast(
        gleam_llvm_ir::builder::FunctionInstructionTag::Inttoptr,
        closure,
        Type::PTR,
        b"",
    );
    let offset = wip.builder.int_value(Type::I64, 8u64);
    let code_pointer = wip.gep(
        gleam_llvm_ir::builder::FunctionInstructionGetElementPtrKind::Inbounds,
        Type::I8,
        pointer,
        &[offset],
        b"",
    );
    let code = wip.load(
        gleam_llvm_ir::builder::MemoryAccessKind::Normal,
        Type::PTR,
        code_pointer,
        Alignment::from_byte_units(8),
        b"",
    );
    let result = wip.call(
        FunctionInstructionCallKind::Normal,
        CallConv::TAILCC,
        FunctionAttributes::NONE,
        code_type,
        code,
        &args,
        b"",
    );
    let _ = wip.ret(result);
    wip.finish();
    wip.deinit();
}

/// `gleam_rt_tests`: an array of `{ const char *module, const char *function,
/// gleam_value (*run)(void) }`, ended by an entry of null pointers. `run` is a
/// C-callable wrapper of the `tailcc` Gleam function.
fn define_tests(
    b: &mut Builder,
    tests: &[(EcoString, EcoString, nir::Symbol)],
    main_symbol: &nir::Symbol,
    main: FunctionIndex,
) {
    let entry_type = b.struct_type(
        TypeStructureKind::Normal,
        &[Type::PTR, Type::PTR, Type::PTR],
    );
    let gleam_type = b.fn_type(Type::I64, &[], TypeFunctionKind::Normal);
    let mut entries = Vec::with_capacity(tests.len() + 1);
    for (index, (module, function, symbol)) in tests.iter().enumerate() {
        let target = if symbol == main_symbol {
            main
        } else {
            let target = add_function(b, symbol, gleam_type);
            target.set_call_conv(CallConv::TAILCC, b);
            target
        };
        let wrapper = add_function(b, &format!("gleam_rt_test${index}"), gleam_type);
        wrapper.set_linkage(Linkage::Private, b);
        let target_value = target.to_value(b);
        let mut wip = start_body(b, wrapper, true);
        let result = wip.call(
            FunctionInstructionCallKind::Normal,
            CallConv::TAILCC,
            FunctionAttributes::NONE,
            gleam_type,
            target_value,
            &[],
            b"",
        );
        let _ = wip.ret(result);
        wip.finish();
        wip.deinit();

        let module = c_string_global(b, &format!("gleam_rt_test$module{index}"), module);
        let function = c_string_global(b, &format!("gleam_rt_test$function{index}"), function);
        let run = wrapper.to_const(b);
        entries.push(b.struct_const(entry_type, &[module, function, run]));
    }
    let null = b.null_const(Type::PTR);
    entries.push(b.struct_const(entry_type, &[null, null, null]));
    let ty = b.array_type(entries.len() as u64, entry_type);
    let init = b.array_const(ty, &entries);
    let name = b.strtab_string(b"gleam_rt_tests");
    let variable = b.add_variable(name, ty, AddrSpace::DEFAULT);
    variable.set_initializer(init, b);
    variable.set_mutability(Mutability::Constant, b);
    variable.set_alignment(Alignment::from_byte_units(8), b);
}

/// A private constant NUL-terminated string, as a pointer.
fn c_string_global(b: &mut Builder, name: &str, text: &str) -> Constant {
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    let data = b.string(&bytes);
    let init = b.string_const(data);
    let ty = init.type_of(b);
    let name = b.strtab_string(name.as_bytes());
    let variable = b.add_variable(name, ty, AddrSpace::DEFAULT);
    variable.set_initializer(init, b);
    variable.set_mutability(Mutability::Constant, b);
    let global = variable.ptr_const(b).global;
    global.set_linkage(Linkage::Private, b);
    global.set_unnamed_addr(UnnamedAddr::UnnamedAddr, b);
    variable.to_const(b)
}

/// A builder for a module, keeping debug info unless `strip`.
fn new_builder(name: &str, strip: bool) -> Builder {
    let target = Target::x86_64_linux_gnu();
    let mut b = Builder::init(Options {
        name: name.as_bytes(),
        strip,
        ..Options::new(&target)
    });
    b.target_triple = IrString::NONE;
    b.data_layout.string_repr = IrString::NONE;
    b
}

fn bitcode(b: &mut Builder) -> Vec<u8> {
    gleam_llvm_ir::compile::bitcode_bytes(&b.to_bitcode(PRODUCER))
}

fn add_function(b: &mut Builder, name: &str, ty: Type) -> FunctionIndex {
    let name = b.strtab_string(name.as_bytes());
    b.add_function(ty, name, AddrSpace::DEFAULT)
}

/// A `WipFunction` for `function`, positioned in a fresh entry block,
/// keeping debug locations unless `strip`.
pub(crate) fn start_body(b: &mut Builder, function: FunctionIndex, strip: bool) -> WipFunction<'_> {
    let mut wip = WipFunction::init(b, WipFunctionInitOptions { function, strip });
    let entry = wip.block(0, b"entry");
    wip.cursor = WipFunctionCursor {
        block: entry,
        instruction: 0,
    };
    wip
}

/// Sets `attributes` as the function attributes of `function`.
fn set_function_attributes(b: &mut Builder, function: FunctionIndex, attributes: &[Attribute]) {
    let mut indices: Vec<_> = attributes.iter().map(|a| b.attr(*a)).collect();
    let attributes = b.attrs(&mut indices);
    let attributes = b.fn_attrs(&[attributes]);
    function.set_attributes(attributes, b);
}

/// The largest small object, in words: objects of up to 8 * SMALL_WORDS
/// bytes have a size class in the runtime's allocator (`SMALL_WORDS` in
/// `runtime/gleam_rt.c`).
pub(crate) const SMALL_WORDS: u64 = 32;

/// The runtime's global variables generated code uses: the running
/// process's block is at `(sp & gleam_rt_process_mask) |
/// gleam_rt_process_base` (see `runtime/gleam_rt.h`). Both are set before
/// any Gleam code runs, so they are declared constant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum RuntimeVariable {
    /// `uintptr_t gleam_rt_process_mask`
    ProcessMask,
    /// `uintptr_t gleam_rt_process_base`
    ProcessBase,
}

/// The offsets of the fields of the running process's block that generated
/// code uses (`GLEAM_RT_PROCESS_*` in `runtime/gleam_rt.h`).
pub(crate) mod process_block {
    /// `uintptr_t`: a function making calls calls
    /// [`super::RuntimeFunction::StackCheck`] on entry when the stack
    /// pointer is not above it.
    pub const STACK_LIMIT: u64 = 0;
    /// The size classes of the process's heap: for the class n (blocks of
    /// 8 * n bytes), at offset 16 * n, `free_block *recent`, the last blocks
    /// of the class freed (each linked to the next by its first word), and
    /// at 16 * n + 8 `uint64_t recent_count`, their number.
    pub const SIZE_CLASSES: u64 = 16;
    /// `int64_t`: objects allocated and not freed.
    pub const LIVE_OBJECTS: u64 = 544;
}

/// The runtime functions generated code calls (`runtime/gleam_rt.c`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum RuntimeFunction {
    /// `void *gleam_rt_alloc(size_t size)`
    Alloc,
    /// `void gleam_rt_free(gleam_value object)`
    Free,
    /// `gleam_value gleam_rt_reset(gleam_value object, uint64_t kept)`:
    /// [`nir::Expr::Reset`], `kept` the mask of kept field indices.
    Reset,
    /// `gleam_value gleam_rt_reset_unique(gleam_value object, uint64_t kept)`:
    /// a unique [`nir::Expr::Reset`].
    ResetUnique,
    /// `gleam_value gleam_rt_eq(gleam_value, gleam_value)`
    Eq,
    /// `gleam_value gleam_rt_string_eq(gleam_value, gleam_value)`
    StringEq,
    /// `gleam_value gleam_rt_string_concat(gleam_value, gleam_value)`
    StringConcat,
    /// `gleam_value gleam_rt_string_starts_with(gleam_value, gleam_value)`
    StringStartsWith,
    /// `gleam_value gleam_rt_string_drop_prefix(gleam_value, gleam_value)`
    StringDropPrefix,
    /// `gleam_value gleam_rt_echo(gleam_value header, gleam_value text)`
    Echo,
    /// `gleam_value gleam_rt_inspect(gleam_value, const gleam_type_desc *)`
    Inspect,
    /// `gleam_value gleam_rt_int_add(gleam_value, gleam_value)`, and the
    /// other `Int` operations' slow paths (borrowed arguments, owned result).
    IntAdd,
    IntSub,
    IntMul,
    IntDiv,
    IntRem,
    /// `gleam_value gleam_rt_int_negate(gleam_value)`
    IntNegate,
    /// `int64_t gleam_rt_int_compare(gleam_value, gleam_value)`: -1, 0 or 1.
    IntCompare,
    /// `int64_t gleam_rt_int_size(gleam_value)`: a bit array segment size.
    IntSize,
    /// `uint64_t gleam_rt_int_low64(gleam_value)`: the low 64 bits of the
    /// two's complement.
    IntLow64,
    /// `noreturn void gleam_rt_panic(uint32_t kind, const char *module,
    /// size_t module_length, const char *function, size_t function_length,
    /// uint32_t line, gleam_value message_or_0)`
    Panic,
    /// `preserve_all void gleam_rt_stack_check(void)`: reports a stack
    /// overflow, or lets another process run (see "Stack checks" in the
    /// design document). It preserves all registers, so that calling it
    /// costs the fast path nothing.
    StackCheck,
    /// `ptr @llvm.stacksave.p0()`: the stack pointer.
    StackSave,
}

impl RuntimeFunction {
    fn name(self) -> &'static str {
        match self {
            RuntimeFunction::Alloc => "gleam_rt_alloc",
            RuntimeFunction::Free => "gleam_rt_free",
            RuntimeFunction::Reset => "gleam_rt_reset",
            RuntimeFunction::ResetUnique => "gleam_rt_reset_unique",
            RuntimeFunction::Eq => "gleam_rt_eq",
            RuntimeFunction::StringEq => "gleam_rt_string_eq",
            RuntimeFunction::StringConcat => "gleam_rt_string_concat",
            RuntimeFunction::StringStartsWith => "gleam_rt_string_starts_with",
            RuntimeFunction::StringDropPrefix => "gleam_rt_string_drop_prefix",
            RuntimeFunction::Echo => "gleam_rt_echo",
            RuntimeFunction::Inspect => "gleam_rt_inspect",
            RuntimeFunction::IntAdd => "gleam_rt_int_add",
            RuntimeFunction::IntSub => "gleam_rt_int_sub",
            RuntimeFunction::IntMul => "gleam_rt_int_mul",
            RuntimeFunction::IntDiv => "gleam_rt_int_div",
            RuntimeFunction::IntRem => "gleam_rt_int_rem",
            RuntimeFunction::IntNegate => "gleam_rt_int_negate",
            RuntimeFunction::IntCompare => "gleam_rt_int_compare",
            RuntimeFunction::IntSize => "gleam_rt_int_size",
            RuntimeFunction::IntLow64 => "gleam_rt_int_low64",
            RuntimeFunction::Panic => "gleam_rt_panic",
            RuntimeFunction::StackCheck => "gleam_rt_stack_check",
            RuntimeFunction::StackSave => "llvm.stacksave.p0",
        }
    }

    pub(crate) fn call_conv(self) -> CallConv {
        match self {
            RuntimeFunction::StackCheck => CallConv::PRESERVE_ALLCC,
            _ => CallConv::CCC,
        }
    }

    fn signature(self) -> (Type, Vec<Type>) {
        match self {
            RuntimeFunction::Alloc => (Type::PTR, vec![Type::I64]),
            RuntimeFunction::Free => (Type::VOID, vec![Type::I64]),
            RuntimeFunction::Eq
            | RuntimeFunction::StringEq
            | RuntimeFunction::StringConcat
            | RuntimeFunction::StringStartsWith
            | RuntimeFunction::StringDropPrefix
            | RuntimeFunction::Echo
            | RuntimeFunction::IntAdd
            | RuntimeFunction::IntSub
            | RuntimeFunction::IntMul
            | RuntimeFunction::IntDiv
            | RuntimeFunction::IntRem
            | RuntimeFunction::IntCompare
            | RuntimeFunction::Reset
            | RuntimeFunction::ResetUnique => (Type::I64, vec![Type::I64, Type::I64]),
            RuntimeFunction::IntNegate | RuntimeFunction::IntSize | RuntimeFunction::IntLow64 => {
                (Type::I64, vec![Type::I64])
            }
            RuntimeFunction::Inspect => (Type::I64, vec![Type::I64, Type::PTR]),
            RuntimeFunction::StackCheck => (Type::VOID, vec![]),
            RuntimeFunction::StackSave => (Type::PTR, vec![]),
            RuntimeFunction::Panic => (
                Type::VOID,
                vec![
                    Type::I32,
                    Type::PTR,
                    Type::I64,
                    Type::PTR,
                    Type::I64,
                    Type::I32,
                    Type::I64,
                ],
            ),
        }
    }
}

/// A function the codegen can call: its index and type.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Callee {
    pub function: FunctionIndex,
    pub ty: Type,
}

/// A static closure whose code function still has to be defined.
struct PendingClosureCode {
    code: FunctionIndex,
    target: Callee,
    arity: u32,
}

/// Module-wide codegen state: declarations and static data, created on
/// demand and deduplicated.
pub(crate) struct State<'m> {
    pub module: &'m nir::Module,
    /// Gleam functions, defined here or declared.
    functions: HashMap<nir::Symbol, Callee>,
    /// Linkage of the functions this module defines.
    defined: HashMap<nir::Symbol, nir::Linkage>,
    /// C externals.
    externals: HashMap<nir::Symbol, Callee>,
    runtime: HashMap<RuntimeFunction, Callee>,
    /// Words of string literals.
    strings: HashMap<EcoString, Constant>,
    /// Words of float literals, by their bits.
    floats: HashMap<u64, Constant>,
    /// Words of big `Int` literals.
    big_ints: HashMap<BigInt, Constant>,
    /// Pointers to private byte arrays (module and function names).
    bytes: HashMap<Vec<u8>, Constant>,
    /// Words of static closures.
    closures: HashMap<nir::Symbol, Constant>,
    pending_closure_codes: Vec<PendingClosureCode>,
    /// This module's constants, by symbol.
    local_constants: HashMap<nir::Symbol, &'m nir::Constant>,
    /// Words of this module's constants, once computed.
    constant_words: HashMap<nir::Symbol, Constant>,
    /// Constants whose word is being computed, to report cycles.
    constants_in_progress: Vec<nir::Symbol>,
    /// Other modules' constant globals.
    external_constants: HashMap<nir::Symbol, VariableIndex>,
    runtime_variables: HashMap<RuntimeVariable, VariableIndex>,
    /// Pointers to type descriptors.
    type_descs: HashMap<nir::TypeDesc, Constant>,
    /// Custom type descriptor globals, defined here or declared.
    custom_type_descs: HashMap<nir::Symbol, VariableIndex>,
    /// For unique names of private globals.
    next_private: u32,
    /// The module's debug info, unless it has none.
    debug: Option<debug::DebugInfo>,
}

impl<'m> State<'m> {
    fn new(module: &'m nir::Module) -> Self {
        State {
            module,
            functions: HashMap::new(),
            defined: module
                .functions
                .iter()
                .map(|f| (f.symbol.clone(), f.linkage))
                .collect(),
            externals: HashMap::new(),
            runtime: HashMap::new(),
            strings: HashMap::new(),
            floats: HashMap::new(),
            big_ints: HashMap::new(),
            bytes: HashMap::new(),
            closures: HashMap::new(),
            pending_closure_codes: Vec::new(),
            local_constants: module
                .constants
                .iter()
                .map(|c| (c.symbol.clone(), c))
                .collect(),
            constant_words: HashMap::new(),
            constants_in_progress: Vec::new(),
            external_constants: HashMap::new(),
            runtime_variables: HashMap::new(),
            type_descs: HashMap::new(),
            custom_type_descs: HashMap::new(),
            next_private: 0,
            debug: None,
        }
    }

    /// Declares every function the module defines, so bodies can call each
    /// other in any order.
    fn declare_functions(&mut self, b: &mut Builder) {
        for function in &self.module.functions {
            let callee = self.gleam_function(b, &function.symbol, function.params.len());
            if function.linkage == nir::Linkage::Private {
                callee.function.set_linkage(Linkage::Internal, b);
            }
        }
    }

    /// The Gleam function `symbol` taking `arity` arguments, declared if this
    /// module does not define it yet.
    pub fn gleam_function(
        &mut self,
        b: &mut Builder,
        symbol: &nir::Symbol,
        arity: usize,
    ) -> Callee {
        if let Some(callee) = self.functions.get(symbol) {
            return *callee;
        }
        let params = vec![Type::I64; arity];
        let ty = b.fn_type(Type::I64, &params, TypeFunctionKind::Normal);
        let function = add_function(b, symbol, ty);
        function.set_call_conv(CallConv::TAILCC, b);
        set_function_attributes(b, function, &[Attribute::Nounwind]);
        let callee = Callee { function, ty };
        let _ = self.functions.insert(symbol.clone(), callee);
        callee
    }

    /// The C external `symbol`, taking `arity` `i64` arguments.
    pub fn external(&mut self, b: &mut Builder, symbol: &nir::Symbol, arity: usize) -> Callee {
        if let Some(callee) = self.externals.get(symbol) {
            return *callee;
        }
        let params = vec![Type::I64; arity];
        let ty = b.fn_type(Type::I64, &params, TypeFunctionKind::Normal);
        let function = add_function(b, symbol, ty);
        let callee = Callee { function, ty };
        let _ = self.externals.insert(symbol.clone(), callee);
        callee
    }

    pub fn runtime(&mut self, b: &mut Builder, which: RuntimeFunction) -> Callee {
        if let Some(callee) = self.runtime.get(&which) {
            return *callee;
        }
        let (ret, params) = which.signature();
        let ty = b.fn_type(ret, &params, TypeFunctionKind::Normal);
        let function = add_function(b, which.name(), ty);
        let attributes: &[Attribute] = match which {
            RuntimeFunction::Panic => &[Attribute::Noreturn, Attribute::Nounwind, Attribute::Cold],
            RuntimeFunction::StackCheck => &[Attribute::Nounwind, Attribute::Cold],
            // An intrinsic: LLVM gives it its attributes.
            RuntimeFunction::StackSave => &[],
            _ => &[Attribute::Nounwind],
        };
        set_function_attributes(b, function, attributes);
        function.set_call_conv(which.call_conv(), b);
        let callee = Callee { function, ty };
        let _ = self.runtime.insert(which, callee);
        callee
    }

    fn private_name(&mut self, kind: &str) -> String {
        let n = self.next_private;
        self.next_private += 1;
        format!("{}${kind}{n}", self.module.name)
    }

    /// A private constant global of type `ty` initialised to `init`, aligned
    /// to 8 bytes.
    fn private_global(
        &mut self,
        b: &mut Builder,
        kind: &str,
        ty: Type,
        init: Constant,
    ) -> Constant {
        let name = self.private_name(kind);
        let name = b.strtab_string(name.as_bytes());
        let variable = b.add_variable(name, ty, AddrSpace::DEFAULT);
        variable.set_initializer(init, b);
        variable.set_mutability(Mutability::Constant, b);
        variable.set_alignment(Alignment::from_byte_units(8), b);
        let global = variable.ptr_const(b).global;
        global.set_linkage(Linkage::Private, b);
        global.set_unnamed_addr(UnnamedAddr::UnnamedAddr, b);
        variable.to_const(b)
    }

    /// The word of a static object: its address as an `i64`.
    fn word_of(b: &mut Builder, pointer: Constant) -> Constant {
        b.cast_const(ConstantTag::Ptrtoint, pointer, Type::I64)
    }

    /// The word of the static `String` object holding `text`.
    pub fn string(&mut self, b: &mut Builder, text: &EcoString) -> Constant {
        if let Some(word) = self.strings.get(text) {
            return *word;
        }
        let mut bytes = text.as_bytes().to_vec();
        bytes.push(0);
        let data_string = b.string(&bytes);
        let data = b.string_const(data_string);
        let data_type = data.type_of(b);
        let ty = b.struct_type(
            TypeStructureKind::Normal,
            &[Type::I64, Type::I64, data_type],
        );
        let header = b.int_const(Type::I64, header_word(0, 0, KIND_STRING, 0));
        let length = b.int_const(Type::I64, text.len() as u64);
        let init = b.struct_const(ty, &[header, length, data]);
        let global = self.private_global(b, "string", ty, init);
        let word = Self::word_of(b, global);
        let _ = self.strings.insert(text.clone(), word);
        word
    }

    /// The word of the static `Float` object holding `x`.
    pub fn float(&mut self, b: &mut Builder, x: f64) -> Constant {
        if let Some(word) = self.floats.get(&x.to_bits()) {
            return *word;
        }
        let ty = b.struct_type(TypeStructureKind::Normal, &[Type::I64, Type::DOUBLE]);
        let header = b.int_const(Type::I64, header_word(0, 0, KIND_FLOAT, 0));
        let value = b.double_const(x);
        let init = b.struct_const(ty, &[header, value]);
        let global = self.private_global(b, "float", ty, init);
        let word = Self::word_of(b, global);
        let _ = self.floats.insert(x.to_bits(), word);
        word
    }

    /// The word of the static `BIGINT` object holding `n`, which is outside
    /// the fixnum range: header (tag 1 when negative), limb count, then the
    /// magnitude's 64-bit limbs, least significant first.
    pub fn big_int(&mut self, b: &mut Builder, n: &BigInt) -> Constant {
        if let Some(word) = self.big_ints.get(n) {
            return *word;
        }
        let limbs = n.magnitude().to_u64_digits();
        let negative = n.sign() == Sign::Minus;
        let mut words = vec![
            b.int_const(Type::I64, header_word(0, negative as u32, KIND_INT, 0)),
            b.int_const(Type::I64, limbs.len() as u64),
        ];
        for limb in limbs {
            words.push(b.int_const(Type::I64, limb));
        }
        let ty = b.array_type(words.len() as u64, Type::I64);
        let init = b.array_const(ty, &words);
        let global = self.private_global(b, "int", ty, init);
        let word = Self::word_of(b, global);
        let _ = self.big_ints.insert(n.clone(), word);
        word
    }

    /// A pointer to private constant bytes (followed by a NUL byte).
    pub fn bytes(&mut self, b: &mut Builder, bytes: &[u8]) -> Constant {
        if let Some(pointer) = self.bytes.get(bytes) {
            return *pointer;
        }
        let mut data = bytes.to_vec();
        data.push(0);
        let data_string = b.string(&data);
        let init = b.string_const(data_string);
        let ty = init.type_of(b);
        let pointer = self.private_global(b, "name", ty, init);
        let _ = self.bytes.insert(bytes.to_vec(), pointer);
        pointer
    }

    /// The word of the static closure of the Gleam function `symbol`.
    pub fn closure(&mut self, b: &mut Builder, symbol: &nir::Symbol, arity: u32) -> Constant {
        if let Some(word) = self.closures.get(symbol) {
            return *word;
        }
        let target = self.gleam_function(b, symbol, arity as usize);
        // Private functions can only be referred to from their own module.
        let linkage = match self.defined.get(symbol) {
            Some(nir::Linkage::Private) => Linkage::Internal,
            _ => Linkage::LinkonceOdr,
        };

        // The closure, then the arguments.
        let params = vec![Type::I64; arity as usize + 1];
        let code_type = b.fn_type(Type::I64, &params, TypeFunctionKind::Normal);
        let code = add_function(b, &format!("{symbol}$code"), code_type);
        code.set_call_conv(CallConv::TAILCC, b);
        code.set_linkage(linkage, b);
        set_function_attributes(b, code, &[Attribute::Nounwind]);

        let ty = b.struct_type(TypeStructureKind::Normal, &[Type::I64, Type::PTR]);
        let header = b.int_const(Type::I64, header_word(0, 0, KIND_CLOSURE, 0));
        let code_pointer = code.to_const(b);
        let init = b.struct_const(ty, &[header, code_pointer]);
        let name = b.strtab_string(format!("{symbol}$closure").as_bytes());
        let variable = b.add_variable(name, ty, AddrSpace::DEFAULT);
        variable.set_initializer(init, b);
        variable.set_mutability(Mutability::Constant, b);
        variable.set_alignment(Alignment::from_byte_units(8), b);
        variable.ptr_const(b).global.set_linkage(linkage, b);
        let pointer = variable.to_const(b);
        let word = Self::word_of(b, pointer);

        self.pending_closure_codes.push(PendingClosureCode {
            code,
            target,
            arity,
        });
        let _ = self.closures.insert(symbol.clone(), word);
        word
    }

    /// Defines the code of every static closure: it ignores the closure
    /// argument (static, so there is nothing to drop) and tail calls the
    /// function.
    fn define_closure_codes(&mut self, b: &mut Builder) {
        for pending in std::mem::take(&mut self.pending_closure_codes) {
            let target_value = pending.target.function.to_value(b);
            let mut wip = start_body(b, pending.code, true);
            let args: Vec<_> = (1..=pending.arity).map(|i| wip.arg(i)).collect();
            let result = wip.call(
                FunctionInstructionCallKind::Tail,
                CallConv::TAILCC,
                FunctionAttributes::NONE,
                pending.target.ty,
                target_value,
                &args,
                b"",
            );
            let _ = wip.ret(result);
            wip.finish();
            wip.deinit();
        }
    }

    /// Defines the constant globals of the module.
    fn define_constants(&mut self, b: &mut Builder) {
        for constant in &self.module.constants {
            let word = self.local_constant_word(b, &constant.symbol);
            let name = b.strtab_string(constant.symbol.as_bytes());
            let variable = b.add_variable(name, Type::I64, AddrSpace::DEFAULT);
            variable.set_initializer(word, b);
            variable.set_mutability(Mutability::Constant, b);
            variable.set_alignment(Alignment::from_byte_units(8), b);
            if constant.linkage == nir::Linkage::Private {
                variable
                    .ptr_const(b)
                    .global
                    .set_linkage(Linkage::Internal, b);
            }
        }
    }

    /// Whether this module defines the constant `symbol`.
    pub fn is_local_constant(&self, symbol: &nir::Symbol) -> bool {
        self.local_constants.contains_key(symbol)
    }

    /// The word of this module's constant `symbol`.
    pub fn local_constant_word(&mut self, b: &mut Builder, symbol: &nir::Symbol) -> Constant {
        if let Some(word) = self.constant_words.get(symbol) {
            return *word;
        }
        let constant = *self
            .local_constants
            .get(symbol)
            .unwrap_or_else(|| panic!("constant {symbol} is not defined in {}", self.module.name));
        if self.constants_in_progress.contains(symbol) {
            panic!("constant {symbol} refers to itself");
        }
        self.constants_in_progress.push(symbol.clone());
        let word = self.constant_value(b, &constant.value);
        let _ = self.constants_in_progress.pop();
        let _ = self.constant_words.insert(symbol.clone(), word);
        word
    }

    /// The word of a constant value, creating static objects as needed.
    fn constant_value(&mut self, b: &mut Builder, value: &nir::ConstantValue) -> Constant {
        match value {
            nir::ConstantValue::Int(n) => b.int_const(Type::I64, fixnum(*n)),
            nir::ConstantValue::BigInt(n) => self.big_int(b, n),
            nir::ConstantValue::Float(x) => self.float(b, *x),
            nir::ConstantValue::String(text) => self.string(b, text),
            nir::ConstantValue::Nullary { tag } => b.int_const(Type::I64, immediate(*tag)),
            nir::ConstantValue::Object { tag, fields, raw } => {
                let (kind, _) = fields_object(*raw, fields.len());
                let header = header_word(0, *tag, kind, fields.len());
                let mut words = vec![b.int_const(Type::I64, header)];
                for (index, field) in fields.iter().enumerate() {
                    let word = match field {
                        nir::ConstantValue::Float(x) if nir::is_raw(*raw, index as u32) => {
                            b.int_const(Type::I64, x.to_bits())
                        }
                        _ if nir::is_raw(*raw, index as u32) => {
                            panic!("raw field {index} of a constant is not a Float")
                        }
                        _ => self.constant_value(b, field),
                    };
                    words.push(word);
                }
                if *raw != 0 {
                    words.push(b.int_const(Type::I64, *raw));
                }
                let ty = b.array_type(words.len() as u64, Type::I64);
                let init = b.array_const(ty, &words);
                let global = self.private_global(b, "object", ty, init);
                Self::word_of(b, global)
            }
            nir::ConstantValue::FunctionRef { symbol, arity } => self.closure(b, symbol, *arity),
            nir::ConstantValue::ConstantRef(symbol) => {
                if !self.is_local_constant(symbol) {
                    panic!(
                        "constant {symbol} is not defined in module {}: a constant can only \
                         refer to constants of its own module (lowering must inline the \
                         values of other modules' constants)",
                        self.module.name
                    );
                }
                self.local_constant_word(b, symbol)
            }
            nir::ConstantValue::BitArray { bytes, size } => self.bits_constant(b, bytes, *size),
        }
    }

    /// The runtime's global variable `which`, declared.
    pub fn runtime_variable(&mut self, b: &mut Builder, which: RuntimeVariable) -> Constant {
        if let Some(variable) = self.runtime_variables.get(&which) {
            return variable.to_const(b);
        }
        let name = match which {
            RuntimeVariable::ProcessMask => "gleam_rt_process_mask",
            RuntimeVariable::ProcessBase => "gleam_rt_process_base",
        };
        let name = b.strtab_string(name.as_bytes());
        let variable = b.add_variable(name, Type::I64, AddrSpace::DEFAULT);
        variable.set_mutability(Mutability::Constant, b);
        variable.set_alignment(Alignment::from_byte_units(8), b);
        let _ = self.runtime_variables.insert(which, variable);
        variable.to_const(b)
    }

    /// The global of another module's constant `symbol`.
    pub fn external_constant(&mut self, b: &mut Builder, symbol: &nir::Symbol) -> Constant {
        if let Some(variable) = self.external_constants.get(symbol) {
            return variable.to_const(b);
        }
        let name = b.strtab_string(symbol.as_bytes());
        let variable = b.add_variable(name, Type::I64, AddrSpace::DEFAULT);
        variable.set_mutability(Mutability::Constant, b);
        variable.set_alignment(Alignment::from_byte_units(8), b);
        let _ = self.external_constants.insert(symbol.clone(), variable);
        variable.to_const(b)
    }
}
