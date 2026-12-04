//! Functions under construction: `WipFunction` (Builder.zig 6452-8306).
//!
//! Ported from the Zig compiler's `lib/std/zig/llvm/Builder.zig` (Zig 0.17.1),
//! https://codeberg.org/ziglang/zig, MIT licensed. See `UPSTREAM.md`.

use super::*;

use std::collections::hash_map::Entry;

use crate::intern::{
    ExtraData, ExtraDataTrail, ExtraDataTrailResult, ExtraWord, HashMap, IndexMap,
};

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

    /// Fixed entry allocations in creation order. Materialized as a single
    /// reversed prefix so repeated prepend operations do not move the body.
    /// Zig default: empty.
    // zig: reference/Builder.zig:6720 WipFunction.entry_allocas (Roc addition)
    pub entry_allocas: Vec<FunctionInstructionIndex>,
    /// Words of `extra` that no instruction refers to any more: the
    /// placeholder records of open phis that `WipPhi.finishOpen` replaced.
    /// Zig default: `0`.
    // zig: reference/Builder.zig:6723 WipFunction.abandoned_extra_len (Roc addition)
    pub abandoned_extra_len: u32,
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
    // zig: Builder.zig:6611 addCase
    pub fn add_case(
        &mut self,
        val: Constant,
        dest: WipFunctionBlockIndex,
        wip: &mut WipFunction<'_>,
    ) {
        let instruction = wip.instructions[self.instruction.0 as usize];
        let mut extra = wip.extra_data_trail::<FunctionInstructionSwitch>(instruction.data);
        let val_ty = val.type_of(wip.builder);
        assert!(val_ty == extra.data.val.type_of_wip(wip));
        extra.trail.next_mut(extra.data.cases_len, wip)[self.index as usize] = val.to_word();
        extra.trail.next_mut(extra.data.cases_len, wip)[self.index as usize] = dest.to_word();
        self.index += 1;
        dest.ptr(wip).branches += 1;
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

    // zig: Builder.zig:7261 finish
    pub fn finish(
        self,
        vals: &[Value],
        blocks: &[WipFunctionBlockIndex],
        wip: &mut WipFunction<'_>,
    ) {
        let incoming_len = self.block.ptr_const(wip).incoming;
        assert!(vals.len() == incoming_len as usize && blocks.len() == incoming_len as usize);
        let instruction = wip.instructions[self.instruction.0 as usize];
        let mut extra = wip.extra_data_trail::<FunctionInstructionPhi>(instruction.data);
        for &val in vals {
            assert!(val.type_of_wip(wip) == extra.data.type_);
        }
        for (word, &val) in extra.trail.next_mut(incoming_len, wip).iter_mut().zip(vals) {
            *word = val.to_word();
        }
        for (word, &block) in extra
            .trail
            .next_mut(incoming_len, wip)
            .iter_mut()
            .zip(blocks)
        {
            *word = block.to_word();
        }
    }

    /// Finish a phi made by `openPhi`: its block's final incoming count
    /// becomes the number of edges given, which must equal the branches
    /// into it.
    // zig: reference/Builder.zig:7594 finishOpen (Roc addition)
    pub fn finish_open(
        self,
        vals: &[Value],
        blocks: &[WipFunctionBlockIndex],
        wip: &mut WipFunction<'_>,
    ) {
        assert!(vals.len() == blocks.len());
        let block_ptr = self.block.ptr(wip);
        assert!(vals.len() == block_ptr.branches as usize);
        block_ptr.incoming = u32::try_from(vals.len()).unwrap();
        let ty = wip
            .extra_data::<FunctionInstructionPhi>(
                wip.instructions[self.instruction.0 as usize].data,
            )
            .type_;
        for &val in vals {
            assert!(val.type_of_wip(wip) == ty);
        }
        wip.ensure_unused_extra_capacity::<FunctionInstructionPhi>(1, vals.len() * 2);
        let data = wip.add_extra_assume_capacity(FunctionInstructionPhi { type_: ty });
        for &val in vals {
            wip.extra.push(val.to_word());
        }
        for &block_index in blocks {
            wip.extra.push(block_index.to_word());
        }
        wip.instructions[self.instruction.0 as usize].data = data;
        wip.abandoned_extra_len +=
            u32::try_from(<FunctionInstructionPhi as ExtraData>::LEN).unwrap();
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
    /// Upstream leaves `cursor` undefined until the caller sets it; the port
    /// starts it at the beginning of the entry block.
    // zig: Builder.zig:6494 init
    pub fn init(builder: &'a mut Builder, options: WipFunctionInitOptions) -> WipFunction<'a> {
        let mut self_ = WipFunction {
            builder,
            function: options.function,
            prev_debug_location: DebugLocation::NoLocation,
            debug_location: DebugLocation::NoLocation,
            cursor: WipFunctionCursor {
                block: WipFunctionBlockIndex::ENTRY,
                instruction: 0,
            },
            blocks: Vec::new(),
            instructions: Vec::new(),
            names: Vec::new(),
            strip: options.strip,
            debug_locations: IndexMap::default(),
            debug_values: IndexMap::default(),
            extra: Vec::new(),
            entry_allocas: Vec::new(),
            abandoned_extra_len: 0,
        };

        let params_len = options
            .function
            .type_of(self_.builder)
            .function_parameters(self_.builder)
            .len();
        self_.ensure_unused_extra_capacity::<NoExtra>(params_len, 0);
        self_.instructions.reserve(params_len);
        if !self_.strip {
            self_.names.reserve(params_len);
        }
        for param_index in 0..params_len {
            self_.instructions.push(WipFunctionInstruction {
                tag: FunctionInstructionTag::Arg,
                data: u32::try_from(param_index).unwrap(),
            });
            if !self_.strip {
                self_.names.push(String::EMPTY); // TODO: param names
            }
        }

        self_
    }

    // zig: Builder.zig:6530 arg
    pub fn arg(&self, index: u32) -> Value {
        let argument = &self.instructions[index as usize];
        assert!(argument.tag == FunctionInstructionTag::Arg);
        assert!(argument.data == index);

        let argument_index = FunctionInstructionIndex(index);
        argument_index.to_value()
    }

    // zig: Builder.zig:6539 block
    pub fn block(&mut self, incoming: u32, name: &[u8]) -> WipFunctionBlockIndex {
        self.blocks.reserve(1);

        let index = WipFunctionBlockIndex(u32::try_from(self.blocks.len()).unwrap());
        let final_name = if self.strip {
            String::EMPTY
        } else {
            self.builder.string(name)
        };
        self.blocks.push(WipFunctionBlock {
            name: final_name,
            incoming,
            branches: 0,
            instructions: Vec::new(),
        });
        index
    }

    // zig: Builder.zig:6552 ret
    pub fn ret(&mut self, val: Value) -> FunctionInstructionIndex {
        let val_ty = val.type_of_wip(self);
        assert!(
            val_ty
                == self
                    .function
                    .type_of(self.builder)
                    .function_return(self.builder)
        );
        self.ensure_unused_extra_capacity::<NoExtra>(1, 0);
        self.add_inst(
            None,
            WipFunctionInstruction {
                tag: FunctionInstructionTag::Ret,
                data: val.0,
            },
        )
    }

    /// Upstream leaves `data` undefined; the port stores `0`.
    // zig: Builder.zig:6558 retVoid
    pub fn ret_void(&mut self) -> FunctionInstructionIndex {
        self.ensure_unused_extra_capacity::<NoExtra>(1, 0);
        self.add_inst(
            None,
            WipFunctionInstruction {
                tag: FunctionInstructionTag::RetVoid,
                data: 0,
            },
        )
    }

    // zig: Builder.zig:6563 br
    pub fn br(&mut self, dest: WipFunctionBlockIndex) -> FunctionInstructionIndex {
        self.ensure_unused_extra_capacity::<NoExtra>(1, 0);
        let instruction = self.add_inst(
            None,
            WipFunctionInstruction {
                tag: FunctionInstructionTag::Br,
                data: dest.0,
            },
        );
        dest.ptr(self).branches += 1;
        instruction
    }

    // zig: Builder.zig:6570 brCond
    pub fn br_cond(
        &mut self,
        cond: Value,
        then: WipFunctionBlockIndex,
        else_: WipFunctionBlockIndex,
        weights: WipFunctionBrCondWeights,
    ) -> FunctionInstructionIndex {
        assert!(cond.type_of_wip(self) == Type::I1);
        self.ensure_unused_extra_capacity::<FunctionInstructionBrCond>(1, 0);
        let weights = match weights {
            WipFunctionBrCondWeights::None => FunctionInstructionBrCondWeights::NONE,
            WipFunctionBrCondWeights::Unpredictable => {
                FunctionInstructionBrCondWeights::UNPREDICTABLE
            }
            WipFunctionBrCondWeights::ThenLikely | WipFunctionBrCondWeights::ElseLikely => {
                let branch_weights_str = self.builder.metadata_string(b"branch_weights");
                let unlikely_int = self.builder.int_const(Type::I32, 1);
                let unlikely_const = self.builder.metadata_constant(unlikely_int);
                let likely_int = self.builder.int_const(Type::I32, 2000);
                let likely_const = self.builder.metadata_constant(likely_int);
                let weight_vals: [Metadata; 3] = match weights {
                    WipFunctionBrCondWeights::None | WipFunctionBrCondWeights::Unpredictable => {
                        unreachable!()
                    }
                    WipFunctionBrCondWeights::ThenLikely => [
                        branch_weights_str.to_metadata(),
                        likely_const,
                        unlikely_const,
                    ],
                    WipFunctionBrCondWeights::ElseLikely => [
                        branch_weights_str.to_metadata(),
                        unlikely_const,
                        likely_const,
                    ],
                };
                FunctionInstructionBrCondWeights::from_metadata(
                    self.builder.metadata_tuple(&weight_vals),
                )
            }
        };
        let data = self.add_extra_assume_capacity(FunctionInstructionBrCond {
            cond,
            then,
            else_,
            weights,
        });
        let instruction = self.add_inst(
            None,
            WipFunctionInstruction {
                tag: FunctionInstructionTag::BrCond,
                data,
            },
        );
        then.ptr(self).branches += 1;
        else_.ptr(self).branches += 1;
        instruction
    }

    /// The case words are reserved as zeros (upstream: `undefined`) until
    /// `WipSwitch.addCase` fills them in.
    // zig: Builder.zig:6633 switch
    pub fn switch(
        &mut self,
        val: Value,
        default: WipFunctionBlockIndex,
        cases_len: u32,
        weights: FunctionInstructionBrCondWeights,
    ) -> WipFunctionWipSwitch {
        self.ensure_unused_extra_capacity::<FunctionInstructionSwitch>(1, cases_len as usize * 2);
        let data = self.add_extra_assume_capacity(FunctionInstructionSwitch {
            val,
            default,
            cases_len,
            weights,
        });
        let instruction = self.add_inst(
            None,
            WipFunctionInstruction {
                tag: FunctionInstructionTag::Switch,
                data,
            },
        );
        self.extra
            .resize(self.extra.len() + cases_len as usize * 2, 0);
        default.ptr(self).branches += 1;
        WipFunctionWipSwitch {
            index: 0,
            instruction,
        }
    }

    // zig: Builder.zig:6655 indirectbr
    pub fn indirectbr(
        &mut self,
        addr: Value,
        targets: &[WipFunctionBlockIndex],
    ) -> FunctionInstructionIndex {
        self.ensure_unused_extra_capacity::<FunctionInstructionIndirectBr>(1, targets.len());
        let data = self.add_extra_assume_capacity(FunctionInstructionIndirectBr {
            addr,
            targets_len: u32::try_from(targets.len()).unwrap(),
        });
        let instruction = self.add_inst(
            None,
            WipFunctionInstruction {
                tag: FunctionInstructionTag::Indirectbr,
                data,
            },
        );
        self.extra
            .extend(targets.iter().map(|&target| target.to_word()));
        for &target in targets {
            target.ptr(self).branches += 1;
        }
        instruction
    }

    /// Upstream leaves `data` undefined; the port stores `0`.
    // zig: Builder.zig:6673 unreachable
    pub fn unreachable(&mut self) -> FunctionInstructionIndex {
        self.ensure_unused_extra_capacity::<NoExtra>(1, 0);
        self.add_inst(
            None,
            WipFunctionInstruction {
                tag: FunctionInstructionTag::Unreachable,
                data: 0,
            },
        )
    }

    // zig: Builder.zig:6678 un
    pub fn un(&mut self, tag: FunctionInstructionTag, val: Value, name: &[u8]) -> Value {
        match tag {
            FunctionInstructionTag::Fneg | FunctionInstructionTag::FnegFast => {
                assert!(
                    val.type_of_wip(self)
                        .scalar_type(self.builder)
                        .is_floating_point()
                )
            }
            _ => unreachable!(),
        }
        self.ensure_unused_extra_capacity::<NoExtra>(1, 0);
        let instruction = self.add_inst(Some(name), WipFunctionInstruction { tag, data: val.0 });
        instruction.to_value()
    }

    /// gleamx fix: `freeze`, which upstream lacks: `val` with any undef or
    /// poison replaced by an arbitrary fixed value of its type.
    // zig: reference/Builder.zig:6956 freeze (gleamx fix)
    pub fn freeze(&mut self, val: Value, name: &[u8]) -> Value {
        self.ensure_unused_extra_capacity::<NoExtra>(1, 0);
        let instruction = self.add_inst(
            Some(name),
            WipFunctionInstruction {
                tag: FunctionInstructionTag::Freeze,
                data: val.0,
            },
        );
        instruction.to_value()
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

    // zig: Builder.zig:6708 bin
    pub fn bin(
        &mut self,
        tag: FunctionInstructionTag,
        lhs: Value,
        rhs: Value,
        name: &[u8],
    ) -> Value {
        use FunctionInstructionTag as T;
        match tag {
            T::Add
            | T::AddNsw
            | T::AddNuw
            // gleamx fix: upstream rejected the `nuw nsw` tags, which `print`
            // and `to_bitcode` already handle.
            | T::AddNuwNsw
            | T::And
            | T::Ashr
            | T::AshrExact
            | T::Fadd
            | T::FaddFast
            | T::Fdiv
            | T::FdivFast
            | T::Fmul
            | T::FmulFast
            | T::Frem
            | T::FremFast
            | T::Fsub
            | T::FsubFast
            | T::Lshr
            | T::LshrExact
            | T::Mul
            | T::MulNsw
            | T::MulNuw
            | T::MulNuwNsw // gleamx fix
            | T::Or
            | T::Sdiv
            | T::SdivExact
            | T::Shl
            | T::ShlNsw
            | T::ShlNuw
            | T::ShlNuwNsw // gleamx fix
            | T::Srem
            | T::Sub
            | T::SubNsw
            | T::SubNuw
            | T::SubNuwNsw // gleamx fix
            | T::Udiv
            | T::UdivExact
            | T::Urem
            | T::Xor => {
                let lhs_ty = lhs.type_of_wip(self);
                assert!(lhs_ty == rhs.type_of_wip(self))
            }
            _ => unreachable!(),
        }
        self.ensure_unused_extra_capacity::<FunctionInstructionBinary>(1, 0);
        let data = self.add_extra_assume_capacity(FunctionInstructionBinary { lhs, rhs });
        let instruction = self.add_inst(Some(name), WipFunctionInstruction { tag, data });
        instruction.to_value()
    }

    // zig: Builder.zig:6762 extractElement
    pub fn extract_element(&mut self, val: Value, index: Value, name: &[u8]) -> Value {
        assert!(val.type_of_wip(self).is_vector(self.builder));
        assert!(index.type_of_wip(self).is_integer(self.builder));
        self.ensure_unused_extra_capacity::<FunctionInstructionExtractElement>(1, 0);
        let data = self.add_extra_assume_capacity(FunctionInstructionExtractElement { val, index });
        let instruction = self.add_inst(
            Some(name),
            WipFunctionInstruction {
                tag: FunctionInstructionTag::Extractelement,
                data,
            },
        );
        instruction.to_value()
    }

    // zig: Builder.zig:6781 insertElement
    pub fn insert_element(&mut self, val: Value, elem: Value, index: Value, name: &[u8]) -> Value {
        let val_scalar_ty = val.type_of_wip(self).scalar_type(self.builder);
        assert!(val_scalar_ty == elem.type_of_wip(self));
        assert!(index.type_of_wip(self).is_integer(self.builder));
        self.ensure_unused_extra_capacity::<FunctionInstructionInsertElement>(1, 0);
        let data =
            self.add_extra_assume_capacity(FunctionInstructionInsertElement { val, elem, index });
        let instruction = self.add_inst(
            Some(name),
            WipFunctionInstruction {
                tag: FunctionInstructionTag::Insertelement,
                data,
            },
        );
        instruction.to_value()
    }

    // zig: Builder.zig:6802 shuffleVector
    pub fn shuffle_vector(&mut self, lhs: Value, rhs: Value, mask: Value, name: &[u8]) -> Value {
        // zig: reference/Builder.zig:7082 shuffleVector (Roc addition)
        let lhs_ty = lhs.type_of_wip(self);
        let rhs_ty = rhs.type_of_wip(self);
        let mask_ty = mask.type_of_wip(self);
        assert!(lhs_ty.is_vector(self.builder));
        assert!(lhs_ty == rhs_ty);
        assert!(mask_ty.scalar_type(self.builder).is_integer(self.builder));
        // `typeOfWip` reconstructs this result with assume-capacity APIs, so
        // intern the result type while allocation failure can still be returned.
        let mask_len = mask_ty.vector_len(self.builder);
        let _ = lhs_ty.change_length(mask_len, self.builder);
        self.ensure_unused_extra_capacity::<FunctionInstructionShuffleVector>(1, 0);
        let data =
            self.add_extra_assume_capacity(FunctionInstructionShuffleVector { lhs, rhs, mask });
        let instruction = self.add_inst(
            Some(name),
            WipFunctionInstruction {
                tag: FunctionInstructionTag::Shufflevector,
                data,
            },
        );
        instruction.to_value()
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

    // zig: Builder.zig:6838 extractValue
    pub fn extract_value(&mut self, val: Value, indices: &[u32], name: &[u8]) -> Value {
        assert!(!indices.is_empty());
        let _ = val.type_of_wip(self).child_type_at(indices, self.builder);
        self.ensure_unused_extra_capacity::<FunctionInstructionExtractValue>(1, indices.len());
        let data = self.add_extra_assume_capacity(FunctionInstructionExtractValue {
            val,
            indices_len: u32::try_from(indices.len()).unwrap(),
        });
        let instruction = self.add_inst(
            Some(name),
            WipFunctionInstruction {
                tag: FunctionInstructionTag::Extractvalue,
                data,
            },
        );
        self.extra.extend_from_slice(indices);
        instruction.to_value()
    }

    // zig: Builder.zig:6858 insertValue
    pub fn insert_value(&mut self, val: Value, elem: Value, indices: &[u32], name: &[u8]) -> Value {
        assert!(!indices.is_empty());
        let child_ty = val.type_of_wip(self).child_type_at(indices, self.builder);
        assert!(child_ty == elem.type_of_wip(self));
        self.ensure_unused_extra_capacity::<FunctionInstructionInsertValue>(1, indices.len());
        let data = self.add_extra_assume_capacity(FunctionInstructionInsertValue {
            val,
            elem,
            indices_len: u32::try_from(indices.len()).unwrap(),
        });
        let instruction = self.add_inst(
            Some(name),
            WipFunctionInstruction {
                tag: FunctionInstructionTag::Insertvalue,
                data,
            },
        );
        self.extra.extend_from_slice(indices);
        instruction.to_value()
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
    // zig: Builder.zig:6893 alloca
    pub fn alloca(
        &mut self,
        kind: FunctionInstructionAllocaKind,
        ty: Type,
        len: Value,
        alignment: Alignment,
        addr_space: AddrSpace,
        name: &[u8],
    ) -> Value {
        assert!(len == Value::NONE || len.type_of_wip(self).is_integer(self.builder));
        let _ = self.builder.ptr_type(addr_space);
        self.ensure_unused_extra_capacity::<FunctionInstructionAlloca>(1, 0);
        let data = self.add_extra_assume_capacity(FunctionInstructionAlloca {
            type_: ty,
            len: match len {
                Value::NONE => Value::ONE,
                _ => len,
            },
            info: FunctionInstructionAllocaInfo {
                alignment,
                addr_space,
                unused: 0,
            },
        });
        let instruction = self.add_inst(
            Some(name),
            WipFunctionInstruction {
                tag: match kind {
                    FunctionInstructionAllocaKind::Normal => FunctionInstructionTag::Alloca,
                    FunctionInstructionAllocaKind::Inalloca => {
                        FunctionInstructionTag::AllocaInalloca
                    }
                },
                data,
            },
        );
        instruction.to_value()
    }

    /// Upstream passes an `undefined` sync scope to `loadAtomic`; it is
    /// replaced by `.system` there because the ordering is `.none`, so any
    /// value works. The port passes `.system`.
    /// Prepend a fixed allocation to the function entry, deferring the list
    /// movement until finalization. The returned value is immediately usable.
    // zig: reference/Builder.zig:7203 allocaInEntry (Roc addition)
    pub fn alloca_in_entry(
        &mut self,
        ty: Type,
        len: Value,
        alignment: Alignment,
        addr_space: AddrSpace,
        name: &[u8],
    ) -> Value {
        assert!(len == Value::NONE || len.to_const().is_some());
        self.entry_allocas.reserve(1);
        let saved_cursor = self.cursor;
        let entry = WipFunctionBlockIndex::ENTRY;
        self.cursor = WipFunctionCursor {
            block: entry,
            instruction: u32::try_from(entry.ptr_const(self).instructions.len()).unwrap(),
        };
        let result = self.alloca(
            FunctionInstructionAllocaKind::Normal,
            ty,
            len,
            alignment,
            addr_space,
            name,
        );
        let instruction = entry.ptr(self).instructions.pop().unwrap();
        self.entry_allocas.push(instruction);
        self.cursor = saved_cursor;
        result
    }

    // zig: reference/Builder.zig:7222 flushEntryAllocas (Roc addition)
    pub fn flush_entry_allocas(&mut self) {
        let count = self.entry_allocas.len();
        if count == 0 {
            return;
        }
        let entry = WipFunctionBlockIndex::ENTRY;
        let entry_allocas = std::mem::take(&mut self.entry_allocas);
        let body = &mut entry.ptr(self).instructions;
        body.reserve(count);
        body.splice(0..0, entry_allocas.iter().rev().copied());
        // `clearRetainingCapacity`.
        self.entry_allocas = entry_allocas;
        self.entry_allocas.clear();
        if self.cursor.block == entry {
            self.cursor.instruction += u32::try_from(count).unwrap();
        }
    }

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
    // zig: Builder.zig:6933 loadAtomic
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
        assert!(ptr.type_of_wip(self).is_pointer(self.builder));
        self.ensure_unused_extra_capacity::<FunctionInstructionLoad>(1, 0);
        let data = self.add_extra_assume_capacity(FunctionInstructionLoad {
            info: MemoryAccessInfo {
                access_kind,
                atomic_rmw_operation: FunctionInstructionAtomicRmwOperation::None,
                sync_scope: match ordering {
                    AtomicOrdering::None => SyncScope::System,
                    _ => sync_scope,
                },
                success_ordering: ordering,
                failure_ordering: AtomicOrdering::None,
                alignment,
                unused: 0,
            },
            type_: ty,
            ptr,
        });
        let instruction = self.add_inst(
            Some(name),
            WipFunctionInstruction {
                tag: match ordering {
                    AtomicOrdering::None => FunctionInstructionTag::Load,
                    _ => FunctionInstructionTag::LoadAtomic,
                },
                data,
            },
        );
        instruction.to_value()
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

    // zig: Builder.zig:6977 storeAtomic
    pub fn store_atomic(
        &mut self,
        access_kind: MemoryAccessKind,
        val: Value,
        ptr: Value,
        sync_scope: SyncScope,
        ordering: AtomicOrdering,
        alignment: Alignment,
    ) -> FunctionInstructionIndex {
        assert!(ptr.type_of_wip(self).is_pointer(self.builder));
        self.ensure_unused_extra_capacity::<FunctionInstructionStore>(1, 0);
        let data = self.add_extra_assume_capacity(FunctionInstructionStore {
            info: MemoryAccessInfo {
                access_kind,
                atomic_rmw_operation: FunctionInstructionAtomicRmwOperation::None,
                sync_scope: match ordering {
                    AtomicOrdering::None => SyncScope::System,
                    _ => sync_scope,
                },
                success_ordering: ordering,
                failure_ordering: AtomicOrdering::None,
                alignment,
                unused: 0,
            },
            val,
            ptr,
        });
        self.add_inst(
            None,
            WipFunctionInstruction {
                tag: match ordering {
                    AtomicOrdering::None => FunctionInstructionTag::Store,
                    _ => FunctionInstructionTag::StoreAtomic,
                },
                data,
            },
        )
    }

    // zig: Builder.zig:7010 fence
    pub fn fence(
        &mut self,
        sync_scope: SyncScope,
        ordering: AtomicOrdering,
    ) -> FunctionInstructionIndex {
        assert!(ordering != AtomicOrdering::None);
        self.ensure_unused_extra_capacity::<NoExtra>(1, 0);
        self.add_inst(
            None,
            WipFunctionInstruction {
                tag: FunctionInstructionTag::Fence,
                data: MemoryAccessInfo {
                    access_kind: MemoryAccessKind::Normal,
                    atomic_rmw_operation: FunctionInstructionAtomicRmwOperation::None,
                    sync_scope,
                    success_ordering: ordering,
                    failure_ordering: AtomicOrdering::None,
                    alignment: Alignment::DEFAULT,
                    unused: 0,
                }
                .to_bits(),
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    // zig: Builder.zig:7027 cmpxchg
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
        assert!(ptr.type_of_wip(self).is_pointer(self.builder));
        let ty = cmp.type_of_wip(self);
        assert!(ty == new.type_of_wip(self));
        assert!(success_ordering != AtomicOrdering::None);
        assert!(failure_ordering != AtomicOrdering::None);

        let _ = self
            .builder
            .struct_type(TypeStructureKind::Normal, &[ty, Type::I1]);
        self.ensure_unused_extra_capacity::<FunctionInstructionCmpXchg>(1, 0);
        let data = self.add_extra_assume_capacity(FunctionInstructionCmpXchg {
            info: MemoryAccessInfo {
                access_kind,
                atomic_rmw_operation: FunctionInstructionAtomicRmwOperation::None,
                sync_scope,
                success_ordering,
                failure_ordering,
                alignment,
                unused: 0,
            },
            ptr,
            cmp,
            new,
        });
        let instruction = self.add_inst(
            Some(name),
            WipFunctionInstruction {
                tag: match kind {
                    FunctionInstructionCmpXchgKind::Strong => FunctionInstructionTag::Cmpxchg,
                    FunctionInstructionCmpXchgKind::Weak => FunctionInstructionTag::CmpxchgWeak,
                },
                data,
            },
        );
        instruction.to_value()
    }

    #[allow(clippy::too_many_arguments)]
    // zig: Builder.zig:7069 atomicrmw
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
        assert!(ptr.type_of_wip(self).is_pointer(self.builder));
        assert!(ordering != AtomicOrdering::None);

        self.ensure_unused_extra_capacity::<FunctionInstructionAtomicRmw>(1, 0);
        let data = self.add_extra_assume_capacity(FunctionInstructionAtomicRmw {
            info: MemoryAccessInfo {
                access_kind,
                atomic_rmw_operation: operation,
                sync_scope,
                success_ordering: ordering,
                failure_ordering: AtomicOrdering::None,
                alignment,
                unused: 0,
            },
            ptr,
            val,
        });
        let instruction = self.add_inst(
            Some(name),
            WipFunctionInstruction {
                tag: FunctionInstructionTag::Atomicrmw,
                data,
            },
        );
        instruction.to_value()
    }

    // zig: Builder.zig:7101 gep
    pub fn gep(
        &mut self,
        kind: FunctionInstructionGetElementPtrKind,
        ty: Type,
        base: Value,
        indices: &[Value],
        name: &[u8],
    ) -> Value {
        let base_ty = base.type_of_wip(self);
        let base_is_vector = base_ty.is_vector(self.builder);

        #[derive(Clone, Copy, PartialEq, Eq)]
        struct VectorInfo {
            kind: TypeVectorKind,
            len: u32,
        }

        impl VectorInfo {
            fn init(vector_ty: Type, builder: &Builder) -> VectorInfo {
                VectorInfo {
                    kind: vector_ty.vector_kind(builder),
                    len: vector_ty.vector_len(builder),
                }
            }
        }

        let mut vector_info: Option<VectorInfo> = if base_is_vector {
            Some(VectorInfo::init(base_ty, self.builder))
        } else {
            None
        };
        for &index in indices {
            let index_ty = index.type_of_wip(self);
            match index_ty.tag(self.builder) {
                TypeTag::Integer => {}
                TypeTag::Vector | TypeTag::ScalableVector => {
                    let index_info = VectorInfo::init(index_ty, self.builder);
                    if let Some(info) = vector_info {
                        assert!(info == index_info)
                    } else {
                        vector_info = Some(index_info)
                    }
                }
                _ => unreachable!(),
            }
        }
        if !base_is_vector && let Some(info) = vector_info {
            let _ = self.builder.vector_type(info.kind, info.len, base_ty);
        }

        self.ensure_unused_extra_capacity::<FunctionInstructionGetElementPtr>(1, indices.len());
        let data = self.add_extra_assume_capacity(FunctionInstructionGetElementPtr {
            type_: ty,
            base,
            indices_len: u32::try_from(indices.len()).unwrap(),
        });
        let instruction = self.add_inst(
            Some(name),
            WipFunctionInstruction {
                tag: match kind {
                    FunctionInstructionGetElementPtrKind::Normal => {
                        FunctionInstructionTag::Getelementptr
                    }
                    FunctionInstructionGetElementPtrKind::Inbounds => {
                        FunctionInstructionTag::GetelementptrInbounds
                    }
                },
                data,
            },
        );
        self.extra
            .extend(indices.iter().map(|&index| index.to_word()));
        instruction.to_value()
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

    // zig: Builder.zig:7184 cast
    pub fn cast(
        &mut self,
        tag: FunctionInstructionTag,
        val: Value,
        ty: Type,
        name: &[u8],
    ) -> Value {
        use FunctionInstructionTag as T;
        match tag {
            T::Addrspacecast
            | T::Bitcast
            | T::Fpext
            | T::Fptosi
            | T::Fptoui
            | T::Fptrunc
            | T::Inttoptr
            | T::Ptrtoint
            | T::Sext
            | T::Sitofp
            | T::Trunc
            | T::TruncNuw
            | T::TruncNsw
            | T::TruncNuwNsw
            | T::Uitofp
            | T::Zext => {}
            _ => unreachable!(),
        }
        if val.type_of_wip(self) == ty {
            return val;
        }
        self.ensure_unused_extra_capacity::<FunctionInstructionCast>(1, 0);
        let data = self.add_extra_assume_capacity(FunctionInstructionCast { val, type_: ty });
        let instruction = self.add_inst(Some(name), WipFunctionInstruction { tag, data });
        instruction.to_value()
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

    /// A phi for a block whose predecessors are not all known yet. Its
    /// incoming edges are supplied by `WipPhi.finishOpen` once every branch
    /// into the block has been emitted, and the block's declared incoming
    /// count is not consulted until then.
    // zig: reference/Builder.zig:7627 openPhi (Roc addition)
    pub fn open_phi(&mut self, ty: Type, name: &[u8]) -> WipFunctionWipPhi {
        assert!(ty.is_sized(self.builder));
        self.ensure_unused_extra_capacity::<FunctionInstructionPhi>(1, 0);
        let data = self.add_extra_assume_capacity(FunctionInstructionPhi { type_: ty });
        let instruction = self.add_inst(
            Some(name),
            WipFunctionInstruction {
                tag: FunctionInstructionTag::Phi,
                data,
            },
        );
        WipFunctionWipPhi {
            block: self.cursor.block,
            instruction,
        }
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
            // zig: reference/Builder.zig:7661 call (Roc addition)
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    // zig: Builder.zig:7312 callInner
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
        // zig: reference/Builder.zig:7674 callInner (Roc addition)
        force_debug_location: bool,
    ) -> Value {
        let ret_ty = ty.function_return(self.builder);
        assert!(ty.is_function(self.builder));
        assert!(callee.type_of_wip(self).is_pointer(self.builder));
        let params = ty.function_parameters(self.builder);
        for (&param, &arg_val) in params.iter().zip(&args[..params.len()]) {
            assert!(param == arg_val.type_of_wip(self));
        }

        self.ensure_unused_extra_capacity::<FunctionInstructionCall>(1, args.len());
        let data = self.add_extra_assume_capacity(FunctionInstructionCall {
            info: FunctionInstructionCallInfo {
                call_conv,
                has_op_bundle_cold,
                unused: 0,
            },
            attributes: function_attributes,
            ty,
            callee,
            args_len: u32::try_from(args.len()).unwrap(),
        });
        let instruction = self.add_inst_inner(
            match ret_ty {
                Type::VOID => None,
                _ => Some(name),
            },
            WipFunctionInstruction {
                tag: match kind {
                    FunctionInstructionCallKind::Normal => FunctionInstructionTag::Call,
                    FunctionInstructionCallKind::Fast => FunctionInstructionTag::CallFast,
                    FunctionInstructionCallKind::Musttail => FunctionInstructionTag::MusttailCall,
                    FunctionInstructionCallKind::MusttailFast => {
                        FunctionInstructionTag::MusttailCallFast
                    }
                    FunctionInstructionCallKind::Notail => FunctionInstructionTag::NotailCall,
                    FunctionInstructionCallKind::NotailFast => {
                        FunctionInstructionTag::NotailCallFast
                    }
                    FunctionInstructionCallKind::Tail => FunctionInstructionTag::TailCall,
                    FunctionInstructionCallKind::TailFast => FunctionInstructionTag::TailCallFast,
                },
                data,
            },
            force_debug_location,
        );
        self.extra.extend(args.iter().map(|&arg| arg.to_word()));
        instruction.to_value()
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
        // zig: reference/Builder.zig:7740 callIntrinsic (Roc addition)
        self.call_inner(
            fast.to_call_kind(),
            CallConv::DEFAULT,
            function_attributes,
            ty,
            callee,
            args,
            name,
            false,
            match id {
                Intrinsic::DbgDeclare | Intrinsic::DbgValue => {
                    self.debug_location != DebugLocation::NoLocation
                }
                _ => false,
            },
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
            // zig: reference/Builder.zig:7767 callIntrinsicAssumeCold (Roc addition)
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    // zig: Builder.zig:7408 callMemCpy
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
        let mut dst_attrs = [self
            .builder
            .attr(Attribute::Align(AlignmentLazy::wrap(dst_align)))];
        let mut src_attrs = [self
            .builder
            .attr(Attribute::Align(AlignmentLazy::wrap(src_align)))];
        let dst_attributes = self.builder.attrs(&mut dst_attrs);
        let src_attributes = self.builder.attrs(&mut src_attrs);
        let function_attributes = self.builder.fn_attrs(&[
            Attributes::NONE,
            Attributes::NONE,
            dst_attributes,
            src_attributes,
        ]);
        let overload = [
            dst.type_of_wip(self),
            src.type_of_wip(self),
            len.type_of_wip(self),
        ];
        let value = self.call_intrinsic(
            FastMathKind::Normal,
            function_attributes,
            if inline_ {
                Intrinsic::MemcpyInline
            } else {
                Intrinsic::Memcpy
            },
            &overload,
            &[
                dst,
                src,
                len,
                match kind {
                    MemoryAccessKind::Normal => Value::FALSE,
                    MemoryAccessKind::Volatile => Value::TRUE,
                },
            ],
            b"",
        );
        match value.unwrap() {
            ValueUnwrapResult::Instruction(instruction) => instruction,
            _ => unreachable!(),
        }
    }

    // zig: Builder.zig:7439 callMemMove
    pub fn call_mem_move(
        &mut self,
        dst: Value,
        dst_align: Alignment,
        src: Value,
        src_align: Alignment,
        len: Value,
        kind: MemoryAccessKind,
    ) -> FunctionInstructionIndex {
        let mut dst_attrs = [self
            .builder
            .attr(Attribute::Align(AlignmentLazy::wrap(dst_align)))];
        let mut src_attrs = [self
            .builder
            .attr(Attribute::Align(AlignmentLazy::wrap(src_align)))];
        let dst_attributes = self.builder.attrs(&mut dst_attrs);
        let src_attributes = self.builder.attrs(&mut src_attrs);
        let function_attributes = self.builder.fn_attrs(&[
            Attributes::NONE,
            Attributes::NONE,
            dst_attributes,
            src_attributes,
        ]);
        let overload = [
            dst.type_of_wip(self),
            src.type_of_wip(self),
            len.type_of_wip(self),
        ];
        let value = self.call_intrinsic(
            FastMathKind::Normal,
            function_attributes,
            Intrinsic::Memmove,
            &overload,
            &[
                dst,
                src,
                len,
                match kind {
                    MemoryAccessKind::Normal => Value::FALSE,
                    MemoryAccessKind::Volatile => Value::TRUE,
                },
            ],
            b"",
        );
        match value.unwrap() {
            ValueUnwrapResult::Instruction(instruction) => instruction,
            _ => unreachable!(),
        }
    }

    // zig: Builder.zig:7469 callMemSet
    pub fn call_mem_set(
        &mut self,
        dst: Value,
        dst_align: Alignment,
        val: Value,
        len: Value,
        kind: MemoryAccessKind,
        inline_: bool,
    ) -> FunctionInstructionIndex {
        let mut dst_attrs = [self
            .builder
            .attr(Attribute::Align(AlignmentLazy::wrap(dst_align)))];
        let dst_attributes = self.builder.attrs(&mut dst_attrs);
        let function_attributes =
            self.builder
                .fn_attrs(&[Attributes::NONE, Attributes::NONE, dst_attributes]);
        let overload = [dst.type_of_wip(self), len.type_of_wip(self)];
        let value = self.call_intrinsic(
            FastMathKind::Normal,
            function_attributes,
            if inline_ {
                Intrinsic::MemsetInline
            } else {
                Intrinsic::Memset
            },
            &overload,
            &[
                dst,
                val,
                len,
                match kind {
                    MemoryAccessKind::Normal => Value::FALSE,
                    MemoryAccessKind::Volatile => Value::TRUE,
                },
            ],
            b"",
        );
        match value.unwrap() {
            ValueUnwrapResult::Instruction(instruction) => instruction,
            _ => unreachable!(),
        }
    }

    // zig: Builder.zig:7493 vaArg
    pub fn va_arg(&mut self, list: Value, ty: Type, name: &[u8]) -> Value {
        self.ensure_unused_extra_capacity::<FunctionInstructionVaArg>(1, 0);
        let data = self.add_extra_assume_capacity(FunctionInstructionVaArg { list, type_: ty });
        let instruction = self.add_inst(
            Some(name),
            WipFunctionInstruction {
                tag: FunctionInstructionTag::VaArg,
                data,
            },
        );
        instruction.to_value()
    }

    // zig: Builder.zig:7505 debugValue
    pub fn debug_value(&mut self, value: Value) -> MetadataOptional {
        if self.strip {
            return MetadataOptional::NONE;
        }
        let metadata = match value.unwrap() {
            ValueUnwrapResult::Instruction(instr_index) => {
                let (index, _) = self.debug_values.insert_full(instr_index, ());
                Metadata {
                    index: u32::try_from(index).unwrap(),
                    kind: MetadataKind::Local,
                }
            }
            ValueUnwrapResult::Constant(constant) => self.builder.metadata_constant(constant),
            ValueUnwrapResult::Metadata(metadata) => metadata,
        };
        metadata.to_optional()
    }

    /// The successor `index` of `block`'s terminator, or null past the last.
    // zig: reference/Builder.zig:7883 blockSuccessor (Roc addition)
    fn block_successor(
        &self,
        from: WipFunctionBlockIndex,
        index: u32,
    ) -> Option<WipFunctionBlockIndex> {
        let instructions = &from.ptr_const(self).instructions;
        let &last = instructions.last()?;
        let terminator = self.instructions[last.0 as usize];
        match terminator.tag {
            FunctionInstructionTag::Br => {
                if index == 0 {
                    Some(WipFunctionBlockIndex(terminator.data))
                } else {
                    None
                }
            }
            FunctionInstructionTag::BrCond => {
                let extra = self.extra_data::<FunctionInstructionBrCond>(terminator.data);
                match index {
                    0 => Some(extra.then),
                    1 => Some(extra.else_),
                    _ => None,
                }
            }
            FunctionInstructionTag::Switch => {
                let mut extra = self.extra_data_trail::<FunctionInstructionSwitch>(terminator.data);
                if index == 0 {
                    return Some(extra.data.default);
                }
                if index > extra.data.cases_len {
                    return None;
                }
                let _ = extra.trail.next::<Constant>(extra.data.cases_len, self);
                Some(
                    extra
                        .trail
                        .next::<WipFunctionBlockIndex>(extra.data.cases_len, self)
                        [index as usize - 1],
                )
            }
            FunctionInstructionTag::Indirectbr => {
                let mut extra =
                    self.extra_data_trail::<FunctionInstructionIndirectBr>(terminator.data);
                if index >= extra.data.targets_len {
                    return None;
                }
                Some(
                    extra
                        .trail
                        .next::<WipFunctionBlockIndex>(extra.data.targets_len, self)
                        [index as usize],
                )
            }
            _ => None,
        }
    }

    /// Order the blocks so each follows every block that dominates it: the
    /// reverse postorder from the entry, then each block no path from the
    /// entry reaches, from its own depth-first walk. The bitcode writer
    /// encodes an operand by its distance back from its use, which needs an
    /// instruction's operands, apart from a phi's, defined before it in
    /// layout order, and a definition dominates its uses.
    // zig: reference/Builder.zig:7919 layoutBlocksInReversePostorder (Roc addition)
    fn layout_blocks_in_reverse_postorder(&mut self) {
        struct Frame {
            block: WipFunctionBlockIndex,
            next: u32,
        }

        let len = self.blocks.len();
        if len <= 1 {
            return;
        }
        let mut order = vec![WipFunctionBlockIndex(0); len];
        let mut new_index = vec![0u32; len];
        let mut visited = vec![false; len];
        let mut stack: Vec<Frame> = Vec::new();
        let mut postorder: Vec<WipFunctionBlockIndex> = Vec::new();

        let mut placed: usize = 0;
        for root_index in 0..len {
            if visited[root_index] {
                continue;
            }
            postorder.clear();
            visited[root_index] = true;
            stack.push(Frame {
                block: WipFunctionBlockIndex(u32::try_from(root_index).unwrap()),
                next: 0,
            });
            while let Some(top) = stack.last() {
                if let Some(successor) = self.block_successor(top.block, top.next) {
                    stack.last_mut().unwrap().next += 1;
                    if visited[successor.0 as usize] {
                        continue;
                    }
                    visited[successor.0 as usize] = true;
                    stack.push(Frame {
                        block: successor,
                        next: 0,
                    });
                } else {
                    postorder.push(top.block);
                    let _ = stack.pop();
                }
            }
            for &block in postorder.iter().rev() {
                order[placed] = block;
                placed += 1;
            }
        }
        assert!(placed == len);

        let mut identity = true;
        for (position, &old_block) in order.iter().enumerate() {
            new_index[old_block.0 as usize] = u32::try_from(position).unwrap();
            if old_block.0 as usize != position {
                identity = false;
            }
        }
        if identity {
            return;
        }

        for current_block in &self.blocks {
            for &instruction in &current_block.instructions {
                let index = instruction.0 as usize;
                let data = self.instructions[index].data;
                match self.instructions[index].tag {
                    FunctionInstructionTag::Br => {
                        self.instructions[index].data = new_index[data as usize];
                    }
                    FunctionInstructionTag::BrCond => {
                        let fields = &mut self.extra[data as usize..];
                        fields[1] = new_index[fields[1] as usize];
                        fields[2] = new_index[fields[2] as usize];
                    }
                    FunctionInstructionTag::Switch => {
                        let fields = &mut self.extra[data as usize..];
                        fields[1] = new_index[fields[1] as usize];
                        let cases_len = fields[2] as usize;
                        for target in &mut fields[4 + cases_len..][..cases_len] {
                            *target = new_index[*target as usize];
                        }
                    }
                    FunctionInstructionTag::Indirectbr => {
                        let fields = &mut self.extra[data as usize..];
                        let targets_len = fields[1] as usize;
                        for target in &mut fields[2..][..targets_len] {
                            *target = new_index[*target as usize];
                        }
                    }
                    FunctionInstructionTag::Phi | FunctionInstructionTag::PhiFast => {
                        let fields = &mut self.extra[data as usize..];
                        let incoming = current_block.incoming as usize;
                        for source in &mut fields[1 + incoming..][..incoming] {
                            *source = new_index[*source as usize];
                        }
                    }
                    _ => {}
                }
            }
        }
        let reordered: Vec<WipFunctionBlock> = order
            .iter()
            .map(|old| self.blocks[old.0 as usize].clone())
            .collect();
        self.blocks = reordered;
    }

    /// Moves the instructions, names, debug info and extra data into the
    /// builder's `Function`, numbering instructions block by block.
    ///
    /// Upstream writes the new instruction list through a pointer to the
    /// `Function` while also calling into the builder; the port moves the
    /// function's instruction list out, fills it, and stores everything back
    /// at the end. The result is identical.
    // zig: Builder.zig:7519 finish
    pub fn finish(&mut self) {
        use FunctionInstructionTag as T;

        // zig: reference/Builder.zig:8010 finish (Roc addition)
        self.flush_entry_allocas();
        self.layout_blocks_in_reverse_postorder();
        let params_len = self
            .function
            .type_of(self.builder)
            .function_parameters(self.builder)
            .len();
        let final_instructions_len = self.blocks.len() + self.instructions.len();

        let mut blocks = vec![
            FunctionBlock {
                instruction: FunctionInstructionIndex(0),
            };
            self.blocks.len()
        ];

        let mut instructions = WipFunctionFinishInstructions {
            items: vec![FunctionInstructionIndex(0); self.instructions.len()],
        };

        let mut names = vec![String::NONE; final_instructions_len];

        let mut value_indices = vec![0u32; final_instructions_len];

        let mut debug_locations: HashMap<FunctionInstructionIndex, DebugLocation> =
            HashMap::with_capacity_and_hasher(self.debug_locations.len(), Default::default());

        let mut debug_values = vec![FunctionInstructionIndex(0); self.debug_values.len()];

        // zig: reference/Builder.zig:8097 finish (Roc addition)
        let mut wip_extra = WipFunctionFinishWipExtra {
            index: 0,
            items: vec![0; self.extra.len() - self.abandoned_extra_len as usize],
        };

        let function = self.function.ptr(self.builder);
        function.blocks = Vec::new();
        function.names = Vec::new();
        function.debug_locations = HashMap::default();
        function.debug_values = Vec::new();
        function.extra = Vec::new();

        let mut function_instructions = std::mem::take(&mut function.instructions);
        function_instructions.clear();
        function_instructions.reserve_exact(final_instructions_len);

        {
            let mut final_instruction_index = FunctionInstructionIndex(0);
            for param in instructions.items.iter_mut().take(params_len) {
                *param = final_instruction_index;
                final_instruction_index = FunctionInstructionIndex(final_instruction_index.0 + 1);
            }
            for (final_block, current_block) in blocks.iter_mut().zip(&self.blocks) {
                assert!(current_block.incoming == current_block.branches);
                final_block.instruction = final_instruction_index;
                final_instruction_index = FunctionInstructionIndex(final_instruction_index.0 + 1);
                for &instruction in &current_block.instructions {
                    instructions.items[instruction.0 as usize] = final_instruction_index;
                    final_instruction_index =
                        FunctionInstructionIndex(final_instruction_index.0 + 1);
                }
            }
        }

        let mut wip_name = WipFunctionFinishWipName {
            next_name: String(0),
            next_unique_name: HashMap::default(),
        };

        let mut value_index: u32 = 0;
        for param_index in 0..params_len {
            let old_argument_index = FunctionInstructionIndex(u32::try_from(param_index).unwrap());
            let new_argument_index =
                FunctionInstructionIndex(u32::try_from(function_instructions.len()).unwrap());
            let argument = self.instructions[old_argument_index.0 as usize];
            assert!(argument.tag == FunctionInstructionTag::Arg);
            assert!(argument.data as usize == param_index);
            value_indices[function_instructions.len()] = value_index;
            value_index += 1;
            function_instructions.push(argument);
            names[new_argument_index.0 as usize] = wip_name.map(
                self.builder,
                if self.strip {
                    String::EMPTY
                } else {
                    self.names[old_argument_index.0 as usize]
                },
                b".",
            );
            if let Some(&location) = self.debug_locations.get(&old_argument_index) {
                debug_locations.insert(new_argument_index, location);
            }
            if let Some(index) = self.debug_values.get_index_of(&old_argument_index) {
                debug_values[index] = new_argument_index;
            }
        }
        for block_index in 0..self.blocks.len() {
            let new_block_index =
                FunctionInstructionIndex(u32::try_from(function_instructions.len()).unwrap());
            value_indices[function_instructions.len()] = value_index;
            function_instructions.push(FunctionInstruction {
                tag: FunctionInstructionTag::Block,
                data: self.blocks[block_index].incoming,
            });
            names[new_block_index.0 as usize] =
                wip_name.map(self.builder, self.blocks[block_index].name, b"");
            for block_instruction in 0..self.blocks[block_index].instructions.len() {
                let old_instruction_index =
                    self.blocks[block_index].instructions[block_instruction];
                let new_instruction_index =
                    FunctionInstructionIndex(u32::try_from(function_instructions.len()).unwrap());
                let mut instruction = self.instructions[old_instruction_index.0 as usize];
                match instruction.tag {
                    T::Add
                    | T::AddNsw
                    | T::AddNuw
                    | T::AddNuwNsw
                    | T::And
                    | T::Ashr
                    | T::AshrExact
                    | T::Fadd
                    | T::FaddFast
                    | T::FcmpFalse
                    | T::FcmpFastFalse
                    | T::FcmpFastOeq
                    | T::FcmpFastOge
                    | T::FcmpFastOgt
                    | T::FcmpFastOle
                    | T::FcmpFastOlt
                    | T::FcmpFastOne
                    | T::FcmpFastOrd
                    | T::FcmpFastTrue
                    | T::FcmpFastUeq
                    | T::FcmpFastUge
                    | T::FcmpFastUgt
                    | T::FcmpFastUle
                    | T::FcmpFastUlt
                    | T::FcmpFastUne
                    | T::FcmpFastUno
                    | T::FcmpOeq
                    | T::FcmpOge
                    | T::FcmpOgt
                    | T::FcmpOle
                    | T::FcmpOlt
                    | T::FcmpOne
                    | T::FcmpOrd
                    | T::FcmpTrue
                    | T::FcmpUeq
                    | T::FcmpUge
                    | T::FcmpUgt
                    | T::FcmpUle
                    | T::FcmpUlt
                    | T::FcmpUne
                    | T::FcmpUno
                    | T::Fdiv
                    | T::FdivFast
                    | T::Fmul
                    | T::FmulFast
                    | T::Frem
                    | T::FremFast
                    | T::Fsub
                    | T::FsubFast
                    | T::IcmpEq
                    | T::IcmpNe
                    | T::IcmpSge
                    | T::IcmpSgt
                    | T::IcmpSle
                    | T::IcmpSlt
                    | T::IcmpUge
                    | T::IcmpUgt
                    | T::IcmpUle
                    | T::IcmpUlt
                    | T::Lshr
                    | T::LshrExact
                    | T::Mul
                    | T::MulNsw
                    | T::MulNuw
                    | T::MulNuwNsw
                    | T::Or
                    | T::Sdiv
                    | T::SdivExact
                    | T::Shl
                    | T::ShlNsw
                    | T::ShlNuw
                    | T::ShlNuwNsw
                    | T::Srem
                    | T::Sub
                    | T::SubNsw
                    | T::SubNuw
                    | T::SubNuwNsw
                    | T::Udiv
                    | T::UdivExact
                    | T::Urem
                    | T::Xor => {
                        let extra = self.extra_data::<FunctionInstructionBinary>(instruction.data);
                        instruction.data = wip_extra.add_extra(FunctionInstructionBinary {
                            lhs: instructions.map(extra.lhs),
                            rhs: instructions.map(extra.rhs),
                        });
                    }
                    T::Addrspacecast
                    | T::Bitcast
                    | T::Fpext
                    | T::Fptosi
                    | T::Fptoui
                    | T::Fptrunc
                    | T::Inttoptr
                    | T::Ptrtoint
                    | T::Sext
                    | T::Sitofp
                    | T::Trunc
                    | T::TruncNuw
                    | T::TruncNsw
                    | T::TruncNuwNsw
                    | T::Uitofp
                    | T::Zext => {
                        let extra = self.extra_data::<FunctionInstructionCast>(instruction.data);
                        instruction.data = wip_extra.add_extra(FunctionInstructionCast {
                            val: instructions.map(extra.val),
                            type_: extra.type_,
                        });
                    }
                    T::Alloca | T::AllocaInalloca => {
                        let extra = self.extra_data::<FunctionInstructionAlloca>(instruction.data);
                        instruction.data = wip_extra.add_extra(FunctionInstructionAlloca {
                            type_: extra.type_,
                            len: instructions.map(extra.len),
                            info: extra.info,
                        });
                    }
                    T::Arg | T::Block => unreachable!(),
                    T::Atomicrmw => {
                        let extra =
                            self.extra_data::<FunctionInstructionAtomicRmw>(instruction.data);
                        instruction.data = wip_extra.add_extra(FunctionInstructionAtomicRmw {
                            info: extra.info,
                            ptr: instructions.map(extra.ptr),
                            val: instructions.map(extra.val),
                        });
                    }
                    T::Br | T::Fence | T::RetVoid | T::Unreachable => {}
                    T::BrCond => {
                        let extra = self.extra_data::<FunctionInstructionBrCond>(instruction.data);
                        instruction.data = wip_extra.add_extra(FunctionInstructionBrCond {
                            cond: instructions.map(extra.cond),
                            then: extra.then,
                            else_: extra.else_,
                            weights: extra.weights,
                        });
                    }
                    T::Call
                    | T::CallFast
                    | T::MusttailCall
                    | T::MusttailCallFast
                    | T::NotailCall
                    | T::NotailCallFast
                    | T::TailCall
                    | T::TailCallFast => {
                        let mut extra =
                            self.extra_data_trail::<FunctionInstructionCall>(instruction.data);
                        let args: Vec<Value> = extra.trail.next(extra.data.args_len, self);
                        instruction.data = wip_extra.add_extra(FunctionInstructionCall {
                            info: extra.data.info,
                            attributes: extra.data.attributes,
                            ty: extra.data.ty,
                            callee: instructions.map(extra.data.callee),
                            args_len: extra.data.args_len,
                        });
                        wip_extra.append_mapped_values(&args, &instructions);
                    }
                    T::Cmpxchg | T::CmpxchgWeak => {
                        let extra = self.extra_data::<FunctionInstructionCmpXchg>(instruction.data);
                        instruction.data = wip_extra.add_extra(FunctionInstructionCmpXchg {
                            info: extra.info,
                            ptr: instructions.map(extra.ptr),
                            cmp: instructions.map(extra.cmp),
                            new: instructions.map(extra.new),
                        });
                    }
                    T::Extractelement => {
                        let extra =
                            self.extra_data::<FunctionInstructionExtractElement>(instruction.data);
                        instruction.data = wip_extra.add_extra(FunctionInstructionExtractElement {
                            val: instructions.map(extra.val),
                            index: instructions.map(extra.index),
                        });
                    }
                    T::Extractvalue => {
                        let mut extra = self
                            .extra_data_trail::<FunctionInstructionExtractValue>(instruction.data);
                        let indices: Vec<u32> = extra.trail.next(extra.data.indices_len, self);
                        instruction.data = wip_extra.add_extra(FunctionInstructionExtractValue {
                            val: instructions.map(extra.data.val),
                            indices_len: extra.data.indices_len,
                        });
                        wip_extra.append_slice(&indices);
                    }
                    // gleamx fix: `freeze`.
                    T::Fneg | T::FnegFast | T::Freeze | T::Ret => {
                        instruction.data = instructions.map(Value(instruction.data)).0;
                    }
                    T::Getelementptr | T::GetelementptrInbounds => {
                        let mut extra = self
                            .extra_data_trail::<FunctionInstructionGetElementPtr>(instruction.data);
                        let indices: Vec<Value> = extra.trail.next(extra.data.indices_len, self);
                        instruction.data = wip_extra.add_extra(FunctionInstructionGetElementPtr {
                            type_: extra.data.type_,
                            base: instructions.map(extra.data.base),
                            indices_len: extra.data.indices_len,
                        });
                        wip_extra.append_mapped_values(&indices, &instructions);
                    }
                    T::Indirectbr => {
                        let mut extra = self
                            .extra_data_trail::<FunctionInstructionIndirectBr>(instruction.data);
                        let targets: Vec<WipFunctionBlockIndex> =
                            extra.trail.next(extra.data.targets_len, self);
                        instruction.data = wip_extra.add_extra(FunctionInstructionIndirectBr {
                            addr: instructions.map(extra.data.addr),
                            targets_len: extra.data.targets_len,
                        });
                        wip_extra.append_slice(&targets);
                    }
                    T::Insertelement => {
                        let extra =
                            self.extra_data::<FunctionInstructionInsertElement>(instruction.data);
                        instruction.data = wip_extra.add_extra(FunctionInstructionInsertElement {
                            val: instructions.map(extra.val),
                            elem: instructions.map(extra.elem),
                            index: instructions.map(extra.index),
                        });
                    }
                    T::Insertvalue => {
                        let mut extra = self
                            .extra_data_trail::<FunctionInstructionInsertValue>(instruction.data);
                        let indices: Vec<u32> = extra.trail.next(extra.data.indices_len, self);
                        instruction.data = wip_extra.add_extra(FunctionInstructionInsertValue {
                            val: instructions.map(extra.data.val),
                            elem: instructions.map(extra.data.elem),
                            indices_len: extra.data.indices_len,
                        });
                        wip_extra.append_slice(&indices);
                    }
                    T::Load | T::LoadAtomic => {
                        let extra = self.extra_data::<FunctionInstructionLoad>(instruction.data);
                        instruction.data = wip_extra.add_extra(FunctionInstructionLoad {
                            type_: extra.type_,
                            ptr: instructions.map(extra.ptr),
                            info: extra.info,
                        });
                    }
                    T::Phi | T::PhiFast => {
                        let incoming_len = self.blocks[block_index].incoming;
                        let mut extra =
                            self.extra_data_trail::<FunctionInstructionPhi>(instruction.data);
                        let incoming_vals: Vec<Value> = extra.trail.next(incoming_len, self);
                        let incoming_blocks: Vec<WipFunctionBlockIndex> =
                            extra.trail.next(incoming_len, self);
                        instruction.data = wip_extra.add_extra(FunctionInstructionPhi {
                            type_: extra.data.type_,
                        });
                        wip_extra.append_mapped_values(&incoming_vals, &instructions);
                        wip_extra.append_slice(&incoming_blocks);
                    }
                    T::Select | T::SelectFast => {
                        let extra = self.extra_data::<FunctionInstructionSelect>(instruction.data);
                        instruction.data = wip_extra.add_extra(FunctionInstructionSelect {
                            cond: instructions.map(extra.cond),
                            lhs: instructions.map(extra.lhs),
                            rhs: instructions.map(extra.rhs),
                        });
                    }
                    T::Shufflevector => {
                        let extra =
                            self.extra_data::<FunctionInstructionShuffleVector>(instruction.data);
                        instruction.data = wip_extra.add_extra(FunctionInstructionShuffleVector {
                            lhs: instructions.map(extra.lhs),
                            rhs: instructions.map(extra.rhs),
                            mask: instructions.map(extra.mask),
                        });
                    }
                    T::Store | T::StoreAtomic => {
                        let extra = self.extra_data::<FunctionInstructionStore>(instruction.data);
                        instruction.data = wip_extra.add_extra(FunctionInstructionStore {
                            val: instructions.map(extra.val),
                            ptr: instructions.map(extra.ptr),
                            info: extra.info,
                        });
                    }
                    T::Switch => {
                        let mut extra =
                            self.extra_data_trail::<FunctionInstructionSwitch>(instruction.data);
                        let case_vals: Vec<Constant> = extra.trail.next(extra.data.cases_len, self);
                        let case_blocks: Vec<WipFunctionBlockIndex> =
                            extra.trail.next(extra.data.cases_len, self);
                        instruction.data = wip_extra.add_extra(FunctionInstructionSwitch {
                            val: instructions.map(extra.data.val),
                            default: extra.data.default,
                            cases_len: extra.data.cases_len,
                            weights: extra.data.weights,
                        });
                        wip_extra.append_slice(&case_vals);
                        wip_extra.append_slice(&case_blocks);
                    }
                    T::VaArg => {
                        let extra = self.extra_data::<FunctionInstructionVaArg>(instruction.data);
                        instruction.data = wip_extra.add_extra(FunctionInstructionVaArg {
                            list: instructions.map(extra.list),
                            type_: extra.type_,
                        });
                    }
                }
                function_instructions.push(instruction);
                let name = if self.strip {
                    if old_instruction_index.has_result_wip(self) {
                        String::EMPTY
                    } else {
                        String::NONE
                    }
                } else {
                    self.names[old_instruction_index.0 as usize]
                };
                names[new_instruction_index.0 as usize] = wip_name.map(self.builder, name, b".");

                if let Some(&location) = self.debug_locations.get(&old_instruction_index) {
                    debug_locations.insert(new_instruction_index, location);
                }

                if let Some(index) = self.debug_values.get_index_of(&old_instruction_index) {
                    debug_values[index] = new_instruction_index;
                }

                value_indices[new_instruction_index.0 as usize] = value_index;
                if old_instruction_index.has_result_wip(self) {
                    value_index += 1;
                }
            }
        }

        assert!(function_instructions.len() == final_instructions_len);
        let function = self.function.ptr(self.builder);
        function.instructions = function_instructions;
        function.extra = wip_extra.finish();
        function.blocks = blocks;
        function.names = names;
        function.value_indices = value_indices;
        function.strip = self.strip;
        function.debug_locations = debug_locations;
        function.debug_values = debug_values;
    }

    /// Frees the function's working state (Zig then sets `self.* = undefined`).
    // zig: Builder.zig:8052 deinit
    pub fn deinit(&mut self) {
        // zig: reference/Builder.zig:8546 deinit (Roc addition)
        self.entry_allocas = Vec::new();
        self.extra = Vec::new();
        self.debug_values = IndexMap::default();
        self.debug_locations = IndexMap::default();
        self.names = Vec::new();
        self.instructions = Vec::new();
        for b in &mut self.blocks {
            b.instructions = Vec::new();
        }
        self.blocks = Vec::new();
    }

    // zig: Builder.zig:8063 cmpTag
    pub(crate) fn cmp_tag(
        &mut self,
        tag: FunctionInstructionTag,
        lhs: Value,
        rhs: Value,
        name: &[u8],
    ) -> Value {
        use FunctionInstructionTag as T;
        match tag {
            T::FcmpFalse
            | T::FcmpFastFalse
            | T::FcmpFastOeq
            | T::FcmpFastOge
            | T::FcmpFastOgt
            | T::FcmpFastOle
            | T::FcmpFastOlt
            | T::FcmpFastOne
            | T::FcmpFastOrd
            | T::FcmpFastTrue
            | T::FcmpFastUeq
            | T::FcmpFastUge
            | T::FcmpFastUgt
            | T::FcmpFastUle
            | T::FcmpFastUlt
            | T::FcmpFastUne
            | T::FcmpFastUno
            | T::FcmpOeq
            | T::FcmpOge
            | T::FcmpOgt
            | T::FcmpOle
            | T::FcmpOlt
            | T::FcmpOne
            | T::FcmpOrd
            | T::FcmpTrue
            | T::FcmpUeq
            | T::FcmpUge
            | T::FcmpUgt
            | T::FcmpUle
            | T::FcmpUlt
            | T::FcmpUne
            | T::FcmpUno
            | T::IcmpEq
            | T::IcmpNe
            | T::IcmpSge
            | T::IcmpSgt
            | T::IcmpSle
            | T::IcmpSlt
            | T::IcmpUge
            | T::IcmpUgt
            | T::IcmpUle
            | T::IcmpUlt => {
                let lhs_ty = lhs.type_of_wip(self);
                assert!(lhs_ty == rhs.type_of_wip(self))
            }
            _ => unreachable!(),
        }
        let _ = lhs.type_of_wip(self).change_scalar(Type::I1, self.builder);
        self.ensure_unused_extra_capacity::<FunctionInstructionBinary>(1, 0);
        let data = self.add_extra_assume_capacity(FunctionInstructionBinary { lhs, rhs });
        let instruction = self.add_inst(Some(name), WipFunctionInstruction { tag, data });
        instruction.to_value()
    }

    // zig: Builder.zig:8128 phiTag
    pub(crate) fn phi_tag(
        &mut self,
        tag: FunctionInstructionTag,
        ty: Type,
        name: &[u8],
    ) -> WipFunctionWipPhi {
        match tag {
            FunctionInstructionTag::Phi | FunctionInstructionTag::PhiFast => {
                assert!(ty.is_sized(self.builder))
            }
            _ => unreachable!(),
        }
        let incoming = self.cursor.block.ptr_const(self).incoming;
        assert!(incoming > 0);
        self.ensure_unused_extra_capacity::<FunctionInstructionPhi>(1, incoming as usize * 2);
        let data = self.add_extra_assume_capacity(FunctionInstructionPhi { type_: ty });
        let instruction = self.add_inst(Some(name), WipFunctionInstruction { tag, data });
        self.extra
            .resize(self.extra.len() + incoming as usize * 2, 0);
        WipFunctionWipPhi {
            block: self.cursor.block,
            instruction,
        }
    }

    // zig: Builder.zig:8149 selectTag
    pub(crate) fn select_tag(
        &mut self,
        tag: FunctionInstructionTag,
        cond: Value,
        lhs: Value,
        rhs: Value,
        name: &[u8],
    ) -> Value {
        match tag {
            FunctionInstructionTag::Select | FunctionInstructionTag::SelectFast => {
                assert!(cond.type_of_wip(self).scalar_type(self.builder) == Type::I1);
                let lhs_ty = lhs.type_of_wip(self);
                assert!(lhs_ty == rhs.type_of_wip(self));
            }
            _ => unreachable!(),
        }
        self.ensure_unused_extra_capacity::<FunctionInstructionSelect>(1, 0);
        let data = self.add_extra_assume_capacity(FunctionInstructionSelect { cond, lhs, rhs });
        let instruction = self.add_inst(Some(name), WipFunctionInstruction { tag, data });
        instruction.to_value()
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

    // zig: Builder.zig:8188 addInst
    pub(crate) fn add_inst(
        &mut self,
        name: Option<&[u8]>,
        instruction: WipFunctionInstruction,
    ) -> FunctionInstructionIndex {
        // zig: reference/Builder.zig:8687 addInst (Roc addition)
        self.add_inst_inner(name, instruction, false)
    }

    // zig: reference/Builder.zig:8690 addInstInner (Roc addition)
    fn add_inst_inner(
        &mut self,
        name: Option<&[u8]>,
        instruction: WipFunctionInstruction,
        force_debug_location: bool,
    ) -> FunctionInstructionIndex {
        let block = self.cursor.block.0 as usize;
        self.instructions.reserve(1);
        if !self.strip {
            self.names.reserve(1);
            self.debug_locations.reserve(1);
        }
        self.blocks[block].instructions.reserve(1);
        let final_name = match name {
            Some(n) => {
                if self.strip {
                    String::EMPTY
                } else {
                    self.builder.string(n)
                }
            }
            None => String::NONE,
        };

        let index = FunctionInstructionIndex(u32::try_from(self.instructions.len()).unwrap());
        self.instructions.push(instruction);
        if !self.strip {
            self.names.push(final_name);
            if force_debug_location
                || self.blocks[block].instructions.is_empty()
                || self.debug_location != self.prev_debug_location
            {
                self.debug_locations.insert(index, self.debug_location);
                self.prev_debug_location = self.debug_location;
            }
        }
        self.blocks[block]
            .instructions
            .insert(self.cursor.instruction as usize, index);
        self.cursor.instruction += 1;
        index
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
    // zig: reference/Builder.zig:8805 extraData (Roc addition: `pub`)
    pub fn extra_data<T: ExtraData>(&self, index: FunctionInstructionExtraIndex) -> T {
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

/// The anonymous type of the `instructions` local of `WipFunction.finish`:
/// the final index of every wip instruction.
struct WipFunctionFinishInstructions {
    items: Vec<FunctionInstructionIndex>,
}

impl WipFunctionFinishInstructions {
    fn map(&self, val: Value) -> Value {
        if val == Value::NONE {
            return Value::NONE;
        }
        match val.unwrap() {
            ValueUnwrapResult::Instruction(instruction) => {
                self.items[instruction.0 as usize].to_value()
            }
            ValueUnwrapResult::Constant(constant) => constant.to_value(),
            ValueUnwrapResult::Metadata(metadata) => metadata.to_value(),
        }
    }
}

/// The anonymous type of the `wip_extra` local of `WipFunction.finish`: the
/// final function's extra array, filled front to back.
struct WipFunctionFinishWipExtra {
    /// Zig default: `0`.
    index: FunctionInstructionExtraIndex,
    items: Vec<u32>,
}

impl WipFunctionFinishWipExtra {
    fn add_extra<T: ExtraData>(&mut self, extra: T) -> FunctionInstructionExtraIndex {
        let result = self.index;
        let mut words = Vec::with_capacity(T::LEN);
        extra.to_extra(&mut words);
        for word in words {
            self.items[self.index as usize] = word;
            self.index += 1;
        }
        result
    }

    /// Upstream rejects `Value` slices at compile time (they must go through
    /// `append_mapped_values`); callers here never pass one.
    fn append_slice<T: ExtraWord>(&mut self, slice: &[T]) {
        let start = self.index as usize;
        for (extra, &item) in self.items[start..start + slice.len()].iter_mut().zip(slice) {
            *extra = item.to_word();
        }
        self.index += u32::try_from(slice.len()).unwrap();
    }

    fn append_mapped_values(&mut self, vals: &[Value], ctx: &WipFunctionFinishInstructions) {
        let start = self.index as usize;
        for (extra, &val) in self.items[start..start + vals.len()].iter_mut().zip(vals) {
            *extra = ctx.map(val).0;
        }
        self.index += u32::try_from(vals.len()).unwrap();
    }

    fn finish(self) -> Vec<u32> {
        assert!(self.index as usize == self.items.len());
        self.items
    }
}

/// The anonymous type of the `wip_name` local of `WipFunction.finish`:
/// assigns numbers to unnamed values and makes names unique. Upstream keeps
/// the `*Builder` in the struct; the port passes it to `map`.
struct WipFunctionFinishWipName {
    /// Zig default: `@fromBackingInt(0)`.
    next_name: String,
    next_unique_name: HashMap<String, String>,
}

impl WipFunctionFinishWipName {
    /// Upstream interns the unique name with
    /// `builder.fmt("{f}{s}{f}", .{ name.fmtRaw(builder), sep, counter.fmtRaw(builder) })`;
    /// the port assembles the same bytes and interns them with
    /// `builder.string`, which leaves the builder in the same state.
    fn map(&mut self, builder: &mut Builder, name: String, sep: &[u8]) -> String {
        match name {
            String::NONE => String::NONE,
            String::EMPTY => {
                assert!(self.next_name != String::NONE);
                let result = self.next_name;
                self.next_name = String(self.next_name.0 + 1);
                result
            }
            _ => {
                assert!(!name.is_anon());
                if let Entry::Vacant(gop) = self.next_unique_name.entry(name) {
                    gop.insert(String(0));
                    return name;
                }

                loop {
                    let counter = self.next_unique_name.get_mut(&name).unwrap();
                    *counter = String(counter.0 + 1);
                    let counter = *counter;
                    let mut unique_bytes = name.slice(builder).unwrap().to_vec();
                    unique_bytes.extend_from_slice(sep);
                    unique_bytes.extend_from_slice(counter.fmt_raw(builder).to_string().as_bytes());
                    let unique_name = builder.string(&unique_bytes);
                    if let Entry::Vacant(unique_gop) = self.next_unique_name.entry(unique_name) {
                        unique_gop.insert(String(0));
                        return unique_name;
                    }
                }
            }
        }
    }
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

    fn test_builder() -> Builder {
        let target = Target::x86_64_linux_gnu();
        Builder::init(Options {
            strip: true,
            name: b"",
            ..Options::new(&target)
        })
    }

    /// Adds a function through `Builder::add_function`.
    fn add_test_function(builder: &mut Builder, ty: Type, name: &[u8]) -> FunctionIndex {
        let name = builder.strtab_string(name);
        builder.add_function(ty, name, AddrSpace::DEFAULT)
    }

    fn loc(line: u32, column: u32) -> DebugLocation {
        DebugLocation::Location(DebugLocationLocation {
            line,
            column,
            scope: MetadataOptional::NONE,
            inlined_at: MetadataOptional::NONE,
        })
    }

    /// Prints a finished function in the format of the Zig reference program
    /// (see `finish_matches_zig_*`): blocks, then one line per instruction
    /// (`index tag data value_index name [@line:column]`), the extra array and
    /// the debug values. Upstream leaves `ret void`/`unreachable` data and the
    /// padding bits of packed info words undefined, so they are printed as
    /// `U` and masked.
    fn dump(builder: &Builder, function_index: FunctionIndex) -> std::string::String {
        use FunctionInstructionTag as T;
        use std::fmt::Write as _;
        let function = function_index.ptr_const(builder);
        let mut out = std::string::String::new();
        writeln!(out, "strip {}", function.strip).unwrap();
        out.push_str("blocks:");
        for block in &function.blocks {
            write!(out, " {}", block.instruction.0).unwrap();
        }
        out.push('\n');
        let memory_access_info_mask: u32 = (1 << 19) - 1;
        let mut extra = function.extra.clone();
        for instruction in &function.instructions {
            let data = instruction.data as usize;
            match instruction.tag {
                T::Load
                | T::LoadAtomic
                | T::Store
                | T::StoreAtomic
                | T::Cmpxchg
                | T::CmpxchgWeak
                | T::Atomicrmw => extra[data] &= memory_access_info_mask,
                T::Call
                | T::CallFast
                | T::MusttailCall
                | T::MusttailCallFast
                | T::NotailCall
                | T::NotailCallFast
                | T::TailCall
                | T::TailCallFast => extra[data] &= (1 << 11) - 1,
                T::Alloca | T::AllocaInalloca => extra[data + 2] &= (1 << 30) - 1,
                _ => {}
            }
        }
        for (index, instruction) in function.instructions.iter().enumerate() {
            write!(out, "{index} {} ", instruction.tag.name()).unwrap();
            match instruction.tag {
                T::RetVoid | T::Unreachable => out.push('U'),
                T::Fence => write!(out, "{}", instruction.data & memory_access_info_mask).unwrap(),
                _ => write!(out, "{}", instruction.data).unwrap(),
            }
            write!(out, " v{} ", function.value_indices[index]).unwrap();
            let name = function.names[index];
            if name == String::NONE {
                out.push_str("none");
            } else if let Some(bytes) = name.slice(builder) {
                write!(out, "\"{}\"", std::str::from_utf8(bytes).unwrap()).unwrap();
            } else {
                write!(out, "%{}", name.0).unwrap();
            }
            let instruction_index = FunctionInstructionIndex(u32::try_from(index).unwrap());
            match function.debug_locations.get(&instruction_index) {
                None => {}
                Some(DebugLocation::NoLocation) => out.push_str(" @none"),
                Some(DebugLocation::Location(location)) => {
                    write!(out, " @{}:{}", location.line, location.column).unwrap()
                }
            }
            out.push('\n');
        }
        out.push_str("extra:");
        for word in extra {
            write!(out, " {word}").unwrap();
        }
        out.push('\n');
        out.push_str("debug_values:");
        for value in &function.debug_values {
            write!(out, " {}", value.0).unwrap();
        }
        out.push('\n');
        out
    }

    /// The result type of every instruction in block order, skipping
    /// `block` pseudo-instructions, computed from the wip function.
    fn wip_types(wip: &mut WipFunction<'_>) -> Vec<Type> {
        // In the final block order: `finish` starts with these two steps, and
        // running them again there changes nothing.
        wip.flush_entry_allocas();
        wip.layout_blocks_in_reverse_postorder();
        let mut types = Vec::new();
        for block in 0..wip.blocks.len() {
            for index in 0..wip.blocks[block].instructions.len() {
                let instruction = wip.blocks[block].instructions[index];
                types.push(instruction.type_of_wip(wip));
            }
        }
        types
    }

    /// The same list computed from the finished function with `typeOf`.
    fn final_types(builder: &mut Builder, function_index: FunctionIndex) -> Vec<Type> {
        let len = function_index.ptr_const(builder).instructions.len();
        let params_len = function_index
            .type_of(builder)
            .function_parameters(builder)
            .len();
        let mut types = Vec::new();
        for index in params_len..len {
            let instruction = FunctionInstructionIndex(u32::try_from(index).unwrap());
            if function_index.ptr_const(builder).instructions[index].tag
                == FunctionInstructionTag::Block
            {
                assert_eq!(instruction.type_of(function_index, builder), Type::LABEL);
                continue;
            }
            types.push(instruction.type_of(function_index, builder));
        }
        types
    }

    // The `ZIG_*` constants are the output of `scripts/zig-probes/wip_finish.zig`
    // (`scripts/zig-probes/run.sh scripts/zig-probes/wip_finish.zig`), which
    // builds the same three functions with the reference builder in one
    // builder, in the order `fa`, `fb`, `fc`. Since the reference lays
    // blocks out in reverse postorder, `fb` and `fc` list their blocks in
    // that order rather than in creation order.

    /// Zig reference output for function `fa` (every instruction that needs no
    /// constant operand, names, debug locations, cursor insertion).
    const ZIG_FA: &str = "\
strip false\n\
blocks: 9 72 74 76 78\n\
0 arg 0 v0 %0\n\
1 arg 1 v1 %1\n\
2 arg 2 v2 %2\n\
3 arg 3 v3 %3\n\
4 arg 4 v4 %4\n\
5 arg 5 v5 %5\n\
6 arg 6 v6 %6\n\
7 arg 7 v7 %7\n\
8 arg 8 v8 %8\n\
9 block 0 v9 \"entry\"\n\
10 add 0 v9 \"x\" @1:1\n\
11 add 2 v10 \"early\" @9:9\n\
12 add nsw 4 v11 \"x.1\"\n\
13 sub 6 v12 %9\n\
14 mul nuw 8 v13 \"x.1.1\" @2:5\n\
15 and 10 v14 \"m\"\n\
16 or 12 v15 \"m.1\"\n\
17 xor 14 v16 \"m.2\"\n\
18 shl nsw 16 v17 %10\n\
19 lshr exact 18 v18 %11\n\
20 ashr 20 v19 %12\n\
21 udiv exact 22 v20 %13\n\
22 sdiv 24 v21 %14\n\
23 urem 26 v22 %15\n\
24 srem 28 v23 %16\n\
25 fadd fast 30 v24 \"fl\"\n\
26 fsub 32 v25 \"fl.1\"\n\
27 fmul 34 v26 \"fl.2\"\n\
28 fdiv fast 36 v27 %17\n\
29 frem 38 v28 %18\n\
30 fneg 3 v29 \"neg\"\n\
31 fneg fast 8 v30 \"neg.1\"\n\
32 icmp eq 40 v31 \"cmp\"\n\
33 icmp slt 42 v32 \"cmp.1\"\n\
34 fcmp fast olt 44 v33 \"cmp.2\"\n\
35 fcmp ord 46 v34 %19\n\
36 extractelement 48 v35 \"ee\"\n\
37 insertelement 50 v36 \"ie\"\n\
38 shufflevector 53 v37 \"sv\"\n\
39 extractvalue 56 v38 \"ev\"\n\
40 insertvalue 59 v39 \"iv\"\n\
41 alloca 63 v40 \"al\"\n\
42 alloca inalloca 66 v41 \"al.1\"\n\
43 load 69 v42 \"ld\"\n\
44 load atomic 72 v43 \"ld.1\"\n\
45 store 75 v44 none\n\
46 store atomic 78 v44 none\n\
47 fence 516670 v44 none\n\
48 cmpxchg weak 81 v44 \"cx\"\n\
49 cmpxchg 85 v45 \"cx.1\"\n\
50 atomicrmw 89 v46 \"rmw\"\n\
51 atomicrmw 92 v47 \"rmw.1\"\n\
52 getelementptr inbounds 95 v48 \"g\"\n\
53 getelementptr 100 v49 \"g.1\"\n\
54 trunc 104 v50 \"t\"\n\
55 trunc nuw nsw 106 v51 \"t.1\"\n\
56 zext 108 v52 \"z\"\n\
57 sext 110 v53 \"z.1\"\n\
58 ptrtoint 112 v54 \"pi\"\n\
59 inttoptr 114 v55 \"ip\"\n\
60 addrspacecast 116 v56 \"asc\"\n\
61 fptosi 118 v57 %20\n\
62 sitofp 120 v58 %21\n\
63 fpext 122 v59 %22\n\
64 select 124 v60 \"sel\"\n\
65 select fast 127 v61 \"sel.1\"\n\
66 call 130 v62 \"r\"\n\
67 tail call 136 v63 none\n\
68 musttail call fast 143 v63 none\n\
69 notail call 151 v63 \"nt\"\n\
70 va_arg 157 v64 \"va\"\n\
71 br 1 v65 none\n\
72 block 1 v65 \"next\"\n\
73 br_cond 159 v65 none @none\n\
74 block 1 v65 \"other\"\n\
75 indirectbr 163 v65 none @none\n\
76 block 2 v65 \"join\"\n\
77 switch 167 v65 none @4:2\n\
78 block 2 v65 \"last\"\n\
79 ret 0 v65 none @4:2\n\
extra: 0 1 0 0 10 1 12 0 0 1 0 1 0 1 0 1 0 1 0 1 0 1 0 1 0 1 0 1 0 1 3 3 3 3 8 8 3 3 3 3 0 1 4 4 3 3 8 8 4 0 4 0 1 4 4 4 5 1 1 5 39 1 1 17 1073741827 2 18 0 63 16510 17 2 16831 17 2 16510 0 2 516991 0 2 20223 2 0 1 518974 2 0 1 516418 2 0 17153 2 3 17 2 2 0 1 17 2 1 4 0 14 0 15 54 17 54 18 2 18 0 21 2 22 3 17 0 3 3 4 7 0 1 7 3 3 0 0 30 6 1 0 8 0 31 6 2 66 2 0 0 32 6 3 0 1 3 0 0 30 6 1 0 2 17 7 3 2 2147483648 2 2 3 4 0 4 0 2147483648\n\
debug_values: 10 0\n\
";

    /// Zig reference output for function `fb` (strip mode).
    const ZIG_FB: &str = "\
strip true\n\
blocks: 3 9 11\n\
0 arg 0 v0 %0\n\
1 arg 1 v1 %1\n\
2 arg 2 v2 %2\n\
3 block 0 v3 %3\n\
4 add 0 v3 %4\n\
5 store 2 v4 none\n\
6 call 5 v4 none\n\
7 call 11 v4 %5\n\
8 br_cond 17 v5 none\n\
9 block 1 v5 %6\n\
10 ret void U v5 none\n\
11 block 1 v5 %7\n\
12 unreachable U v5 none\n\
extra: 0 0 516222 4 1 0 0 34 1 1 4 0 0 30 1 1 4 2 2 1 2147483649\n\
debug_values:\n\
";

    /// Zig reference output for function `fc` (phi, switch cases, branch
    /// weights, memory intrinsics, constant operands).
    const ZIG_FC: &str = "\
strip false\n\
blocks: 3 11 13 16\n\
0 arg 0 v0 %0\n\
1 arg 1 v1 %1\n\
2 arg 2 v2 %2\n\
3 block 0 v3 \"entry\"\n\
4 call 0 v3 none @none\n\
5 call 9 v3 none\n\
6 call 18 v3 none\n\
7 call 27 v3 none\n\
8 add 36 v3 \"k\"\n\
9 call 38 v4 none\n\
10 br_cond 44 v4 none\n\
11 block 1 v4 \"right\"\n\
12 switch 48 v4 none @none\n\
13 block 2 v4 \"left\"\n\
14 phi 56 v4 \"lp\" @none\n\
15 br_cond 61 v5 none\n\
16 block 4 v5 \"merge\"\n\
17 phi fast 65 v5 %3 @none\n\
18 ret 17 v6 none\n\
extra: 0 3 36 1610612739 4 1 1 0 1073741824 0 9 36 1610612740 4 1 1 0 1073741825 0 10 36 1610612741 4 1 1 0 1073741824 0 14 37 1610612742 4 1 1073741829 0 1073741825 0 1073741830 1024 0 38 1610612743 1 1073741825 2 2 1 4 8 3 2 2147483649 3 9 2 3 17 0 8 0 1 2 3 3 5 17 8 8 14 14 1 1 2 2\n\
debug_values:\n\
";

    /// Builds `fa`, the same function the Zig reference program builds, and
    /// returns the builder and function before `finish`.
    fn build_fa(b: &mut Builder) -> (FunctionIndex, Vec<Type>, [MetadataOptional; 3]) {
        let v4i32 = b.vector_type(TypeVectorKind::Normal, 4, Type::I32);
        let v4f = b.vector_type(TypeVectorKind::Normal, 4, Type::FLOAT);
        let s_ty = b.struct_type(TypeStructureKind::Normal, &[Type::I32, Type::I64]);
        let a4 = Alignment::from_byte_units(4);

        let ty = b.fn_type(
            Type::I32,
            &[
                Type::I32,
                Type::I32,
                Type::PTR,
                Type::FLOAT,
                v4i32,
                s_ty,
                Type::PTR,
                Type::I1,
                v4f,
            ],
            TypeFunctionKind::Normal,
        );
        let fi = add_test_function(b, ty, b"fa");
        let mut wip = WipFunction::init(
            b,
            WipFunctionInitOptions {
                function: fi,
                strip: false,
            },
        );
        let a = wip.arg(0);
        let bb = wip.arg(1);
        let p = wip.arg(2);
        let f = wip.arg(3);
        let v = wip.arg(4);
        let s = wip.arg(5);
        let callee = wip.arg(6);
        let c = wip.arg(7);
        let vf = wip.arg(8);

        let entry = wip.block(0, b"entry");
        let next = wip.block(1, b"next");
        let other = wip.block(1, b"other");
        let join = wip.block(2, b"join");
        let last = wip.block(2, b"last");

        use FunctionInstructionTag as T;
        wip.cursor = WipFunctionCursor {
            block: entry,
            instruction: 0,
        };
        wip.debug_location = loc(1, 1);
        let x = wip.bin(T::Add, a, bb, b"x");
        let x1 = wip.bin(T::AddNsw, x, bb, b"x");
        wip.bin(T::Sub, x1, a, b"");
        wip.debug_location = loc(2, 5);
        wip.bin(T::MulNuw, a, bb, b"x.1");
        wip.bin(T::And, a, bb, b"m");
        wip.bin(T::Or, a, bb, b"m");
        wip.bin(T::Xor, a, bb, b"m");
        wip.bin(T::ShlNsw, a, bb, b"");
        wip.bin(T::LshrExact, a, bb, b"");
        wip.bin(T::Ashr, a, bb, b"");
        wip.bin(T::UdivExact, a, bb, b"");
        wip.bin(T::Sdiv, a, bb, b"");
        wip.bin(T::Urem, a, bb, b"");
        wip.bin(T::Srem, a, bb, b"");
        wip.bin(T::FaddFast, f, f, b"fl");
        wip.bin(T::Fsub, f, f, b"fl");
        wip.bin(T::Fmul, vf, vf, b"fl");
        wip.bin(T::FdivFast, f, f, b"");
        wip.bin(T::Frem, f, f, b"");
        wip.un(T::Fneg, f, b"neg");
        wip.un(T::FnegFast, vf, b"neg");
        wip.icmp(IntegerCondition::Eq, a, bb, b"cmp");
        wip.icmp(IntegerCondition::Slt, v, v, b"cmp");
        wip.fcmp(FastMathKind::Fast, FloatCondition::Olt, f, f, b"cmp");
        wip.fcmp(FastMathKind::Normal, FloatCondition::Ord, vf, vf, b"");
        wip.extract_element(v, a, b"ee");
        wip.insert_element(v, a, bb, b"ie");
        wip.shuffle_vector(v, v, v, b"sv");
        let ev = wip.extract_value(s, &[1], b"ev");
        wip.insert_value(s, ev, &[1], b"iv");
        wip.alloca(
            FunctionInstructionAllocaKind::Normal,
            Type::I32,
            Value::NONE,
            a4,
            AddrSpace::DEFAULT,
            b"al",
        );
        wip.alloca(
            FunctionInstructionAllocaKind::Inalloca,
            Type::I64,
            a,
            Alignment::DEFAULT,
            AddrSpace::DEFAULT,
            b"al",
        );
        wip.load(MemoryAccessKind::Normal, Type::I32, p, a4, b"ld");
        wip.load_atomic(
            MemoryAccessKind::Volatile,
            Type::I32,
            p,
            SyncScope::Singlethread,
            AtomicOrdering::Acquire,
            a4,
            b"ld",
        );
        wip.store(MemoryAccessKind::Normal, a, p, a4);
        wip.store_atomic(
            MemoryAccessKind::Volatile,
            a,
            p,
            SyncScope::System,
            AtomicOrdering::SeqCst,
            Alignment::DEFAULT,
        );
        wip.fence(SyncScope::Singlethread, AtomicOrdering::Release);
        wip.cmpxchg(
            FunctionInstructionCmpXchgKind::Weak,
            MemoryAccessKind::Volatile,
            p,
            a,
            bb,
            SyncScope::System,
            AtomicOrdering::AcqRel,
            AtomicOrdering::Acquire,
            a4,
            b"cx",
        );
        wip.cmpxchg(
            FunctionInstructionCmpXchgKind::Strong,
            MemoryAccessKind::Normal,
            p,
            a,
            bb,
            SyncScope::Singlethread,
            AtomicOrdering::SeqCst,
            AtomicOrdering::Monotonic,
            Alignment::DEFAULT,
            b"cx",
        );
        wip.atomicrmw(
            MemoryAccessKind::Normal,
            FunctionInstructionAtomicRmwOperation::Add,
            p,
            a,
            SyncScope::System,
            AtomicOrdering::Monotonic,
            Alignment::DEFAULT,
            b"rmw",
        );
        wip.atomicrmw(
            MemoryAccessKind::Volatile,
            FunctionInstructionAtomicRmwOperation::Xchg,
            p,
            f,
            SyncScope::Singlethread,
            AtomicOrdering::SeqCst,
            a4,
            b"rmw",
        );
        wip.gep(
            FunctionInstructionGetElementPtrKind::Inbounds,
            Type::I32,
            p,
            &[a, bb],
            b"g",
        );
        wip.gep(
            FunctionInstructionGetElementPtrKind::Normal,
            Type::I32,
            p,
            &[v],
            b"g",
        );
        let t = wip.cast(T::Trunc, a, Type::I8, b"t");
        wip.cast(T::TruncNuwNsw, a, Type::I16, b"t");
        wip.cast(T::Zext, t, Type::I32, b"z");
        wip.cast(T::Sext, t, Type::I64, b"z");
        assert_eq!(wip.cast(T::Bitcast, a, Type::I32, b"same"), a);
        wip.cast(T::Ptrtoint, p, Type::I64, b"pi");
        wip.cast(T::Inttoptr, a, Type::PTR, b"ip");
        wip.cast(T::Addrspacecast, p, Type::PTR_ADDRSPACE_4, b"asc");
        wip.cast(T::Fptosi, f, Type::I32, b"");
        wip.cast(T::Sitofp, a, Type::FLOAT, b"");
        wip.cast(T::Fpext, f, Type::DOUBLE, b"");
        wip.select(FastMathKind::Normal, c, a, bb, b"sel");
        wip.select(FastMathKind::Fast, c, f, f, b"sel");
        let fn1 = wip
            .builder
            .fn_type(Type::I32, &[Type::I32], TypeFunctionKind::Normal);
        let r = wip.call(
            FunctionInstructionCallKind::Normal,
            CallConv::DEFAULT,
            FunctionAttributes::NONE,
            fn1,
            callee,
            &[a],
            b"r",
        );
        let fn_void = wip.builder.fn_type(
            Type::VOID,
            &[Type::I32, Type::PTR],
            TypeFunctionKind::Normal,
        );
        wip.call(
            FunctionInstructionCallKind::Tail,
            CallConv::FASTCC,
            FunctionAttributes::NONE,
            fn_void,
            callee,
            &[r, p],
            b"ignored",
        );
        let fn_va = wip
            .builder
            .fn_type(Type::VOID, &[Type::I32], TypeFunctionKind::Vararg);
        wip.call(
            FunctionInstructionCallKind::MusttailFast,
            CallConv::DEFAULT,
            FunctionAttributes::NONE,
            fn_va,
            callee,
            &[a, bb, f],
            b"",
        );
        wip.call(
            FunctionInstructionCallKind::Notail,
            CallConv::DEFAULT,
            FunctionAttributes::NONE,
            fn1,
            callee,
            &[a],
            b"nt",
        );
        wip.va_arg(p, Type::I32, b"va");
        let debug_values = [wip.debug_value(x), wip.debug_value(x), wip.debug_value(a)];
        wip.br(next);

        wip.cursor = WipFunctionCursor {
            block: entry,
            instruction: 1,
        };
        wip.debug_location = loc(9, 9);
        wip.bin(T::Add, a, a, b"early");
        wip.debug_location = DebugLocation::NoLocation;

        wip.cursor = WipFunctionCursor {
            block: next,
            instruction: 0,
        };
        wip.br_cond(c, join, other, WipFunctionBrCondWeights::None);

        wip.cursor = WipFunctionCursor {
            block: other,
            instruction: 0,
        };
        wip.indirectbr(p, &[join, last]);

        wip.cursor = WipFunctionCursor {
            block: join,
            instruction: 0,
        };
        wip.debug_location = loc(4, 2);
        let sw = wip.switch(a, last, 0, FunctionInstructionBrCondWeights::NONE);
        sw.finish(&mut wip);

        wip.cursor = WipFunctionCursor {
            block: last,
            instruction: 0,
        };
        wip.ret(a);

        let types = wip_types(&mut wip);
        wip.finish();
        wip.deinit();
        (fi, types, debug_values)
    }

    #[test]
    fn finish_matches_zig_every_instruction() {
        let mut b = test_builder();
        let (fi, wip_types, debug_values) = build_fa(&mut b);
        assert_eq!(dump(&b, fi), ZIG_FA);
        assert_eq!(
            debug_values.map(|value| value.to_bits()),
            [1610612736, 1610612736, 1610612737]
        );
        assert_eq!(final_types(&mut b, fi), wip_types);
    }

    /// Builds and finishes `fb` (strip mode), after `fa` in the same builder
    /// like the Zig reference program.
    fn build_fb(b: &mut Builder) -> (FunctionIndex, Vec<Type>) {
        let ty = b.fn_type(
            Type::VOID,
            &[Type::I32, Type::PTR, Type::I1],
            TypeFunctionKind::Normal,
        );
        let fi = add_test_function(b, ty, b"fb");
        let mut wip = WipFunction::init(
            b,
            WipFunctionInitOptions {
                function: fi,
                strip: true,
            },
        );
        let a = wip.arg(0);
        let p = wip.arg(1);
        let c = wip.arg(2);
        let entry = wip.block(0, b"entry");
        let dead = wip.block(1, b"dead");
        let done = wip.block(1, b"done");
        assert!(wip.names.is_empty());
        assert!(wip.blocks.iter().all(|block| block.name == String::EMPTY));
        wip.cursor = WipFunctionCursor {
            block: entry,
            instruction: 0,
        };
        wip.debug_location = loc(1, 1);
        let x = wip.bin(FunctionInstructionTag::Add, a, a, b"named");
        wip.store(MemoryAccessKind::Normal, x, p, Alignment::DEFAULT);
        let fn_void = wip
            .builder
            .fn_type(Type::VOID, &[Type::I32], TypeFunctionKind::Normal);
        wip.call(
            FunctionInstructionCallKind::Normal,
            CallConv::DEFAULT,
            FunctionAttributes::NONE,
            fn_void,
            p,
            &[x],
            b"n",
        );
        let fn1 = wip
            .builder
            .fn_type(Type::I32, &[Type::I32], TypeFunctionKind::Normal);
        wip.call(
            FunctionInstructionCallKind::Normal,
            CallConv::DEFAULT,
            FunctionAttributes::NONE,
            fn1,
            p,
            &[x],
            b"n",
        );
        assert_eq!(wip.debug_value(x), MetadataOptional::NONE);
        wip.br_cond(c, dead, done, WipFunctionBrCondWeights::Unpredictable);
        wip.cursor = WipFunctionCursor {
            block: dead,
            instruction: 0,
        };
        wip.unreachable();
        wip.cursor = WipFunctionCursor {
            block: done,
            instruction: 0,
        };
        wip.ret_void();
        assert!(wip.names.is_empty());
        assert!(wip.debug_locations.is_empty());
        let wip_types = wip_types(&mut wip);
        wip.finish();
        wip.deinit();
        (fi, wip_types)
    }

    #[test]
    fn finish_matches_zig_strip() {
        let mut b = test_builder();
        build_fa(&mut b);
        let (fi, wip_types) = build_fb(&mut b);
        assert_eq!(dump(&b, fi), ZIG_FB);
        assert_eq!(final_types(&mut b, fi), wip_types);
    }

    #[test]
    fn finish_matches_zig_phi_switch_weights_intrinsics() {
        let mut b = test_builder();
        build_fa(&mut b);
        build_fb(&mut b);
        let a4 = Alignment::from_byte_units(4);
        let ty = b.fn_type(
            Type::I32,
            &[Type::I32, Type::PTR, Type::I1],
            TypeFunctionKind::Normal,
        );
        let fi = add_test_function(&mut b, ty, b"fc");
        let mut wip = WipFunction::init(
            &mut b,
            WipFunctionInitOptions {
                function: fi,
                strip: false,
            },
        );
        let a = wip.arg(0);
        let p = wip.arg(1);
        let c = wip.arg(2);
        let entry = wip.block(0, b"entry");
        let left = wip.block(2, b"left");
        let right = wip.block(1, b"right");
        let merge = wip.block(4, b"merge");
        wip.cursor = WipFunctionCursor {
            block: entry,
            instruction: 0,
        };
        wip.call_mem_cpy(
            p,
            a4,
            p,
            Alignment::DEFAULT,
            a,
            MemoryAccessKind::Normal,
            false,
        );
        wip.call_mem_cpy(p, a4, p, a4, a, MemoryAccessKind::Volatile, true);
        wip.call_mem_move(p, Alignment::DEFAULT, p, a4, a, MemoryAccessKind::Normal);
        let zero = wip.builder.int_value(Type::I8, 0);
        wip.call_mem_set(p, a4, zero, a, MemoryAccessKind::Volatile, false);
        let seven = wip.builder.int_value(Type::I32, 7);
        let k = wip.bin(FunctionInstructionTag::Add, a, seven, b"k");
        wip.call_intrinsic_assume_cold();
        let three = wip.builder.int_value(Type::I32, 3);
        assert_eq!(wip.debug_value(three).to_bits(), 536870913);
        wip.br_cond(c, left, right, WipFunctionBrCondWeights::ThenLikely);
        wip.cursor = WipFunctionCursor {
            block: right,
            instruction: 0,
        };
        let mut sw = wip.switch(k, merge, 2, FunctionInstructionBrCondWeights::UNPREDICTABLE);
        let one = wip.builder.int_const(Type::I32, 1);
        sw.add_case(one, left, &mut wip);
        let two = wip.builder.int_const(Type::I32, 2);
        sw.add_case(two, merge, &mut wip);
        sw.finish(&mut wip);
        wip.cursor = WipFunctionCursor {
            block: left,
            instruction: 0,
        };
        let lp = wip.phi(Type::I32, b"lp");
        wip.br_cond(c, merge, merge, WipFunctionBrCondWeights::ElseLikely);
        lp.finish(&[a, k], &[entry, right], &mut wip);
        wip.cursor = WipFunctionCursor {
            block: merge,
            instruction: 0,
        };
        let mp = wip.phi_fast(Type::I32, b"");
        mp.finish(
            &[k, k, lp.to_value(), lp.to_value()],
            &[right, right, left, left],
            &mut wip,
        );
        wip.ret(mp.to_value());
        let wip_types = wip_types(&mut wip);
        wip.finish();
        wip.deinit();
        assert_eq!(dump(&b, fi), ZIG_FC);
        assert_eq!(final_types(&mut b, fi), wip_types);
    }

    #[test]
    fn wip_state_before_finish() {
        let mut b = test_builder();
        let ty = b.fn_type(
            Type::VOID,
            &[Type::I32, Type::I1, Type::PTR],
            TypeFunctionKind::Normal,
        );
        let fi = add_test_function(&mut b, ty, b"f");
        let mut wip = WipFunction::init(
            &mut b,
            WipFunctionInitOptions {
                function: fi,
                strip: false,
            },
        );
        assert_eq!(wip.instructions.len(), 3);
        assert_eq!(wip.names, [String::EMPTY; 3]);
        let a = wip.arg(0);
        let c = wip.arg(1);
        let p = wip.arg(2);
        let entry = wip.block(0, b"entry");
        let target = wip.block(3, b"target");
        assert_eq!(entry, WipFunctionBlockIndex::ENTRY);
        wip.cursor = WipFunctionCursor {
            block: entry,
            instruction: 0,
        };
        let sum = wip.bin(FunctionInstructionTag::Add, a, a, b"sum");
        assert_eq!(sum, Value(3));
        assert!(FunctionInstructionIndex(3).has_result_wip(&mut wip));
        assert_eq!(sum.type_of_wip(&mut wip), Type::I32);
        assert_eq!(c.type_of_wip(&mut wip), Type::I1);
        let cmp = wip.icmp(IntegerCondition::Ne, sum, a, b"");
        assert_eq!(cmp.type_of_wip(&mut wip), Type::I1);
        assert_eq!(wip.extra, [Value(0).0, Value(0).0, sum.0, a.0]);

        let sw = wip.switch(a, target, 2, FunctionInstructionBrCondWeights::NONE);
        // The two cases' constant and block words are reserved after the
        // `Switch` struct.
        assert_eq!(wip.extra.len(), 4 + 4 + 4);
        assert_eq!(wip.blocks[1].branches, 1);
        assert_eq!(sw.index, 0);
        let switch = FunctionInstructionIndex(5);
        assert!(!switch.has_result_wip(&mut wip));
        assert!(switch.is_terminator_wip(&wip));
        assert_eq!(switch.type_of_wip(&mut wip), Type::NONE);

        // Inserting before the cursor shifts later instructions in the block.
        wip.cursor.instruction = 0;
        let first = wip.va_arg(p, Type::I64, b"first");
        assert_eq!(
            wip.blocks[0].instructions,
            [
                FunctionInstructionIndex(6),
                FunctionInstructionIndex(3),
                FunctionInstructionIndex(4),
                FunctionInstructionIndex(5)
            ]
        );
        assert_eq!(first.type_of_wip(&mut wip), Type::I64);
        assert_eq!(
            Value(Value::FIRST_METADATA).type_of_wip(&mut wip),
            Type::METADATA
        );
        assert_eq!(
            wip.names,
            [
                String::EMPTY,
                String::EMPTY,
                String::EMPTY,
                wip.builder.string_if_exists(b"sum").unwrap(),
                String::EMPTY,
                String::NONE,
                wip.builder.string_if_exists(b"first").unwrap(),
            ]
        );
        wip.deinit();
    }

    #[test]
    fn debug_location_to_metadata() {
        let target = Target::x86_64_linux_gnu();
        let mut b = Builder::init(Options {
            strip: false,
            name: b"",
            ..Options::new(&target)
        });
        assert_eq!(
            DebugLocation::NoLocation.to_metadata(&mut b),
            MetadataOptional::NONE
        );
        let scope = b.metadata_tuple(&[]);
        let location = DebugLocation::Location(DebugLocationLocation {
            line: 3,
            column: 7,
            scope: scope.to_optional(),
            inlined_at: MetadataOptional::NONE,
        });
        let expected = b.debug_location(3, 7, scope, None);
        assert_eq!(location.to_metadata(&mut b), expected.to_optional());
    }
}
