//! Loops, jumps out of them, and the `try` they leave.

use std::rc::Rc;
use apica_common::bytecodes::{ApicaBytecode, OperandKind};
use apica_common::utils::InternalError;
use crate::nodes::node::Node;
use super::Emitter;

#[derive(Debug, Clone, Default)]
pub(super) struct LoopContext {
    /// Where `continue` jumps; `None` while it is not emitted yet (the step of a `for`).
    continue_target: Option<u64>,
    /// Forward `continue` jumps waiting for `continue_target`.
    continue_patches: Vec<u64>,
    break_patches: Vec<u64>,
}

/// A `try` whose body, or one of whose `catch` clauses, is being emitted: a handler is
/// active, which a `return`, `break` or `continue` has to leave.
#[derive(Debug, Clone)]
pub(super) struct TryContext {
    pub(super) finally_body: Option<Rc<Node>>,
    /// Number of lexical scopes and loops around the `try`.
    pub(super) scopes: usize,
    loops: usize,
    /// Number of values computed before the loops around the `try`.
    pub(super) hoisted: usize,
}

impl<'a> Emitter<'a> {
    /// When the last instruction changes the local variable that the loop starting at `target`
    /// first tests (`i++`, then `i < n`): the offset of that instruction, the one of the code
    /// after the test and the operands of the `StepLoop` that does both.
    fn fused_step(&self, target: u64) -> Option<(u64, u64, Vec<u8>)> {
        const IS_LOCAL: u8 = 0;
        let (start, opcode) = self.last_op;
        // A jump that lands after the update would skip the test.
        if opcode != ApicaBytecode::UpdateVariable as u8 || self.last_landing == self.current_offset() || start <= target {
            return None;
        }
        let &[_, step_operator, IS_LOCAL, slot_low, slot_high, step_kind, ref step @ ..] = self.buffer.get(start as usize..)?
        else {
            return None;
        };
        let &[op, comparison, 0, kinds, left_low, left_high, ref rest @ ..] = self.buffer.get(target as usize..)? else {
            return None;
        };
        let is_tested = op == ApicaBytecode::JumpOnOperation as u8
            && kinds & 0x0F == OperandKind::Local as u8
            && [left_low, left_high] == [slot_low, slot_high];
        let limit_kind = OperandKind::from_u8(kinds >> 4)?;
        if !is_tested || limit_kind == OperandKind::Stack || step_kind == OperandKind::Stack as u8 {
            return None;
        }
        let limit_size = match limit_kind {
            OperandKind::Place => 1 + usize::from(*rest.first()?),
            kind => kind.size(),
        };
        let mut operands = vec![step_operator, slot_low, slot_high, comparison, step_kind | kinds & 0xF0];
        operands.extend_from_slice(step);
        operands.extend_from_slice(rest.get(..limit_size)?);
        // The test ends with its distance.
        Some((start, target + 6 + limit_size as u64 + 4, operands))
    }

    #[inline]
    pub fn emit_loop_back(&mut self, target_offset: u64) -> Result<(), InternalError> {
        if let Some(step_loop) = self.fused_step(target_offset) {
            // The update of the variable is part of the new instruction.
            let (start, body, operands) = step_loop;
            self.buffer.truncate(start as usize);
            self.write_op(ApicaBytecode::StepLoop)?;
            operands.iter().try_for_each(|&byte| self.write_u8(byte))?;
            let distance = (self.current_offset() + 4 - body) as u32;
            return self.write_u32(distance);
        }
        self.write_op(ApicaBytecode::LoopBack)?;
        let distance = (self.current_offset() + 4 - target_offset) as u32;
        self.write_u32(distance)
    }

    /// Opens a loop whose `continue` jumps back to `continue_target`.
    pub fn push_loop(&mut self, continue_target: u64) {
        self.loop_stack.push(LoopContext {
            continue_target: Some(continue_target),
            ..Default::default()
        });
    }

    /// Opens a loop whose `continue` target comes after the body (`for` step):
    /// call [`Self::set_loop_continue_target`] once it is reached.
    pub fn push_loop_with_deferred_continue(&mut self) {
        self.loop_stack.push(LoopContext::default());
    }

