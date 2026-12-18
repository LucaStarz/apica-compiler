//! Instructions that do the work of several: an operation whose operands are variables and
//! constants, a comparison followed by a jump, the update of a variable, and what is read from a
//! collection without copying it.

use apica_common::bytecodes::{ApicaBytecode, BuiltinMethodBytecode, OperandKind, TypeBytecode};
use apica_common::operations::numbers::{NumberKind, TypedOperator};
use apica_common::utils::InternalError;
use apica_common::values::{TypeValue, Value};
use crate::core::analyzer::Analyzer;
use crate::core::effects;
use crate::core::emitter::{Emitter, VariableEntry};
use crate::core::walk::is_repeatable;
use crate::nodes::node::{Node, NodeContent};
use crate::nodes::operations::binary_op::NodeBinaryOperation;
use crate::utils::token::TokenKind;

/// An operand written in the instruction that uses it.
#[derive(Debug, Clone)]
pub struct InlineOperand {
    kind: OperandKind,
    bytes: Vec<u8>,
}

impl InlineOperand {
    /// An operand taken from the stack.
    pub const STACK: Self = Self { kind: OperandKind::Stack, bytes: Vec::new() };

    pub const fn new(kind: OperandKind, bytes: Vec<u8>) -> Self {
        Self { kind, bytes }
    }

    pub fn variable(entry: VariableEntry) -> Self {
        let kind = if entry.is_global { OperandKind::Global } else { OperandKind::Local };
        Self { kind, bytes: entry.slot.to_le_bytes().to_vec() }
    }

    pub const fn kind(&self) -> OperandKind {
        self.kind
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Whether it is read from a variable, which can change before the instruction runs.
    pub const fn is_variable(&self) -> bool {
        matches!(self.kind, OperandKind::Local | OperandKind::Global | OperandKind::Place)
    }
}

/// Opcode of an operator that gives a value from two others.
pub const fn operation_opcode(operator: TokenKind) -> Option<ApicaBytecode> {
    Some(match operator {
        TokenKind::Plus | TokenKind::PlusEquals => ApicaBytecode::Add,
        TokenKind::Minus | TokenKind::MinusEquals => ApicaBytecode::Subtract,
        TokenKind::Star | TokenKind::StarEquals => ApicaBytecode::Multiply,
        TokenKind::Slash | TokenKind::SlashEquals => ApicaBytecode::Divide,
        TokenKind::Percent | TokenKind::PercentEquals => ApicaBytecode::Modulo,
        TokenKind::LeftShift | TokenKind::LeftShiftEquals => ApicaBytecode::LeftShift,
        TokenKind::RightShift | TokenKind::RightShiftEquals => ApicaBytecode::RightShift,
        TokenKind::Ampersand | TokenKind::AmpersandEquals => ApicaBytecode::BitwiseAnd,
        TokenKind::Pipe | TokenKind::PipeEquals => ApicaBytecode::BitwiseOr,
        TokenKind::Hat | TokenKind::HatEquals => ApicaBytecode::BitwiseXor,
        _ => return comparison_opcode(operator),
    })
}

const fn comparison_opcode(operator: TokenKind) -> Option<ApicaBytecode> {
    Some(match operator {
        TokenKind::EqualsEquals => ApicaBytecode::Equals,
        TokenKind::BangEquals => ApicaBytecode::NotEquals,
        TokenKind::Less => ApicaBytecode::LessThan,
        TokenKind::LessEquals => ApicaBytecode::LessOrEquals,
        TokenKind::Greater => ApicaBytecode::GreaterThan,
        TokenKind::GreaterEquals => ApicaBytecode::GreaterOrEquals,
        _ => return None,
    })
}

pub fn type_of(node: &Node) -> &TypeValue {
    &node.effective().info.associated_type
}

fn is_number(ty: &TypeValue) -> bool {
    !ty.is_nullable && matches!(ty.kind, TypeBytecode::Int | TypeBytecode::UnsignedInt | TypeBytecode::Float)
}

/// Kind of the number that `node` gives, when it is known and not null.
fn number_kind(node: &Node) -> Option<NumberKind> {
    let ty = node.info.coerce_to.as_ref().unwrap_or_else(|| type_of(node));
    kind_of(ty)
}

fn kind_of(ty: &TypeValue) -> Option<NumberKind> {
    match ty.kind {
        _ if ty.is_nullable => None,
        TypeBytecode::Int => Some(NumberKind::Int),
        TypeBytecode::UnsignedInt => Some(NumberKind::Uint),
        TypeBytecode::Float => Some(NumberKind::Float),
        _ => None,
    }
}

/// The typed form of `left operator right`, when the types of the operands give one.
fn typed_operator(operator: ApicaBytecode, left: &Node, right: &Node) -> Option<TypedOperator> {
    let (mut left_kind, mut right_kind) = (number_kind(left)?, number_kind(right)?);
    // A literal that both types can hold is of the type of the other operand.
    let fits_int = |node: &Node| {
        node.info.coerce_to.is_none()
            && matches!(&node.effective().content, NodeContent::Literal(literal)
                if matches!(literal.value, Value::UnsignedInteger(Some(value)) if i64::try_from(value).is_ok()))
    };
    if right_kind == NumberKind::Int && fits_int(left) {
        left_kind = NumberKind::Int;
    } else if left_kind == NumberKind::Int && fits_int(right) {
        right_kind = NumberKind::Int;
    }
    TypedOperator::find(operator, left_kind, right_kind)
}

/// How `left operator right` is written in a fused instruction.
pub fn operator_byte(operator: ApicaBytecode, left: &Node, right: &Node) -> u8 {
    typed_operator(operator, left, right).map_or(operator as u8, TypedOperator::to_u8)
}

/// Whether evaluating `node` modifies nothing: what is read before or after it is the same.
pub fn changes_nothing(node: &Node) -> bool {
    effects::is_inert(node) || is_repeatable(node)
}

/// Whether `node` is a variable, an attribute or an element that a reference can designate: its
/// value can then be read where it is, instead of being copied.
pub fn is_readable_in_place(node: &Node) -> bool {
    if node.info.coerce_to.is_some() {
        return false;
    }
    let target = node.effective();
    match &target.content {
        NodeContent::VarConstCall(call) => call.function.is_none(),
        NodeContent::UnaryOp(op) => op.operator == TokenKind::Star && is_repeatable(&op.operand),
        NodeContent::BinaryOp(op) if op.field_index.is_some() => is_readable_in_place(&op.left),
        NodeContent::BinaryOp(op) if op.operator == TokenKind::LeftBracket => {
            matches!(type_of(&op.left).kind, TypeBytecode::List | TypeBytecode::Dict)
                && is_readable_in_place(&op.left)
                && op.right.as_deref().is_some_and(changes_nothing)
        }
        _ => false,
    }
}

impl Emitter<'_> {
    /// `node` as an operand written in an instruction: a variable, an attribute or an element
    /// reached from one, or a number or a text known at compile time.
    pub fn inline_operand(&mut self, node: &Node) -> Option<InlineOperand> {
        if node.info.coerce_to.is_some() {
            return None;
        }
        let target = node.effective();
        if let Some(entry) = self.hoisted_entry(target) {
            return Some(InlineOperand::variable(entry));
        }
        match &target.content {
            NodeContent::VarConstCall(call) if call.function.is_none() => {
                Some(InlineOperand::variable(self.get_variable(&call.name)))
            }
            NodeContent::Literal(literal) => self.inline_constant(&literal.value),
            NodeContent::BinaryOp(_) | NodeContent::UnaryOp(_) => {
                self.read_place(node).filter(|place| place.stacked.is_empty()).map(InlineOperand::from)
            }
            _ => None,
        }
    }

