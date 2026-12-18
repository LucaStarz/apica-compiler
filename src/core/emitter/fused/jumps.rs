//! Jumps decided by an operation.

use apica_common::bytecodes::ApicaBytecode;
use apica_common::utils::InternalError;
use crate::core::emitter::{Emitter, VariableEntry};
use crate::nodes::node::{Node, NodeContent};
use crate::utils::token::TokenKind;
use super::{InlineOperand, comparison_opcode, operation_opcode, operator_byte};

impl Emitter<'_> {
    /// Emits a jump taken when the truth of `left operator right` is `when`. Returns the jump to
    /// patch.
    fn emit_jump_on_operation(
        &mut self,
        operator: ApicaBytecode,
        left: &Node,
        right: &Node,
        when: bool,
    ) -> Result<u64, InternalError> {
        let operator = operator_byte(operator, left, right);
        let (left, right) = self.emit_operands(left, right)?;
        self.write_jump_on_operation(operator, left, right, when)
    }

    pub fn write_jump_on_operation(
        &mut self,
        operator: u8,
        left: InlineOperand,
        right: InlineOperand,
        when: bool,
    ) -> Result<u64, InternalError> {
        self.write_op(ApicaBytecode::JumpOnOperation)?;
        self.write_u8(operator)?;
        self.write_bool(when)?;
        self.write_operands(left, right)?;
        self.emit_jump_placeholder()
    }

    /// Jump taken when `stored` has none of the bits of `bits`: `stored & bits == 0`.
    pub fn emit_jump_on_bits(&mut self, stored: VariableEntry, bits: u64) -> Result<u64, InternalError> {
        self.write_op(ApicaBytecode::LoadVar)?;
        self.write_u16(stored.slot)?;
        self.write_value(&apica_common::values::Value::UnsignedInteger(Some(bits)))?;
        self.write_op(operation_opcode(TokenKind::Ampersand).ok_or(InternalError::WriteFailed)?)?;
        let zero = Node::create(
            NodeContent::Literal(crate::nodes::literals::literal::NodeLiteral {
                value: apica_common::values::Value::UnsignedInteger(Some(0)),
            }),
            crate::utils::position::Position::empty(),
        );
        let right = match self.inline_operand(&zero) {
            Some(operand) => operand,
            None => {
                zero.emit(self)?;
                InlineOperand::STACK
            }
        };
        self.write_jump_on_operation(ApicaBytecode::Equals as u8, InlineOperand::STACK, right, true)
    }

    /// Jump taken when `stored operator value` is `when`, for a comparison operator.
    pub fn emit_jump_on_comparison(
        &mut self,
        stored: VariableEntry,
        operator: TokenKind,
        value: &Node,
        when: bool,
    ) -> Result<u64, InternalError> {
        let opcode = comparison_opcode(operator).ok_or(InternalError::WriteFailed)?;
        let right = match self.inline_operand(value) {
            Some(operand) => operand,
            None => {
                value.emit(self)?;
                InlineOperand::STACK
            }
        };
        self.write_jump_on_operation(opcode as u8, InlineOperand::variable(stored), right, when)
    }

    /// Jump taken when `stored == value` is `when`.
    pub fn emit_jump_on_equality(
        &mut self,
        stored: VariableEntry,
        value: &Node,
        when: bool,
    ) -> Result<u64, InternalError> {
        let right = match self.inline_operand(value) {
            Some(operand) => operand,
            None => {
                value.emit(self)?;
                InlineOperand::STACK
            }
        };
        self.write_jump_on_operation(ApicaBytecode::Equals as u8, InlineOperand::variable(stored), right, when)
    }

    /// Emits the jumps taken when the truth of `condition` is `when`; otherwise the code goes on,
    /// with nothing on the stack. Returns the jumps to patch, none when it is known not to jump.
    pub fn emit_jumps(&mut self, condition: &Node, when: bool) -> Result<Vec<u64>, InternalError> {
        if let Some(truth) = condition.known_truth() {
            if truth != when {
                return Ok(Vec::new());
            }
            self.write_op(ApicaBytecode::Jump)?;
            return Ok(vec![self.emit_jump_placeholder()?]);
        }
        let mut patches = Vec::new();
        let is_hoisted = self.hoisted_entry(condition.effective()).is_some();
        if condition.info.coerce_to.is_none() && !is_hoisted {
            let is_emitted = self.at_position(condition.position, |emitter| {
                emitter.emit_fused_jumps(condition.effective(), when, &mut patches)
            })?;
            if is_emitted {
                return Ok(patches);
            }
        }
        condition.emit(self)?;
        self.write_op(if when { ApicaBytecode::JumpIfTrue } else { ApicaBytecode::JumpIfFalse })?;
        Ok(vec![self.emit_jump_placeholder()?])
    }

    /// Adds to `patches` the jumps of a condition made of comparisons, `&&`, `||` and `!`.
    /// `false`, without emitting anything, for another one.
    fn emit_fused_jumps(
        &mut self,
        condition: &Node,
        when: bool,
        patches: &mut Vec<u64>,
    ) -> Result<bool, InternalError> {
        let op = match &condition.content {
            NodeContent::UnaryOp(op) if op.operator == TokenKind::Bang => {
                patches.extend(self.emit_jumps(&op.operand, !when)?);
                return Ok(true);
            }
            NodeContent::BinaryOp(op) => op,
            _ => return Ok(false),
        };
        let Some(right) = op.right.as_deref() else {
            return Ok(false);
        };
        if matches!(op.operator, TokenKind::AmpersandAmpersand | TokenKind::PipePipe) {
            // `a && b` is false as soon as `a` is, `a || b` is true as soon as `a` is.
            let decided = op.operator == TokenKind::PipePipe;
            let first = self.emit_jumps(&op.left, decided)?;
            if when == decided {
                patches.extend(first);
                patches.extend(self.emit_jumps(right, when)?);
            } else {
                patches.extend(self.emit_jumps(right, when)?);
                for patch in first {
                    self.patch_jump(patch)?;
                }
            }
            return Ok(true);
        }
        if let Some((operand, is_negated)) = op.simplified() {
            patches.extend(self.emit_jumps(operand, when != is_negated)?);
            return Ok(true);
        }
        let Some(operator) = comparison_opcode(op.operator) else {
            return Ok(false);
        };
        patches.push(self.emit_jump_on_operation(operator, &op.left, right, when)?);
        Ok(true)
    }

    pub fn patch_jumps(&mut self, patches: Vec<u64>) -> Result<(), InternalError> {
        patches.into_iter().try_for_each(|patch| self.patch_jump(patch))
    }
}
