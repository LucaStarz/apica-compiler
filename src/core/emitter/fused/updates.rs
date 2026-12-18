//! Variables and elements changed or read in one instruction.

use apica_common::bytecodes::{ApicaBytecode, BuiltinMethodBytecode, OperandKind, TypeBytecode};
use apica_common::operations::numbers::{NumberKind, TypedOperator};
use apica_common::utils::InternalError;
use apica_common::values::{TypeValue, Value};
use crate::core::analyzer::Analyzer;
use crate::core::emitter::{Emitter, VariableEntry};
use crate::nodes::node::{Node, NodeContent};
use crate::nodes::operations::binary_op::NodeBinaryOperation;
use crate::utils::token::TokenKind;
use super::{
    InlineOperand, changes_nothing, comparison_opcode, is_number, is_readable_in_place, kind_of,
    number_kind, operation_opcode, operator_byte, type_of, typed_operator,
};

impl Emitter<'_> {
    /// `variable = variable operator operand`, leaving nothing on the stack.
    pub fn write_update(
        &mut self,
        operator: u8,
        variable: VariableEntry,
        operand: InlineOperand,
    ) -> Result<(), InternalError> {
        self.write_op(ApicaBytecode::UpdateVariable)?;
        self.write_u8(operator)?;
        self.write_bool(variable.is_global)?;
        self.write_u16(variable.slot)?;
        self.write_u8(operand.kind as u8)?;
        self.write_inline_operand(&operand)
    }

    /// Emits a statement that only assigns a variable, without leaving the value on the stack:
    /// `x = v`, `x += v`, `x++`. `false`, without emitting anything, for another one.
    pub fn emit_variable_statement(&mut self, node: &Node) -> Result<bool, InternalError> {
        let one = Value::UnsignedInteger(Some(1));
        let (place, operator, right) = match &node.effective().content {
            NodeContent::UnaryOp(op) => (&op.operand, op.operator, None),
            NodeContent::BinaryOp(op) => (&op.left, op.operator, op.right.as_deref()),
            _ => return Ok(false),
        };
        let NodeContent::VarConstCall(variable) = &place.content else {
            return Ok(false);
        };
        let is_known_number = is_number(&place.info.associated_type);
        let entry = self.get_variable(&variable.name);
        match (operator, right) {
            (TokenKind::PlusPlus | TokenKind::MinusMinus, None) if is_known_number => {
                let operator =
                    if operator == TokenKind::PlusPlus { ApicaBytecode::Add } else { ApicaBytecode::Subtract };
                // The literal is an `uint`, which an `int` or a `float` takes.
                let operator = number_kind(place)
                    .and_then(|kind| TypedOperator::find(operator, kind, NumberKind::Uint))
                    .map_or(operator as u8, TypedOperator::to_u8);
                let Some(one) = self.inline_constant(&one) else {
                    return Ok(false);
                };
                self.at_position(node.position, |emitter| emitter.write_update(operator, entry, one))?;
                Ok(true)
            }
            (TokenKind::Equals, Some(right)) => {
                self.at_position(node.position, |emitter| {
                    if let NodeContent::BinaryOp(op) = &right.effective().content
                        && right.info.coerce_to.is_none()
                        && let Some(operand) = op.right.as_deref()
                        && let NodeContent::VarConstCall(left) = &op.left.effective().content
                        && op.left.info.coerce_to.is_none()
                        && left.name == variable.name
                        && is_known_number
                        && op.simplified().is_none()
                        && comparison_opcode(op.operator).is_none()
                        && !Analyzer::is_assignment_operator(op.operator)
                        && let Some(operator) = operation_opcode(op.operator)
                        && emitter.emit_update(operator, place, entry, operand)?
                    {
                        return Ok(());
                    }
                    if !entry.is_global && emitter.emit_computed(&place.info.associated_type, right, |_| entry)? {
                        return Ok(());
                    }
                    right.emit(emitter)?;
                    emitter.write_op(if entry.is_global {
                        ApicaBytecode::StoreGlobal
                    } else {
                        ApicaBytecode::StoreVar
                    })?;
                    emitter.write_u16(entry.slot)
                })?;
                Ok(true)
            }
            (operator, Some(right)) if Analyzer::is_assignment_operator(operator) && !type_of(place).is_nullable => {
                let Some(operator) = operation_opcode(operator) else {
                    return Ok(false);
                };
                self.at_position(node.position, |emitter| emitter.emit_update(operator, place, entry, right))
            }
            _ => Ok(false),
        }
    }

    /// Emits `variable = value` when the value is an operation on two numbers that gives one of the
    /// type `ty` of the variable. `variable` gives it, a local one, once the operands are emitted.
    /// `false`, without emitting anything, for another value.
    pub fn emit_computed(
        &mut self,
        ty: &TypeValue,
        value: &Node,
        variable: impl FnOnce(&mut Self) -> VariableEntry,
    ) -> Result<bool, InternalError> {
        let target = value.effective();
        let NodeContent::BinaryOp(op) = &target.content else {
            return Ok(false);
        };
        let Some(right) = op.right.as_deref() else {
            return Ok(false);
        };
        if value.info.coerce_to.is_some()
            || op.simplified().is_some()
            || comparison_opcode(op.operator).is_some()
            || Analyzer::is_assignment_operator(op.operator)
            || self.hoisted_entry(target).is_some()
        {
            return Ok(false);
        }
        let typed = operation_opcode(op.operator).and_then(|operator| typed_operator(operator, &op.left, right));
        let Some(typed) = typed.filter(|typed| kind_of(ty) == Some(typed.kind)) else {
            return Ok(false);
        };
        self.at_position(target.position, |emitter| {
            let (left, right) = emitter.emit_operands(&op.left, right)?;
            let slot = variable(emitter).slot;
            emitter.write_op(ApicaBytecode::Compute)?;
            emitter.write_u8(typed.to_u8())?;
            emitter.write_u16(slot)?;
            emitter.write_operands(left, right)
        })?;
        Ok(true)
    }

    /// Emits `variable = variable operator operand`. `false`, without emitting anything, when the
    /// operand could change the variable.
    fn emit_update(
        &mut self,
        operator: ApicaBytecode,
        place: &Node,
        variable: VariableEntry,
        operand: &Node,
    ) -> Result<bool, InternalError> {
        let operator = operator_byte(operator, place, operand);
        let operand = match self.inline_operand(operand) {
            Some(operand) => operand,
            None if changes_nothing(operand) => {
                operand.emit(self)?;
                InlineOperand::STACK
            }
            None => return Ok(false),
        };
        self.write_update(operator, variable, operand)?;
        Ok(true)
    }

    /// Emits `collection[index]`, without copying the collection when it is where a reference can
    /// designate it.
    pub fn emit_element(&mut self, access: &NodeBinaryOperation) -> Result<(), InternalError> {
        let collection = &*access.left;
        let Some(index) = access.right.as_deref() else {
            return Ok(());
        };
        let is_variable = matches!(
            self.inline_operand(collection).map(|operand| operand.kind),
            Some(OperandKind::Local | OperandKind::Global | OperandKind::Text)
        );
        let is_collection =
            matches!(type_of(collection).kind, TypeBytecode::List | TypeBytecode::Dict | TypeBytecode::String);
        if is_variable || !is_collection || !is_readable_in_place(collection) || !changes_nothing(index) {
            return self.emit_operation(ApicaBytecode::IndexAccess, collection, index);
        }
        if let Some(place) = self.read_access(access) {
            return self.load_place(&place);
        }
        self.emit_place_ref(collection)?;
        index.emit(self)?;
        self.write_op(ApicaBytecode::ElementGet)
    }

    /// Emits `receiver.method(parameters)` without copying the receiver: a list or a dict that a
    /// reference can designate. `false`, without emitting anything, for another one.
    pub fn emit_method_through(
        &mut self,
        receiver: &Node,
        method: BuiltinMethodBytecode,
        parameters: &[Node],
    ) -> Result<bool, InternalError> {
        if method.takes_function()
            || !matches!(type_of(receiver).kind, TypeBytecode::List | TypeBytecode::Dict)
            || !is_readable_in_place(receiver)
            || !parameters.iter().all(changes_nothing_as_argument)
        {
            return Ok(false);
        }
        self.emit_place_ref(receiver)?;
        for parameter in parameters {
            parameter.emit(self)?;
        }
        self.write_op(ApicaBytecode::BuiltinMethodCallThrough)?;
        self.write_u32(method as u32)?;
        self.write_u8(parameters.len() as u8)?;
        Ok(true)
    }

    /// Emits `instance.attribute` without copying the instance, when a reference can designate it.
    pub fn emit_attribute(&mut self, access: &NodeBinaryOperation, field: u16) -> Result<(), InternalError> {
        if let Some(place) = self.read_access(access) {
            return self.load_place(&place);
        }
        if type_of(&access.left).kind == TypeBytecode::Struct && is_readable_in_place(&access.left) {
            self.emit_place_ref(&access.left)?;
        } else {
            access.left.emit(self)?;
        }
        self.write_op(ApicaBytecode::FieldGet)?;
        self.write_u16(field)
    }
}

fn changes_nothing_as_argument(parameter: &Node) -> bool {
    match &parameter.content {
        NodeContent::Parameter(parameter) => changes_nothing(&parameter.expression),
        _ => changes_nothing(parameter),
    }
}
