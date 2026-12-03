//! Functions under construction: `WipFunction` (Builder.zig 6452-8306).
//!
//! Ported from the Zig compiler's `lib/std/zig/llvm/Builder.zig` (Zig 0.17.1),
//! https://codeberg.org/ziglang/zig, MIT licensed. See `UPSTREAM.md`.

use super::*;

use indexmap::IndexMap;

use crate::intern::{ExtraData, ExtraDataTrail, ExtraDataTrailResult, ExtraWord};

/// `WipFunction`: a function body under construction. Instructions are
/// appended at the cursor; `finish` moves the result into the builder's
/// `Function`.
#[derive(Debug)]
pub struct WipFunction<'a> {
    pub builder: &'a mut Builder,
    pub function: FunctionIndex,
    pub prev_debug_location: DebugLocation,
    pub debug_location: DebugLocation,
    pub cursor: WipFunctionCursor,
    pub blocks: Vec<WipFunctionBlock>,
    pub instructions: Vec<WipFunctionInstruction>,
    pub names: Vec<String>,
    pub strip: bool,
    pub debug_locations: IndexMap<FunctionInstructionIndex, DebugLocation>,
    pub debug_values: IndexMap<FunctionInstructionIndex, ()>,
    pub extra: Vec<u32>,
}

/// `WipFunction.Cursor`: the block being appended to and the position of the
/// next instruction within it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct WipFunctionCursor {
    pub block: WipFunctionBlockIndex,
    /// Zig default: `0`.
    pub instruction: u32,
}

/// `WipFunction.Block`.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WipFunctionBlock {
    pub name: String,
    pub incoming: u32,
    /// Zig default: `0`.
    pub branches: u32,
    pub instructions: Vec<FunctionInstructionIndex>,
}

/// `WipFunction.Block.Index`: an index into `WipFunction.blocks` (and, after
/// `finish`, into `Function.blocks`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(transparent)]
pub struct WipFunctionBlockIndex(pub u32);

impl WipFunctionBlockIndex {
    pub const ENTRY: WipFunctionBlockIndex = WipFunctionBlockIndex(0);

    // zig: Builder.zig:6478 ptr
    pub fn ptr<'w>(self, wip: &'w mut WipFunction<'_>) -> &'w mut WipFunctionBlock {
        &mut wip.blocks[self.0 as usize]
    }

    // zig: Builder.zig:6482 ptrConst
    pub fn ptr_const<'w>(self, wip: &'w WipFunction<'_>) -> &'w WipFunctionBlock {
        &wip.blocks[self.0 as usize]
    }

    // zig: Builder.zig:6486 toInst
    pub fn to_inst(self, function: &Function) -> FunctionInstructionIndex {
        function.blocks[self.0 as usize].instruction
    }
}

crate::impl_packed_newtype!(WipFunctionBlockIndex => 32);
crate::impl_extra_word_newtype!(WipFunctionBlockIndex);

/// `WipFunction.Instruction`.
pub type WipFunctionInstruction = FunctionInstruction;

/// The anonymous `options` parameter of `WipFunction.init`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct WipFunctionInitOptions {
    pub function: FunctionIndex,
    pub strip: bool,
}

crate::zig_enum! {
    /// The anonymous `weights` parameter of `WipFunction.brCond`.
    pub enum WipFunctionBrCondWeights: u8, bits = 2 {
        None = 0 => "none",
        Unpredictable = 1 => "unpredictable",
        ThenLikely = 2 => "then_likely",
        ElseLikely = 3 => "else_likely",
    }
}

/// `WipFunction.WipSwitch`: a `switch` instruction whose cases are being added.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct WipFunctionWipSwitch {
    pub index: u32,
    pub instruction: FunctionInstructionIndex,
}

impl WipFunctionWipSwitch {
    pub fn add_case(
        &mut self,
        val: Constant,
        dest: WipFunctionBlockIndex,
        wip: &mut WipFunction<'_>,
    ) {
        todo!("port: Builder.zig:6611 addCase")
    }

