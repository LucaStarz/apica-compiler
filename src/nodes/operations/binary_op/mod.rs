mod analysis;
mod casts;
mod emission;
mod enums;

use std::io::Write;
use apica_common::bytecodes::TypeBytecode;
use apica_common::utils::InternalError;
use apica_common::values::Value;
use crate::core::analyzer::Analyzer;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::indent::calculate_indent;
use crate::utils::token::TokenKind;

pub(crate) use enums::enum_members_list;

#[derive(Debug, Clone)]
pub struct NodeBinaryOperation {
    pub operator: TokenKind,
    pub left: Box<Node>,
    pub right: Option<Box<Node>>,
    /// Set by the analyzer for `instance.attribute`: index of the attribute.
    pub field_index: Option<u16>,
}

impl NodeBinaryOperation {
    pub(crate) fn extract_root_var_name(node: &Node) -> Option<&str> {
        let mut curr = node.effective();
        while let NodeContent::BinaryOp(op) = &curr.content {
            if op.operator == TokenKind::LeftBracket {
                curr = op.left.effective();
            } else {
                break;
            }
        }
        if let NodeContent::VarConstCall(vc) = &curr.content {
            Some(&vc.name)
        } else {
            None
        }
    }

    /// Whether the emitted code leaves nothing on the stack: an assignment to an element
    /// of a variable (`list[i] = v`) or of a dereferenced reference (`(*r)[i] = v`)
    /// writes the container back without keeping a value.
    pub fn consumes_its_value(&self) -> bool {
        if self.right.is_none() || !Analyzer::is_assignment_operator(self.operator) {
            return false;
        }
        let NodeContent::BinaryOp(index_op) = &self.left.content else {
            return false;
        };
        index_op.operator == TokenKind::LeftBracket
            && index_op.right.is_some()
            && match &index_op.left.content {
                NodeContent::VarConstCall(_) => true,
                NodeContent::UnaryOp(deref) => deref.operator == TokenKind::Star,
                NodeContent::BinaryOp(access) => access.is_stored_in_place(),
                _ => false,
            }
    }

    /// Whether this is `instance.method(…)`.
    pub fn method_call(&self) -> Option<&Node> {
        let right = self.right.as_deref()?;
        matches!(&right.content, NodeContent::FunctionCall(call) if call.is_method).then_some(right)
    }

    /// The operand that this operation gives as it is, or its negation: `x * 1`, `x + 0`,
    /// `ready == true`, `ready == false`.
    pub(crate) fn simplified(&self) -> Option<(&Node, bool)> {
        use TypeBytecode as T;
        let right = self.right.as_deref()?;
        let constant = |node: &Node| match &node.effective().content {
            NodeContent::Literal(literal) => Some(literal.value.clone()),
            _ => None,
        };
        let (operand, value, is_left) = match (constant(&self.left), constant(right)) {
            (None, Some(value)) => (&*self.left, value, true),
            (Some(value), None) => (right, value, false),
            _ => return None,
        };
        let ty = &operand.effective().info.associated_type;
        if ty.is_nullable {
            return None;
        }
        if let (T::Bool, Value::Boolean(Some(value))) = (ty.kind, &value) {
            return match self.operator {
                TokenKind::EqualsEquals => Some((operand, !value)),
                TokenKind::BangEquals => Some((operand, *value)),
                _ => None,
            };
        }
        // The constant must not change the type of the result.
        let number = match (ty.kind, &value) {
            (T::Int | T::UnsignedInt | T::Float, Value::UnsignedInteger(Some(value))) => *value as f64,
            (T::Int | T::Float, Value::Integer(Some(value))) => *value as f64,
            (T::Float, Value::Float(Some(value))) => *value,
            _ => return None,
        };
        let is_neutral = match self.operator {
            TokenKind::Star => number == 1.0,
            TokenKind::Slash => is_left && number == 1.0,
            // `-0.0 + 0` is `0.0`.
            TokenKind::Plus => number == 0.0 && ty.kind != T::Float,
            TokenKind::Minus => is_left && number == 0.0 && ty.kind != T::Float,
            _ => false,
        };
        is_neutral.then_some((operand, false))
    }

    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodeBinaryOperation<op: {:?}>", self.operator)
            .map_err(|_| InternalError::WriteFailed)?;
        let mut indent_buf = [0u8; 512];
        let child_indent = calculate_indent(indent, &mut indent_buf);
        self.left.show(child_indent, io)?;
        if let Some(r) = &self.right {
            r.show(child_indent, io)?;
        }
        Ok(())
    }

    /// Whether `node` is `instance?.attribute`, which cannot be assigned or referenced.
    pub(crate) fn is_conditional_attribute(node: &Node) -> bool {
        matches!(&node.content, NodeContent::BinaryOp(access) if access.operator == TokenKind::QuestionDot && access.field_index.is_some())
    }
}
