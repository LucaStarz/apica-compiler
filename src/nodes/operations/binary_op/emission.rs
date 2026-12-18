//! The bytecode of an operation.

use apica_common::bytecodes::ApicaBytecode;
use apica_common::utils::InternalError;
use apica_common::values::Value;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::core::emitter::fused::operation_opcode;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::constants::lookup_method_call;
use crate::utils::token::TokenKind;
use super::NodeBinaryOperation;

impl NodeBinaryOperation {
    /// Emits `++` / `--` on `variable[index]` as `variable[index] = variable[index] ± 1`,
    /// because the VM only writes increments back for plain variables. Leaves the old
    /// value (postfix) or the new value (prefix) on the stack. Returns `false` when the
    /// target shape is not supported (the caller then falls back to the plain opcode).
    pub(crate) fn emit_index_step(
        &self,
        emitter: &mut Emitter,
        increment: bool,
        postfix: bool,
    ) -> Result<bool, InternalError> {
        let Some(index_expr) = &self.right else {
            return Ok(false);
        };
        let supported = match &self.left.content {
            NodeContent::VarConstCall(_) => true,
            NodeContent::BinaryOp(access) => access.is_stored_in_place(),
            _ => false,
        };
        if self.operator != TokenKind::LeftBracket || !supported {
            return Ok(false);
        }

        if postfix {
            self.emit(emitter)?;
        }
        self.left.emit(emitter)?;
        index_expr.emit(emitter)?;
        self.emit(emitter)?;
        emitter.write_value(&apica_common::values::Value::UnsignedInteger(Some(1)))?;
        emitter.write_op(if increment {
            ApicaBytecode::Add
        } else {
            ApicaBytecode::Subtract
        })?;
        emitter.write_op(ApicaBytecode::IndexAssign)?;
        Self::emit_store_container(&self.left, emitter)?;
        if !postfix {
            self.emit(emitter)?;
        }
        Ok(true)
    }

    /// Whether this is an attribute (`instance.list`) or an element (`grid[y]`), which
    /// [`Self::emit_store_container`] can write back.
    pub(super) fn is_stored_in_place(&self) -> bool {
        self.field_index.is_some() || self.operator == TokenKind::LeftBracket && self.right.is_some()
    }

