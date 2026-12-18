//! Places written in the instructions that use them: a variable, then the attributes and the
//! elements followed from it. They are read and written where they are, without copying the
//! collections that hold them.

use apica_common::bytecodes::{ApicaBytecode, OperandKind, PlaceStep, TypeBytecode};
use apica_common::utils::InternalError;
use apica_common::values::Value;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::{Emitter, VariableEntry};
use crate::core::emitter::fused::{InlineOperand, changes_nothing, operation_opcode, type_of};
use crate::nodes::node::{Node, NodeContent};
use crate::nodes::operations::binary_op::NodeBinaryOperation;
use crate::utils::token::TokenKind;

/// A place as it is written in an instruction.
pub struct Place<'n> {
    bytes: Vec<u8>,
    /// Indexes to emit before the instruction, in order.
    pub stacked: Vec<&'n Node>,
}

/// A place being followed from its variable.
struct Walk<'n> {
    root: VariableEntry,
    steps: Vec<u8>,
    count: usize,
    stacked: Vec<&'n Node>,
    /// Whether the place is read: its parts may already be computed.
    is_read: bool,
    /// Whether what is evaluated before the instruction can change its variables.
    can_change: bool,
}

impl<'n> Walk<'n> {
    fn new(is_read: bool, can_change: bool) -> Self {
        Self { root: VariableEntry::default(), steps: Vec::new(), count: 0, stacked: Vec::new(), is_read, can_change }
    }

    /// `None` when there is only a variable, or too much to write.
    fn finish(mut self) -> Option<Place<'n>> {
        if self.count == 0 {
            return None;
        }
        let head = u8::from(self.root.is_global) << 7 | (self.stacked.len() as u8) << 4 | self.count as u8;
        let mut bytes = vec![u8::try_from(self.steps.len() + 3).ok()?, head];
        bytes.extend_from_slice(&self.root.slot.to_le_bytes());
        bytes.append(&mut self.steps);
        Some(Place { bytes, stacked: self.stacked })
    }

    fn step(&mut self, step: PlaceStep, operand: &[u8]) -> Option<()> {
        self.count += 1;
        self.steps.push(step.tag());
        self.steps.extend_from_slice(operand);
        (self.count <= PlaceStep::MAX_STEPS).then_some(())
    }
}

/// Whether the indexes of the place `node` change nothing.
fn has_stable_indexes(node: &Node) -> bool {
    match &node.effective().content {
        NodeContent::UnaryOp(op) if op.operator == TokenKind::Star => has_stable_indexes(&op.operand),
        NodeContent::BinaryOp(op) if op.field_index.is_some() => has_stable_indexes(&op.left),
        NodeContent::BinaryOp(op) if op.operator == TokenKind::LeftBracket => {
            has_stable_indexes(&op.left) && op.right.as_deref().is_some_and(changes_nothing)
        }
        _ => true,
    }
}