    // zig: Builder.zig:6626 finish
    pub fn finish(self, wip: &mut WipFunction<'_>) {
        let instruction = &wip.instructions[self.instruction.0 as usize];
        let extra = wip.extra_data::<FunctionInstructionSwitch>(instruction.data);
        assert!(self.index == extra.cases_len);
    }
}

/// `WipFunction.WipPhi`: a `phi` instruction whose incoming values are set by
/// `finish`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct WipFunctionWipPhi {
    pub block: WipFunctionBlockIndex,
    pub instruction: FunctionInstructionIndex,
}

impl WipFunctionWipPhi {
    // zig: Builder.zig:7257 toValue
    pub fn to_value(self) -> Value {
        self.instruction.to_value()
    }

    pub fn finish(
        self,
        vals: &[Value],
        blocks: &[WipFunctionBlockIndex],
        wip: &mut WipFunction<'_>,
    ) {
        todo!("port: Builder.zig:7261 finish")
    }
}

/// `WipFunction.ExtraDataTrail`: the variable-length data after an extra
/// struct in `WipFunction.extra`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct WipFunctionExtraDataTrail {
    pub index: FunctionInstructionExtraIndex,
}

impl WipFunctionExtraDataTrail {
    /// The next `len` words, writable in place (convert with [`ExtraWord`]).
    // zig: Builder.zig:8249 nextMut
    pub fn next_mut<'w>(&mut self, len: u32, wip: &'w mut WipFunction<'_>) -> &'w mut [u32] {
        let mut trail = ExtraDataTrail { index: self.index };
        let items = trail.next_mut(len, &mut wip.extra);
        self.index = trail.index;
        items
    }

    // zig: Builder.zig:8255 next
    pub fn next<T: ExtraWord>(&mut self, len: u32, wip: &WipFunction<'_>) -> Vec<T> {
        let mut trail = ExtraDataTrail { index: self.index };
        let items = trail.next(len, &wip.extra);
        self.index = trail.index;
        items
    }
}

