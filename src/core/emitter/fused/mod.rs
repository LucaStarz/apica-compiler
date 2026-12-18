//! Instructions that do the work of several: an operation whose operands are variables and
//! constants, a comparison followed by a jump, the update of a variable, and what is read from a
//! collection without copying it.

mod jumps;
mod updates;

use apica_common::bytecodes::{ApicaBytecode, OperandKind, TypeBytecode};
use apica_common::operations::numbers::{NumberKind, TypedOperator};
use apica_common::utils::InternalError;
use apica_common::values::{TypeValue, Value};
use crate::core::analyzer::effects;
use crate::core::emitter::{Emitter, VariableEntry};
use crate::core::walk::is_repeatable;
use crate::nodes::node::{Node, NodeContent};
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
}