impl Emitter<'_> {
    /// The place `node`, to read it. `None` when it is not one, or only a variable.
    pub fn read_place<'n>(&mut self, node: &'n Node) -> Option<Place<'n>> {
        let mut walk = Walk::new(true, !has_stable_indexes(node));
        self.follow(node, &mut walk)?;
        walk.finish()
    }

    /// The attribute or the element `access`, to read it.
    pub fn read_access<'n>(&mut self, access: &'n NodeBinaryOperation) -> Option<Place<'n>> {
        let is_stable = has_stable_indexes(&access.left)
            && (access.field_index.is_some() || access.right.as_deref().is_some_and(changes_nothing));
        let mut walk = Walk::new(true, !is_stable);
        self.follow_access(access, &mut walk)?;
        walk.finish()
    }

    /// The place `node`, to change it once `value` is evaluated.
    fn written_place<'n>(&mut self, node: &'n Node, value: Option<&Node>) -> Option<Place<'n>> {
        let NodeContent::BinaryOp(op) = &node.effective().content else {
            return None;
        };
        if node.info.coerce_to.is_some() {
            return None;
        }
        let can_change = value.is_some_and(|value| !changes_nothing(value)) || !has_stable_indexes(node);
        let mut walk = Walk::new(false, can_change);
        self.follow_access(op, &mut walk)?;
        walk.finish()
    }

    fn follow<'n>(&mut self, node: &'n Node, walk: &mut Walk<'n>) -> Option<()> {
        if node.info.coerce_to.is_some() {
            return None;
        }
        let target = node.effective();
        if walk.is_read
            && let Some(entry) = self.hoisted_entry(target)
        {
            walk.root = entry;
            return Some(());
        }
        match &target.content {
            NodeContent::VarConstCall(call) if call.function.is_none() => {
                walk.root = self.find_variable(&call.name)?;
                Some(())
            }
            NodeContent::UnaryOp(op) if op.operator == TokenKind::Star => {
                self.follow(&op.operand, walk)?;
                walk.step(PlaceStep::Dereference, &[])
            }
            NodeContent::BinaryOp(op) => self.follow_access(op, walk),
            _ => None,
        }
    }

    fn follow_access<'n>(&mut self, op: &'n NodeBinaryOperation, walk: &mut Walk<'n>) -> Option<()> {
        if let Some(field) = op.field_index {
            if op.operator != TokenKind::Dot {
                return None;
            }
            self.follow(&op.left, walk)?;
            return walk.step(PlaceStep::Field, &field.to_le_bytes());
        }
        let is_collection = matches!(type_of(&op.left).kind, TypeBytecode::List | TypeBytecode::Dict);
        if op.operator != TokenKind::LeftBracket || !is_collection {
            return None;
        }
        let index = op.right.as_deref()?;
        self.follow(&op.left, walk)?;
        let operand = self
            .inline_operand(index)
            .filter(|operand| operand.kind() != OperandKind::Place && !(operand.is_variable() && walk.can_change));
        match operand {
            Some(operand) => walk.step(PlaceStep::Element(operand.kind()), operand.bytes()),
            None => {
                walk.stacked.push(index);
                walk.step(PlaceStep::Element(OperandKind::Stack), &[])?;
                (walk.stacked.len() <= PlaceStep::MAX_STACKED).then_some(())
            }
        }
    }

    /// Emits the indexes that the place takes from the stack.
    fn emit_stacked(&mut self, place: &Place) -> Result<(), InternalError> {
        place.stacked.iter().try_for_each(|index| index.emit(self))
    }

    fn write_place(&mut self, place: &Place) -> Result<(), InternalError> {
        place.bytes.iter().try_for_each(|&byte| self.write_u8(byte))
    }

    /// Pushes the value of `place`.
    pub fn load_place(&mut self, place: &Place) -> Result<(), InternalError> {
        self.emit_stacked(place)?;
        self.write_op(ApicaBytecode::LoadPlace)?;
        self.write_place(place)
    }

    /// Emits a statement that only changes an attribute or an element, without leaving the value
    /// on the stack: `a.x = v`, `list[i] += v`, `a.x++`. `false`, without emitting anything, for
    /// another one.
    pub fn emit_place_statement(&mut self, node: &Node) -> Result<bool, InternalError> {
        let (target, operator, right) = match &node.effective().content {
            NodeContent::UnaryOp(op) => (&op.operand, op.operator, None),
            NodeContent::BinaryOp(op) => (&op.left, op.operator, op.right.as_deref()),
            _ => return Ok(false),
        };
        let (operator, right) = match (operator, right) {
            (TokenKind::PlusPlus, None) => (Some(ApicaBytecode::Add), None),
            (TokenKind::MinusMinus, None) => (Some(ApicaBytecode::Subtract), None),
            (TokenKind::Equals, Some(right)) => (None, Some(right)),
            // The place is read before a value that can change it.
            (operator, Some(right)) if Analyzer::is_assignment_operator(operator) && changes_nothing(right) => {
                match operation_opcode(operator) {
                    Some(operator) => (Some(operator), Some(right)),
                    None => return Ok(false),
                }
            }
            _ => return Ok(false),
        };
        let Some(place) = self.written_place(target, right) else {
            return Ok(false);
        };
        self.at_position(node.position, |emitter| {
            emitter.emit_stacked(&place)?;
            let operand = match right {
                Some(right) => match emitter.inline_operand(right) {
                    Some(operand) => operand,
                    None => {
                        right.emit(emitter)?;
                        InlineOperand::STACK
                    }
                },
                None => emitter.inline_constant(&Value::UnsignedInteger(Some(1))).unwrap_or(InlineOperand::STACK),
            };
            match operator {
                Some(operator) => {
                    emitter.write_op(ApicaBytecode::UpdatePlace)?;
                    emitter.write_u8(operator as u8)?;
                }
                None => emitter.write_op(ApicaBytecode::StorePlace)?,
            }
            emitter.write_place(&place)?;
            emitter.write_u8(operand.kind() as u8)?;
            emitter.write_inline_operand(&operand)
        })?;
        Ok(true)
    }
}

impl From<Place<'_>> for InlineOperand {
    /// A place that takes nothing from the stack.
    fn from(place: Place) -> Self {
        Self::new(OperandKind::Place, place.bytes)
    }
}