impl<'a> WipFunction<'a> {
    pub fn init(builder: &'a mut Builder, options: WipFunctionInitOptions) -> WipFunction<'a> {
        todo!("port: Builder.zig:6494 init")
    }

    // zig: Builder.zig:6530 arg
    pub fn arg(&self, index: u32) -> Value {
        let argument = &self.instructions[index as usize];
        assert!(argument.tag == FunctionInstructionTag::Arg);
        assert!(argument.data == index);

        let argument_index = FunctionInstructionIndex(index);
        argument_index.to_value()
    }

    pub fn block(&mut self, incoming: u32, name: &[u8]) -> WipFunctionBlockIndex {
        todo!("port: Builder.zig:6539 block")
    }

    pub fn ret(&mut self, val: Value) -> FunctionInstructionIndex {
        todo!("port: Builder.zig:6552 ret")
    }

    pub fn ret_void(&mut self) -> FunctionInstructionIndex {
        todo!("port: Builder.zig:6558 retVoid")
    }

    pub fn br(&mut self, dest: WipFunctionBlockIndex) -> FunctionInstructionIndex {
        todo!("port: Builder.zig:6563 br")
    }

    pub fn br_cond(
        &mut self,
        cond: Value,
        then: WipFunctionBlockIndex,
        else_: WipFunctionBlockIndex,
        weights: WipFunctionBrCondWeights,
    ) -> FunctionInstructionIndex {
        todo!("port: Builder.zig:6570 brCond")
    }

    pub fn switch(
        &mut self,
        val: Value,
        default: WipFunctionBlockIndex,
        cases_len: u32,
        weights: FunctionInstructionBrCondWeights,
    ) -> WipFunctionWipSwitch {
        todo!("port: Builder.zig:6633 switch")
    }

    pub fn indirectbr(
        &mut self,
        addr: Value,
        targets: &[WipFunctionBlockIndex],
    ) -> FunctionInstructionIndex {
        todo!("port: Builder.zig:6655 indirectbr")
    }

    pub fn unreachable(&mut self) -> FunctionInstructionIndex {
        todo!("port: Builder.zig:6673 unreachable")
    }

    pub fn un(&mut self, tag: FunctionInstructionTag, val: Value, name: &[u8]) -> Value {
        todo!("port: Builder.zig:6678 un")
    }

    // zig: Builder.zig:6695 not
    pub fn not(&mut self, val: Value, name: &[u8]) -> Value {
        let ty = val.type_of_wip(self);
        let scalar_ty = ty.scalar_type(self.builder);
        let minus_one = self.builder.int_const(scalar_ty, -1);
        let all_ones = self.builder.splat_value(ty, minus_one);
        self.bin(FunctionInstructionTag::Xor, val, all_ones, name)
    }

    // zig: Builder.zig:6704 neg
    pub fn neg(&mut self, val: Value, name: &[u8]) -> Value {
        let ty = val.type_of_wip(self);
        let zero = self.builder.zero_init_value(ty);
        self.bin(FunctionInstructionTag::Sub, zero, val, name)
    }

    pub fn bin(
        &mut self,
        tag: FunctionInstructionTag,
        lhs: Value,
        rhs: Value,
        name: &[u8],
    ) -> Value {
        todo!("port: Builder.zig:6708 bin")
    }

    pub fn extract_element(&mut self, val: Value, index: Value, name: &[u8]) -> Value {
        todo!("port: Builder.zig:6762 extractElement")
    }

    pub fn insert_element(&mut self, val: Value, elem: Value, index: Value, name: &[u8]) -> Value {
        todo!("port: Builder.zig:6781 insertElement")
    }

    pub fn shuffle_vector(&mut self, lhs: Value, rhs: Value, mask: Value, name: &[u8]) -> Value {
        todo!("port: Builder.zig:6802 shuffleVector")
    }

    // zig: Builder.zig:6824 splatVector
    pub fn splat_vector(&mut self, ty: Type, elem: Value, name: &[u8]) -> Value {
        let scalar_ty = ty.change_length(1, self.builder);
        let mask_ty = ty.change_scalar(Type::I32, self.builder);
        let poison = self.builder.poison_value(scalar_ty);
        let mask = self.builder.splat_value(mask_ty, Constant::ZERO);
        let scalar = self.insert_element(poison, elem, Value::ZERO, name);
        self.shuffle_vector(scalar, poison, mask, name)
    }

    pub fn extract_value(&mut self, val: Value, indices: &[u32], name: &[u8]) -> Value {
        todo!("port: Builder.zig:6838 extractValue")
    }

    pub fn insert_value(&mut self, val: Value, elem: Value, indices: &[u32], name: &[u8]) -> Value {
        todo!("port: Builder.zig:6858 insertValue")
    }

    // zig: Builder.zig:6880 buildAggregate
    pub fn build_aggregate(&mut self, ty: Type, elems: &[Value], name: &[u8]) -> Value {
        assert!(ty.aggregate_len(self.builder) == elems.len());
        let mut cur = self.builder.poison_value(ty);
        for (index, &elem) in elems.iter().enumerate() {
            cur = self.insert_value(cur, elem, &[u32::try_from(index).unwrap()], name);
        }
        cur
    }

    #[allow(clippy::too_many_arguments)]
    pub fn alloca(
        &mut self,
        kind: FunctionInstructionAllocaKind,
        ty: Type,
        len: Value,
        alignment: Alignment,
        addr_space: AddrSpace,
        name: &[u8],
    ) -> Value {
        todo!("port: Builder.zig:6893 alloca")
    }

    /// Upstream passes an `undefined` sync scope to `loadAtomic`; it is
    /// replaced by `.system` there because the ordering is `.none`, so any
    /// value works. The port passes `.system`.
    // zig: Builder.zig:6922 load
    pub fn load(
        &mut self,
        access_kind: MemoryAccessKind,
        ty: Type,
        ptr: Value,
        alignment: Alignment,
        name: &[u8],
    ) -> Value {
        self.load_atomic(
            access_kind,
            ty,
            ptr,
            SyncScope::System,
            AtomicOrdering::None,
            alignment,
            name,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn load_atomic(
        &mut self,
        access_kind: MemoryAccessKind,
        ty: Type,
        ptr: Value,
        sync_scope: SyncScope,
        ordering: AtomicOrdering,
        alignment: Alignment,
        name: &[u8],
    ) -> Value {
        todo!("port: Builder.zig:6933 loadAtomic")
    }

    /// Upstream passes an `undefined` sync scope to `storeAtomic`; it is
    /// replaced by `.system` there because the ordering is `.none`, so any
    /// value works. The port passes `.system`.
    // zig: Builder.zig:6967 store
    pub fn store(
        &mut self,
        kind: MemoryAccessKind,
        val: Value,
        ptr: Value,
        alignment: Alignment,
    ) -> FunctionInstructionIndex {
        self.store_atomic(
            kind,
            val,
            ptr,
            SyncScope::System,
            AtomicOrdering::None,
            alignment,
        )
    }

    pub fn store_atomic(
        &mut self,
        access_kind: MemoryAccessKind,
        val: Value,
        ptr: Value,
        sync_scope: SyncScope,
        ordering: AtomicOrdering,
        alignment: Alignment,
    ) -> FunctionInstructionIndex {
        todo!("port: Builder.zig:6977 storeAtomic")
    }

    pub fn fence(
        &mut self,
        sync_scope: SyncScope,
        ordering: AtomicOrdering,
    ) -> FunctionInstructionIndex {
        todo!("port: Builder.zig:7010 fence")
    }

    #[allow(clippy::too_many_arguments)]
    pub fn cmpxchg(
        &mut self,
        kind: FunctionInstructionCmpXchgKind,
        access_kind: MemoryAccessKind,
        ptr: Value,
        cmp: Value,
        new: Value,
        sync_scope: SyncScope,
        success_ordering: AtomicOrdering,
        failure_ordering: AtomicOrdering,
        alignment: Alignment,
        name: &[u8],
    ) -> Value {
        todo!("port: Builder.zig:7027 cmpxchg")
    }

    #[allow(clippy::too_many_arguments)]
    pub fn atomicrmw(
        &mut self,
        access_kind: MemoryAccessKind,
        operation: FunctionInstructionAtomicRmwOperation,
        ptr: Value,
        val: Value,
        sync_scope: SyncScope,
        ordering: AtomicOrdering,
        alignment: Alignment,
        name: &[u8],
    ) -> Value {
        todo!("port: Builder.zig:7069 atomicrmw")
    }

    pub fn gep(
        &mut self,
        kind: FunctionInstructionGetElementPtrKind,
        ty: Type,
        base: Value,
        indices: &[Value],
        name: &[u8],
    ) -> Value {
        todo!("port: Builder.zig:7101 gep")
    }

    // zig: Builder.zig:7160 gepStruct
    pub fn gep_struct(&mut self, ty: Type, base: Value, index: usize, name: &[u8]) -> Value {
        assert!(ty.is_struct(self.builder));
        let index_value = self.builder.int_value(Type::I32, index);
        self.gep(
            FunctionInstructionGetElementPtrKind::Inbounds,
            ty,
            base,
            &[Value::ZERO, index_value],
            name,
        )
    }

    // zig: Builder.zig:7171 conv
    pub fn conv(
        &mut self,
        val_signedness: FunctionInstructionCastSignedness,
        val: Value,
        ty_signedness: FunctionInstructionCastSignedness,
        ty: Type,
        name: &[u8],
    ) -> Value {
        let val_ty = val.type_of_wip(self);
        if val_ty == ty {
            return val;
        }
        let tag = self
            .builder
            .conv_tag(val_signedness, val_ty, ty_signedness, ty);
        self.cast(tag, val, ty, name)
    }

    pub fn cast(
        &mut self,
        tag: FunctionInstructionTag,
        val: Value,
        ty: Type,
        name: &[u8],
    ) -> Value {
        todo!("port: Builder.zig:7184 cast")
    }

    /// Selects the `icmp <cond>` tag by name, like upstream's
    /// `@field(Instruction.Tag, "icmp " ++ @tagName(tag))`.
    // zig: Builder.zig:7223 icmp
    pub fn icmp(&mut self, cond: IntegerCondition, lhs: Value, rhs: Value, name: &[u8]) -> Value {
        let tag = wip_instruction_tag_named(&["icmp ", cond.name()].concat());
        self.cmp_tag(tag, lhs, rhs, name)
    }

    /// Selects the `fcmp [fast ]<cond>` tag by name, like upstream's
    /// `@field(Instruction.Tag, "fcmp " ++ ... ++ @tagName(cond_tag))`.
    // zig: Builder.zig:7235 fcmp
    pub fn fcmp(
        &mut self,
        fast: FastMathKind,
        cond: FloatCondition,
        lhs: Value,
        rhs: Value,
        name: &[u8],
    ) -> Value {
        let fast_prefix = match fast {
            FastMathKind::Normal => "",
            FastMathKind::Fast => "fast ",
        };
        let tag = wip_instruction_tag_named(&["fcmp ", fast_prefix, cond.name()].concat());
        self.cmp_tag(tag, lhs, rhs, name)
    }

    // zig: Builder.zig:7277 phi
    pub fn phi(&mut self, ty: Type, name: &[u8]) -> WipFunctionWipPhi {
        self.phi_tag(FunctionInstructionTag::Phi, ty, name)
    }

    // zig: Builder.zig:7281 phiFast
    pub fn phi_fast(&mut self, ty: Type, name: &[u8]) -> WipFunctionWipPhi {
        self.phi_tag(FunctionInstructionTag::PhiFast, ty, name)
    }

    // zig: Builder.zig:7285 select
    pub fn select(
        &mut self,
        fast: FastMathKind,
        cond: Value,
        lhs: Value,
        rhs: Value,
        name: &[u8],
    ) -> Value {
        self.select_tag(
            match fast {
                FastMathKind::Normal => FunctionInstructionTag::Select,
                FastMathKind::Fast => FunctionInstructionTag::SelectFast,
            },
            cond,
            lhs,
            rhs,
            name,
        )
    }

    #[allow(clippy::too_many_arguments)]
    // zig: Builder.zig:7299 call
    pub fn call(
        &mut self,
        kind: FunctionInstructionCallKind,
        call_conv: CallConv,
        function_attributes: FunctionAttributes,
        ty: Type,
        callee: Value,
        args: &[Value],
        name: &[u8],
    ) -> Value {
        self.call_inner(
            kind,
            call_conv,
            function_attributes,
            ty,
            callee,
            args,
            name,
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn call_inner(
        &mut self,
        kind: FunctionInstructionCallKind,
        call_conv: CallConv,
        function_attributes: FunctionAttributes,
        ty: Type,
        callee: Value,
        args: &[Value],
        name: &[u8],
        has_op_bundle_cold: bool,
    ) -> Value {
        todo!("port: Builder.zig:7312 callInner")
    }

    #[allow(clippy::too_many_arguments)]
    // zig: Builder.zig:7359 callAsm
    pub fn call_asm(
        &mut self,
        function_attributes: FunctionAttributes,
        ty: Type,
        kind: ConstantAssemblyInfo,
        assembly: String,
        constraints: String,
        args: &[Value],
        name: &[u8],
    ) -> Value {
        let callee = self.builder.asm_value(ty, kind, assembly, constraints);
        self.call(
            FunctionInstructionCallKind::Normal,
            CallConv::DEFAULT,
            function_attributes,
            ty,
            callee,
            args,
            name,
        )
    }

    // zig: Builder.zig:7373 callIntrinsic
    pub fn call_intrinsic(
        &mut self,
        fast: FastMathKind,
        function_attributes: FunctionAttributes,
        id: Intrinsic,
        overload: &[Type],
        args: &[Value],
        name: &[u8],
    ) -> Value {
        let intrinsic = self.builder.get_intrinsic(id, overload);
        let ty = intrinsic.type_of(self.builder);
        let callee = intrinsic.to_value(self.builder);
        self.call(
            fast.to_call_kind(),
            CallConv::DEFAULT,
            function_attributes,
            ty,
            callee,
            args,
            name,
        )
    }

    // zig: Builder.zig:7394 callIntrinsicAssumeCold
    pub fn call_intrinsic_assume_cold(&mut self) -> Value {
        let intrinsic = self.builder.get_intrinsic(Intrinsic::Assume, &[]);
        let ty = intrinsic.type_of(self.builder);
        let callee = intrinsic.to_value(self.builder);
        let cond = self.builder.int_value(Type::I1, 1);
        self.call_inner(
            FunctionInstructionCallKind::Normal,
            CallConv::DEFAULT,
            FunctionAttributes::NONE,
            ty,
            callee,
            &[cond],
            b"",
            true,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn call_mem_cpy(
        &mut self,
        dst: Value,
        dst_align: Alignment,
        src: Value,
        src_align: Alignment,
        len: Value,
        kind: MemoryAccessKind,
        inline_: bool,
    ) -> FunctionInstructionIndex {
        todo!("port: Builder.zig:7408 callMemCpy")
    }

    pub fn call_mem_move(
        &mut self,
        dst: Value,
        dst_align: Alignment,
        src: Value,
        src_align: Alignment,
        len: Value,
        kind: MemoryAccessKind,
    ) -> FunctionInstructionIndex {
        todo!("port: Builder.zig:7439 callMemMove")
    }

    pub fn call_mem_set(
        &mut self,
        dst: Value,
        dst_align: Alignment,
        val: Value,
        len: Value,
        kind: MemoryAccessKind,
        inline_: bool,
    ) -> FunctionInstructionIndex {
        todo!("port: Builder.zig:7469 callMemSet")
    }

    pub fn va_arg(&mut self, list: Value, ty: Type, name: &[u8]) -> Value {
        todo!("port: Builder.zig:7493 vaArg")
    }

    pub fn debug_value(&mut self, value: Value) -> MetadataOptional {
        todo!("port: Builder.zig:7505 debugValue")
    }

    pub fn finish(&mut self) {
        todo!("port: Builder.zig:7519 finish")
    }

    /// Frees the function's working state (Zig then sets `self.* = undefined`).
    // zig: Builder.zig:8052 deinit
    pub fn deinit(&mut self) {
        self.extra = Vec::new();
        self.debug_values = IndexMap::new();
        self.debug_locations = IndexMap::new();
        self.names = Vec::new();
        self.instructions = Vec::new();
        for b in &mut self.blocks {
            b.instructions = Vec::new();
        }
        self.blocks = Vec::new();
    }

    pub(crate) fn cmp_tag(
        &mut self,
        tag: FunctionInstructionTag,
        lhs: Value,
        rhs: Value,
        name: &[u8],
    ) -> Value {
        todo!("port: Builder.zig:8063 cmpTag")
    }

    pub(crate) fn phi_tag(
        &mut self,
        tag: FunctionInstructionTag,
        ty: Type,
        name: &[u8],
    ) -> WipFunctionWipPhi {
        todo!("port: Builder.zig:8128 phiTag")
    }

    pub(crate) fn select_tag(
        &mut self,
        tag: FunctionInstructionTag,
        cond: Value,
        lhs: Value,
        rhs: Value,
        name: &[u8],
    ) -> Value {
        todo!("port: Builder.zig:8149 selectTag")
    }

    /// Reserves `extra` space for `count` `Extra` structs with `trail_len`
    /// trailing words each.
    // zig: Builder.zig:8176 ensureUnusedExtraCapacity
    pub(crate) fn ensure_unused_extra_capacity<Extra: ExtraData>(
        &mut self,
        count: usize,
        trail_len: usize,
    ) {
        self.extra.reserve(count * (Extra::LEN + trail_len));
    }

    pub(crate) fn add_inst(
        &mut self,
        name: Option<&[u8]>,
        instruction: WipFunctionInstruction,
    ) -> FunctionInstructionIndex {
        todo!("port: Builder.zig:8188 addInst")
    }

    /// Appends `extra` to `WipFunction.extra` field by field (u32 as is, index
    /// enums as their backing integer, packed structs bit-cast).
    // zig: Builder.zig:8221 addExtraAssumeCapacity
    pub(crate) fn add_extra_assume_capacity<T: ExtraData>(
        &mut self,
        extra: T,
    ) -> FunctionInstructionExtraIndex {
        crate::intern::add_extra(&mut self.extra, &extra)
    }

    // zig: Builder.zig:8267 extraDataTrail
    pub(crate) fn extra_data_trail<T: ExtraData>(
        &self,
        index: FunctionInstructionExtraIndex,
    ) -> ExtraDataTrailResult<T, WipFunctionExtraDataTrail> {
        let result = crate::intern::extra_data_trail::<T>(&self.extra, index);
        ExtraDataTrailResult {
            data: result.data,
            trail: WipFunctionExtraDataTrail {
                index: result.trail.index,
            },
        }
    }

    // zig: Builder.zig:8301 extraData
    pub(crate) fn extra_data<T: ExtraData>(&self, index: FunctionInstructionExtraIndex) -> T {
        self.extra_data_trail::<T>(index).data
    }
}

/// The `Function.Instruction.Tag` whose Zig tag text is `name` (the runtime
/// counterpart of upstream's comptime `@field(Instruction.Tag, name)`).
fn wip_instruction_tag_named(name: &str) -> FunctionInstructionTag {
    *FunctionInstructionTag::ALL
        .iter()
        .find(|tag| tag.name() == name)
        .unwrap_or_else(|| panic!("no instruction tag named {name:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instruction_tags_for_comparisons_exist() {
        for &cond in IntegerCondition::ALL {
            let name = ["icmp ", cond.name()].concat();
            assert_eq!(wip_instruction_tag_named(&name).name(), name);
        }
        for &cond in FloatCondition::ALL {
            for prefix in ["", "fast "] {
                let name = ["fcmp ", prefix, cond.name()].concat();
                assert_eq!(wip_instruction_tag_named(&name).name(), name);
            }
        }
    }

    #[test]
    fn block_index_entry_is_zero() {
        assert_eq!(WipFunctionBlockIndex::ENTRY, WipFunctionBlockIndex(0));
        assert_eq!(
            <WipFunctionBlockIndex as crate::packed::PackedField>::to_packed(
                WipFunctionBlockIndex(7)
            ),
            7
        );
        assert_eq!(
            <WipFunctionBlockIndex as ExtraWord>::from_word(9),
            WipFunctionBlockIndex(9)
        );
    }

    #[test]
    fn br_cond_weights_tags() {
        assert_eq!(
            WipFunctionBrCondWeights::from_raw(3),
            WipFunctionBrCondWeights::ElseLikely
        );
        assert_eq!(WipFunctionBrCondWeights::ThenLikely.name(), "then_likely");
    }
}
