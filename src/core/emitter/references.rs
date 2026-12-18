//! References to a variable, an attribute or an element.

use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use apica_common::values::Value;
use crate::nodes::node::{Node, NodeContent};
use super::Emitter;

impl<'a> Emitter<'a> {
    /// Emits `++` / `--` on `*reference`, as `*reference = *reference ± 1`.
    ///
    /// The VM only writes increments back when the operand comes straight from a
    /// variable, so increments through a reference are lowered to an explicit
    /// assignment. Leaves the old value (postfix) or the new value (prefix) on the stack.
    pub fn emit_reference_step(
        &mut self,
        reference: &Node,
        increment: bool,
        postfix: bool,
    ) -> Result<(), InternalError> {
        reference.emit(self)?;
        self.write_op(ApicaBytecode::Dereference)?;
        if postfix {
            self.write_op(ApicaBytecode::Dup)?;
        }
        self.write_value(&Value::UnsignedInteger(Some(1)))?;
        self.write_op(if increment {
            ApicaBytecode::Add
        } else {
            ApicaBytecode::Subtract
        })?;
        reference.emit(self)?;
        self.write_op(ApicaBytecode::Assign)?;
        if postfix {
            self.write_op(ApicaBytecode::Pop)?;
        }
        Ok(())
    }

    /// Pushes a reference to the instance `node` designates, the receiver of a method or
    /// the owner of an attribute: a variable (`ReferenceOf`), a reference (`this`, `r`,
    /// `*r`), an attribute (`FieldRef`) or an element (`ElementRef`) of one of them, or a
    /// temporary value, stored in a hidden variable first.
    pub fn emit_place_ref(&mut self, node: &Node) -> Result<(), InternalError> {
        let target = node.effective();
        if target.info.associated_type.kind == TypeBytecode::Reference {
            return target.emit(self);
        }
        self.emit_slot_ref(node)
    }

    /// Like [`Self::emit_place_ref`], but a place that holds a reference is designated
    /// itself, not what its reference designates (`&list_of_references[0]`).
    pub fn emit_slot_ref(&mut self, node: &Node) -> Result<(), InternalError> {
        use crate::utils::token::TokenKind;
        let target = node.effective();
        match &target.content {
            NodeContent::VarConstCall(vc) if vc.function.is_none() => {
                let entry = self.get_variable(&vc.name);
                self.write_op(ApicaBytecode::ReferenceOf)?;
                self.write_bool(entry.is_global)?;
                self.write_u16(entry.slot)
            }
            NodeContent::UnaryOp(op) if op.operator == TokenKind::Star => op.operand.emit(self),
            NodeContent::BinaryOp(op) if op.field_index.is_some() => {
                self.emit_place_ref(&op.left)?;
                self.write_op(ApicaBytecode::FieldRef)?;
                self.write_u16(op.field_index.unwrap_or_default())
            }
            NodeContent::BinaryOp(op) if op.operator == TokenKind::LeftBracket && op.right.is_some() => {
                self.emit_place_ref(&op.left)?;
                if let Some(index) = &op.right {
                    index.emit(self)?;
                }
                self.write_op(ApicaBytecode::ElementRef)
            }
            _ => {
                node.emit(self)?;
                let entry = self.store_temporary()?;
                self.write_op(ApicaBytecode::ReferenceOf)?;
                self.write_bool(entry.is_global)?;
                self.write_u16(entry.slot)
            }
        }
    }
}