    /// Writes the container updated by an element assignment (on the stack) back to
    /// where it comes from, leaving nothing. `false` for an unsupported container.
    fn emit_store_container(container: &Node, emitter: &mut Emitter) -> Result<bool, InternalError> {
        match &container.content {
            NodeContent::VarConstCall(vc) => {
                let entry = emitter.get_variable(&vc.name);
                emitter.write_op(if entry.is_global {
                    ApicaBytecode::StoreGlobal
                } else {
                    ApicaBytecode::StoreVar
                })?;
                emitter.write_u16(entry.slot)?;
                Ok(true)
            }
            NodeContent::BinaryOp(access) if access.field_index.is_some() => {
                access.emit_field_store(emitter)?;
                emitter.write_op(ApicaBytecode::Pop)?;
                Ok(true)
            }
            // An element of another collection: `grid[y][x] = v`.
            NodeContent::BinaryOp(access) if access.operator == TokenKind::LeftBracket => {
                emitter.emit_slot_ref(container)?;
                emitter.write_op(ApicaBytecode::Assign)?;
                emitter.write_op(ApicaBytecode::Pop)?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// `FieldSet` of this attribute access: stores the value on the stack in it and
    /// leaves the value.
    pub(crate) fn emit_field_store(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        emitter.emit_place_ref(&self.left)?;
        emitter.write_op(ApicaBytecode::FieldSet)?;
        emitter.write_u16(self.field_index.unwrap_or_default())
    }

    /// `FieldGet` of this attribute access through a reference to its instance.
    fn emit_field_load(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        emitter.emit_place_ref(&self.left)?;
        emitter.write_op(ApicaBytecode::FieldGet)?;
        emitter.write_u16(self.field_index.unwrap_or_default())
    }

    /// `++` / `--` on this attribute access. Leaves the old value (postfix) or the new
    /// value (prefix).
    pub(crate) fn emit_field_step(
        &self,
        emitter: &mut Emitter,
        increment: bool,
        postfix: bool,
    ) -> Result<(), InternalError> {
        if postfix {
            self.emit_field_load(emitter)?;
        }
        self.emit_field_load(emitter)?;
        emitter.write_value(&Value::UnsignedInteger(Some(1)))?;
        emitter.write_op(if increment {
            ApicaBytecode::Add
        } else {
            ApicaBytecode::Subtract
        })?;
        self.emit_field_store(emitter)?;
        if postfix {
            emitter.write_op(ApicaBytecode::Pop)?;
        }
        Ok(())
    }

    /// The place whose expressions the emitted code evaluates twice, to read it then to
    /// write it: the one a compound assignment or a step modifies, or the collection whose
    /// element is assigned.
    fn place_used_twice(&self) -> Option<&Node> {
        if self.right.is_none() {
            return Some(&self.left);
        }
        if !Analyzer::is_assignment_operator(self.operator) {
            return None;
        }
        if self.operator != TokenKind::Equals {
            return Some(&self.left);
        }
        match &self.left.content {
            NodeContent::BinaryOp(target) if target.operator == TokenKind::LeftBracket => Some(&target.left),
            _ => None,
        }
    }

    /// Opcode of the operation of a compound assignment.
    fn compound_arithmetic_op(op: TokenKind) -> ApicaBytecode {
        operation_opcode(op).unwrap_or(ApicaBytecode::Add)
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        // `a[f()] += 1` reads and writes `a[f()]`: `f` is called once, before.
        if let Some(place) = self.place_used_twice()
            && let Some(settled) = emitter.settle_place(place)?
        {
            let mut once = self.clone();
            if self.operator == TokenKind::Equals
                && let NodeContent::BinaryOp(target) = &mut once.left.content
            {
                *target.left = settled;
            } else {
                *once.left = settled;
            }
            return once.emit_settled(emitter);
        }
        self.emit_settled(emitter)
    }

    /// Emits an assignment to an element whose value is used: `x = list[i] = v`. The element is
    /// read again, its index being evaluated only once.
    pub(crate) fn emit_assigned_value(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        let settled = emitter.settle_place(&self.left)?;
        let place = settled.as_ref().unwrap_or(&self.left);
        let assignment = Self { left: Box::new(place.clone()), ..self.clone() };
        assignment.emit_settled(emitter)?;
        place.emit(emitter)
    }

    fn emit_settled(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        let Some(right) = &self.right else {
            let increment = self.operator == TokenKind::PlusPlus;
            if let NodeContent::UnaryOp(deref) = &self.left.content
                && deref.operator == TokenKind::Star {
                    return emitter.emit_reference_step(&deref.operand, increment, true);
                }
            if let NodeContent::BinaryOp(access) = &self.left.content
                && access.field_index.is_some()
            {
                return access.emit_field_step(emitter, increment, true);
            }
            if let NodeContent::BinaryOp(index_op) = &self.left.content
                && index_op.emit_index_step(emitter, increment, true)? {
                    return Ok(());
                }
            self.left.emit(emitter)?;
            return match self.operator {
                TokenKind::PlusPlus => emitter.write_op(ApicaBytecode::RightIncrement),
                TokenKind::MinusMinus => emitter.write_op(ApicaBytecode::RightDecrement),
                _ => Ok(()),
            };
        };

        if self.operator == TokenKind::QuestionDot && (self.field_index.is_some() || self.method_call().is_some()) {
            return self.emit_conditional_member(emitter);
        }
        if let Some(field) = self.field_index {
            return emitter.emit_attribute(self, field);
        }
        if let Some(call) = self.method_call() {
            emitter.emit_place_ref(&self.left)?;
            return call.emit(emitter);
        }

        if let Some(method) = self.place_method() {
            return self.emit_place_method(method, emitter);
        }
        if matches!(self.operator, TokenKind::Dot | TokenKind::QuestionDot) {
            // `text.length` is compiled like `text.length()`.
            let (name, parameters) = match &right.content {
                NodeContent::FunctionCall(call) => (&call.name, &*call.parameters),
                NodeContent::VarConstCall(property) => (&property.name, &[][..]),
                _ => return self.left.emit(emitter),
            };
            if self.operator == TokenKind::Dot
                && let Some(method) = lookup_method_call(name, parameters)
                && emitter.emit_method_through(&self.left, method.bytecode, parameters)?
            {
                return Ok(());
            }
            self.left.emit(emitter)?;
            if let Some(m_info) = lookup_method_call(name, parameters) {
                // `?.` on null: null, without evaluating the arguments.
                let mut end_patch = None;
                if self.operator == TokenKind::QuestionDot {
                    emitter.write_op(ApicaBytecode::JumpIfNotNull)?;
                    let call_patch = emitter.emit_jump_placeholder()?;
                    emitter.write_op(ApicaBytecode::LoadNull)?;
                    emitter.write_op(ApicaBytecode::Jump)?;
                    end_patch = Some(emitter.emit_jump_placeholder()?);
                    emitter.patch_jump(call_patch)?;
                }
                if parameters.is_empty() {
                    emitter.write_op(ApicaBytecode::BuiltinMethodCall)?;
                    emitter.write_u32(m_info.bytecode as u32)?;
                } else {
                    for param in parameters {
                        param.emit(emitter)?;
                    }
                    emitter.write_op(ApicaBytecode::BuiltinMethodCallWithArguments)?;
                    emitter.write_u32(m_info.bytecode as u32)?;
                    emitter.write_u8(parameters.len() as u8)?;
                }
                return match end_patch {
                    Some(patch) => emitter.patch_jump(patch),
                    None => Ok(()),
                };
            }
            return Ok(());
        }

        if self.operator == TokenKind::LeftBracket {
            return emitter.emit_element(self);
        }

        // `true && x` and `false || x` are `x`; the opposites are folded by the analyzer.
        if matches!(self.operator, TokenKind::AmpersandAmpersand | TokenKind::PipePipe)
            && self.left.known_truth() == Some(self.operator == TokenKind::AmpersandAmpersand)
        {
            return right.emit(emitter);
        }

        if let Some((operand, is_negated)) = self.simplified() {
            operand.emit(emitter)?;
            return if is_negated { emitter.write_op(ApicaBytecode::LogicalNot) } else { Ok(()) };
        }

        if self.operator == TokenKind::AmpersandAmpersand {
            self.left.emit(emitter)?;
            emitter.write_op(ApicaBytecode::Dup)?;
            emitter.write_op(ApicaBytecode::JumpIfFalse)?;
            let end_patch = emitter.emit_jump_placeholder()?;
            emitter.write_op(ApicaBytecode::Pop)?;
            right.emit(emitter)?;
            return emitter.patch_jump(end_patch);
        }

        if self.operator == TokenKind::PipePipe {
            self.left.emit(emitter)?;
            emitter.write_op(ApicaBytecode::Dup)?;
            emitter.write_op(ApicaBytecode::JumpIfTrue)?;
            let end_patch = emitter.emit_jump_placeholder()?;
            emitter.write_op(ApicaBytecode::Pop)?;
            right.emit(emitter)?;
            return emitter.patch_jump(end_patch);
        }

        if self.operator == TokenKind::QuestionQuestion {
            self.left.emit(emitter)?;
            emitter.write_op(ApicaBytecode::JumpIfNotNull)?;
            let end_patch = emitter.emit_jump_placeholder()?;
            right.emit(emitter)?;
            return emitter.patch_jump(end_patch);
        }

        if Analyzer::is_assignment_operator(self.operator) {
            // 0. Attribute: `instance.attribute = val` or `instance.attribute += val`
            if let NodeContent::BinaryOp(access) = &self.left.content
                && access.field_index.is_some()
            {
                if self.operator == TokenKind::Equals {
                    right.emit(emitter)?;
                } else {
                    access.emit_field_load(emitter)?;
                    right.emit(emitter)?;
                    emitter.write_op(Self::compound_arithmetic_op(self.operator))?;
                }
                return access.emit_field_store(emitter);
            }

            // 1. Indexation : `arr[i] = val` ou `dict["k"] += val`
            if let NodeContent::BinaryOp(index_op) = &self.left.content
                && index_op.operator == TokenKind::LeftBracket
                    && let Some(index_expr) = &index_op.right {
                        index_op.left.emit(emitter)?;
                        index_expr.emit(emitter)?;

                        if self.operator == TokenKind::Equals {
                            right.emit(emitter)?;
                        } else {
                            index_op.left.emit(emitter)?;
                            index_expr.emit(emitter)?;
                            emitter.write_op(ApicaBytecode::IndexAccess)?;
                            right.emit(emitter)?;
                            emitter.write_op(Self::compound_arithmetic_op(self.operator))?;
                        }

                        emitter.write_op(ApicaBytecode::IndexAssign)?;

                        if Self::emit_store_container(&index_op.left, emitter)? {
                            return Ok(());
                        } else if let NodeContent::UnaryOp(deref_op) = &index_op.left.content
                            && deref_op.operator == TokenKind::Star {
                                deref_op.operand.emit(emitter)?;
                                emitter.write_op(ApicaBytecode::Assign)?;
                                return emitter.write_op(ApicaBytecode::Pop);
                            }
                        return Ok(());
                    }

            // 2. Déréférencement : `*ptr = val` ou `*ptr += val`
            if let NodeContent::UnaryOp(deref_op) = &self.left.content
                && deref_op.operator == TokenKind::Star {
                    if self.operator == TokenKind::Equals {
                        right.emit(emitter)?;
                    } else {
                        deref_op.emit(emitter)?;
                        right.emit(emitter)?;
                        emitter.write_op(Self::compound_arithmetic_op(self.operator))?;
                    }
                    deref_op.operand.emit(emitter)?;
                    return emitter.write_op(ApicaBytecode::Assign);
                }

            // 3. Variable directe : `x = val` ou `x += val`
            if let NodeContent::VarConstCall(vc) = &self.left.content {
                let entry = emitter.get_variable(&vc.name);
                if self.operator == TokenKind::Equals {
                    right.emit(emitter)?;
                } else {
                    self.left.emit(emitter)?;
                    right.emit(emitter)?;
                    emitter.write_op(Self::compound_arithmetic_op(self.operator))?;
                }
                emitter.write_op(ApicaBytecode::Dup)?;
                emitter.write_op(if entry.is_global {
                    ApicaBytecode::StoreGlobal
                } else {
                    ApicaBytecode::StoreVar
                })?;
                return emitter.write_u16(entry.slot);
            }
        }

        // `x as int!` on an `int!` gives `x`.
        if self.is_needless_cast() {
            return self.left.emit(emitter);
        }
        if let Some(operator) = operation_opcode(self.operator) {
            return emitter.emit_operation(operator, &self.left, right);
        }
        self.left.emit(emitter)?;
        right.emit(emitter)?;
        if let (TokenKind::As, Some(enum_name)) = (self.operator, Self::enum_cast_target(right)) {
            // Converts to `uint`, then the checker returns the value or throws.
            emitter.write_op(ApicaBytecode::Cast)?;
            emitter.write_op(ApicaBytecode::Call)?;
            emitter.write_u16(emitter.enum_checker_slot(enum_name))?;
            return emitter.write_u8(1);
        }
        if self.operator == TokenKind::As {
            return emitter.write_op(ApicaBytecode::Cast);
        }
        Ok(())
    }

    /// `instance?.attribute` and `instance?.method(…)`: null, without evaluating the
    /// arguments, when the instance is null. The instance is evaluated once.
    fn emit_conditional_member(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        let mut receiver = (*self.left).clone();
        let is_place = match &receiver.effective().content {
            NodeContent::VarConstCall(_) => true,
            NodeContent::BinaryOp(op) => op.field_index.is_some() || op.operator == TokenKind::LeftBracket,
            NodeContent::UnaryOp(op) => op.operator == TokenKind::Star,
            _ => false,
        };
        if !is_place {
            emitter.settle_value(&mut receiver)?;
        } else if let Some(settled) = emitter.settle_place(&receiver)? {
            receiver = settled;
        }
        let receiver = &receiver;
        receiver.emit(emitter)?;
        emitter.write_op(ApicaBytecode::JumpIfNotNull)?;
        let member_patch = emitter.emit_jump_placeholder()?;
        emitter.write_op(ApicaBytecode::LoadNull)?;
        emitter.write_op(ApicaBytecode::Jump)?;
        let end_patch = emitter.emit_jump_placeholder()?;
        emitter.patch_jump(member_patch)?;
        if let Some(field) = self.field_index {
            emitter.write_op(ApicaBytecode::FieldGet)?;
            emitter.write_u16(field)?;
        } else if let Some(call) = self.method_call() {
            // The method receives the place of the instance, to change it.
            emitter.write_op(ApicaBytecode::Pop)?;
            emitter.emit_place_ref(receiver)?;
            call.emit(emitter)?;
            if call.effective().info.is_void {
                emitter.write_op(ApicaBytecode::LoadNull)?;
            }
        }
        emitter.patch_jump(end_patch)
    }
}