    pub fn inline_constant(&mut self, value: &Value) -> Option<InlineOperand> {
        let (kind, bytes) = match value {
            Value::UnsignedInteger(Some(value)) => match u16::try_from(*value) {
                Ok(value) => (OperandKind::SmallUint, value.to_le_bytes().to_vec()),
                Err(_) => (OperandKind::Uint, value.to_le_bytes().to_vec()),
            },
            Value::Integer(Some(value)) if i16::try_from(*value).is_ok() => {
                (OperandKind::SmallInt, (*value as i16).to_le_bytes().to_vec())
            }
            Value::Integer(Some(value)) => (OperandKind::Int, value.to_le_bytes().to_vec()),
            Value::Float(Some(value)) => (OperandKind::Float, value.to_bits().to_le_bytes().to_vec()),
            Value::String(Some(text)) => (OperandKind::Text, self.intern(text)?.to_le_bytes().to_vec()),
            _ => return None,
        };
        Some(InlineOperand { kind, bytes })
    }

    pub fn write_inline_operand(&mut self, operand: &InlineOperand) -> Result<(), InternalError> {
        operand.bytes.iter().try_for_each(|&byte| self.write_u8(byte))
    }

    /// The operands `left` and `right` as they are written in an instruction, after emitting
    /// those that it takes from the stack.
    fn emit_operands(&mut self, left: &Node, right: &Node) -> Result<(InlineOperand, InlineOperand), InternalError> {
        let inline_right = self.inline_operand(right);
        // The variable is read by the instruction, after `right` runs: it must not change it.
        let inline_left = self
            .inline_operand(left)
            .filter(|operand| !operand.is_variable() || inline_right.is_some() || changes_nothing(right));
        if inline_left.is_none() {
            left.emit(self)?;
        }
        if inline_right.is_none() {
            right.emit(self)?;
        }
        Ok((inline_left.unwrap_or(InlineOperand::STACK), inline_right.unwrap_or(InlineOperand::STACK)))
    }

    fn write_operands(&mut self, left: InlineOperand, right: InlineOperand) -> Result<(), InternalError> {
        self.write_u8(left.kind as u8 | (right.kind as u8) << 4)?;
        self.write_inline_operand(&left)?;
        self.write_inline_operand(&right)
    }

    /// Emits `left operator right`, leaving the result on the stack.
    pub fn emit_operation(&mut self, operator: ApicaBytecode, left: &Node, right: &Node) -> Result<(), InternalError> {
        let written = operator_byte(operator, left, right);
        let (left, right) = self.emit_operands(left, right)?;
        if left.kind == OperandKind::Stack && right.kind == OperandKind::Stack {
            return self.write_op(operator);
        }
        self.write_op(ApicaBytecode::Operation)?;
        self.write_u8(written)?;
        self.write_operands(left, right)
    }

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