    /// Marks the current offset as the `continue` target and patches pending jumps to it.
    pub fn set_loop_continue_target(&mut self) -> Result<(), InternalError> {
        let target = self.current_offset();
        let Some(top) = self.loop_stack.last_mut() else {
            return Ok(());
        };
        top.continue_target = Some(target);
        for patch in std::mem::take(&mut top.continue_patches) {
            self.patch_jump(patch)?;
        }
        Ok(())
    }

    pub fn pop_loop(&mut self) -> Result<(), InternalError> {
        let Some(loop_ctx) = self.loop_stack.pop() else {
            return Ok(());
        };
        for patch_offset in loop_ctx.break_patches {
            self.patch_jump(patch_offset)?;
        }
        Ok(())
    }

    /// Opens the code protected by the handler of a `try`; `finally_body` runs when it is
    /// left by a jump.
    pub fn push_try(&mut self, finally_body: Option<Rc<Node>>) {
        self.try_stack.push(TryContext {
            finally_body,
            scopes: self.scopes.len(),
            loops: self.loop_stack.len(),
            hoisted: self.hoisted.len(),
        });
    }

    pub fn pop_try(&mut self) {
        self.try_stack.pop();
    }

    /// Index of the first `try` inside the innermost loop.
    fn tries_of_loop(&self) -> usize {
        self.try_stack.iter().position(|t| t.loops >= self.loop_stack.len()).unwrap_or(self.try_stack.len())
    }

    /// Whether a `return` has `finally` blocks to run.
    pub fn returns_through_finally(&self) -> bool {
        self.try_stack.iter().any(|t| t.finally_body.is_some())
    }

    /// Emits what a `return` does before it leaves the function: the `finally` blocks
    /// around it.
    pub fn leave_every_try(&mut self) -> Result<(), InternalError> {
        self.leave_tries(0)
    }

    /// Closes the handlers of the `try` from the innermost one to `first`, and emits their
    /// `finally` blocks where they are left. Each block sees the variables, the loops and the
    /// handlers around its `try`, not those of the jump. Nothing is emitted without a
    /// `finally`: the runtime discards the handlers that a jump leaves.
    fn leave_tries(&mut self, first: usize) -> Result<(), InternalError> {
        if self.try_stack[first..].iter().all(|t| t.finally_body.is_none()) {
            return Ok(());
        }
        let left = self.try_stack.split_off(first);
        for (i, context) in left.iter().enumerate().rev() {
            self.write_op(ApicaBytecode::TryEnd)?;
            let Some(body) = &context.finally_body else {
                continue;
            };
            let scopes = self.scopes.split_off(context.scopes);
            let loops = self.loop_stack.split_off(context.loops);
            // The block can change what the loops left by the jump do not.
            let hoisted = self.hoisted.split_off(context.hoisted);
            self.try_stack.extend_from_slice(&left[..i]);
            let result = self.emit_statement(body);
            self.try_stack.truncate(first);
            self.loop_stack.extend(loops);
            self.scopes.extend(scopes);
            self.hoisted.extend(hoisted);
            result?;
        }
        self.try_stack.extend(left);
        Ok(())
    }

    pub fn register_break(&mut self) -> Result<(), InternalError> {
        if self.loop_stack.is_empty() {
            return Ok(());
        }
        self.leave_tries(self.tries_of_loop())?;
        self.write_op(ApicaBytecode::Jump)?;
        let patch = self.emit_jump_placeholder()?;
        if let Some(top) = self.loop_stack.last_mut() {
            top.break_patches.push(patch);
        }
        Ok(())
    }

    pub fn emit_continue(&mut self) -> Result<(), InternalError> {
        self.leave_tries(self.tries_of_loop())?;
        let Some(top) = self.loop_stack.last() else {
            return Ok(());
        };
        if let Some(target) = top.continue_target {
            return self.emit_loop_back(target);
        }
        self.write_op(ApicaBytecode::Jump)?;
        let patch = self.emit_jump_placeholder()?;
        if let Some(top) = self.loop_stack.last_mut() {
            top.continue_patches.push(patch);
        }
        Ok(())
    }
}
