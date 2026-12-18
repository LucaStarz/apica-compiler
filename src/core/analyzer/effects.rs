//! What an expression does besides giving a value.

use apica_common::bytecodes::{BuiltinMethodBytecode, TypeBytecode};
use apica_common::values::TypeValue;
use crate::core::analyzer::Analyzer;
use crate::core::optimizer::folding;
use crate::core::walk::is_empty_block;
use crate::nodes::declarations::structure::THIS_NAME;
use crate::nodes::node::{Node, NodeContent};
use crate::nodes::operations::binary_op::NodeBinaryOperation;
use crate::utils::constants::{lookup_builtin_method, lookup_method_call};
use crate::utils::token::TokenKind;

/// Whether `node`, written as a statement, does something: anything but an expression whose
/// only purpose is its value. `f() + 1` does not, as the addition is lost.
pub fn has_effect(node: &Node) -> bool {
    let target = node.effective();
    match &target.content {
        NodeContent::Literal(_)
        | NodeContent::ListLiteral(_)
        | NodeContent::DictLiteral(_)
        | NodeContent::VarConstCall(_)
        | NodeContent::Typeof(_)
        | NodeContent::Lambda(_) => false,
        NodeContent::PackageCall(call) => !matches!(call.flatten().1.content, NodeContent::VarConstCall(_)),
        NodeContent::UnaryOp(op) => matches!(op.operator, TokenKind::PlusPlus | TokenKind::MinusMinus),
        NodeContent::TernaryOp(op) => has_effect(&op.true_expression) || has_effect(&op.false_expression),
        NodeContent::BinaryOp(op) => {
            let Some(right) = op.right.as_deref() else {
                return true;
            };
            match op.operator {
                TokenKind::AmpersandAmpersand | TokenKind::PipePipe | TokenKind::QuestionQuestion => has_effect(right),
                TokenKind::Dot | TokenKind::QuestionDot => {
                    op.method_call().is_some() || op.place_method().is_some() || runs_a_function(op)
                }
                operator => Analyzer::is_assignment_operator(operator),
            }
        }
        _ => true,
    }
}

/// Whether `node` is `x = x`, `x` being a variable.
pub fn is_self_assignment(node: &Node) -> bool {
    match &node.content {
        NodeContent::BinaryOp(op) if op.operator == TokenKind::Equals => match (&op.left.content, op.right.as_deref()) {
            (NodeContent::VarConstCall(left), Some(Node { content: NodeContent::VarConstCall(right), .. })) => {
                left.name == right.name
            }
            _ => false,
        },
        _ => false,
    }
}

/// Whether `node`, as a statement, can be left out of the emitted code.
pub fn is_useless_statement(node: &Node) -> bool {
    is_inert(node)
        || is_self_assignment(node)
        || matches!(&node.content, NodeContent::IfElse(n)
            if n.else_body.is_none() && is_empty_block(&n.if_body) && is_inert(&n.condition))
}

/// Whether evaluating `node` does nothing at all, and cannot throw: it can be left out when its
/// value is not used.
pub fn is_inert(node: &Node) -> bool {
    let target = node.effective();
    match &target.content {
        NodeContent::Literal(_) | NodeContent::VarConstCall(_) | NodeContent::Typeof(_) | NodeContent::Lambda(_) => true,
        NodeContent::PackageCall(call) => match (&call.next.content, call.builtin_id) {
            (NodeContent::FunctionCall(function), Some(bytecode)) => folding::never_fails(bytecode, &function.parameters),
            _ => !has_effect(target),
        },
        NodeContent::ListLiteral(list) => list.items.iter().all(is_inert),
        NodeContent::UnaryOp(op) => match op.operator {
            TokenKind::Bang => is_inert(&op.operand),
            TokenKind::Minus => is_inert(&op.operand) && is_number(type_of(&op.operand)),
            _ => false,
        },
        NodeContent::TernaryOp(op) => {
            is_inert(&op.condition) && is_inert(&op.true_expression) && is_inert(&op.false_expression)
        }
        NodeContent::BinaryOp(op) => is_inert_operation(op),
        _ => false,
    }
}

fn is_inert_operation(op: &NodeBinaryOperation) -> bool {
    let Some(right) = op.right.as_deref() else {
        return false;
    };
    if !is_inert(&op.left) {
        return false;
    }
    let left_type = type_of(&op.left);
    // An attribute of an instance, or of the one a method works on.
    if op.field_index.is_some() {
        let is_this = matches!(&op.left.content, NodeContent::VarConstCall(call) if call.name == THIS_NAME);
        return is_this || left_type.kind == TypeBytecode::Struct && !left_type.is_nullable;
    }
    if op.operator == TokenKind::Dot {
        return is_inert_member(left_type, right);
    }
    if !is_inert(right) {
        return false;
    }
    let right_type = type_of(right);
    let is_text = |ty: &TypeValue| ty.kind == TypeBytecode::String;
    match op.operator {
        TokenKind::AmpersandAmpersand | TokenKind::PipePipe | TokenKind::QuestionQuestion => true,
        TokenKind::EqualsEquals | TokenKind::BangEquals => {
            is_scalar(left_type) && is_scalar(right_type) || is_text(left_type) && is_text(right_type)
        }
        // A `float` can be `NaN`, which has no order.
        TokenKind::Less | TokenKind::LessEquals | TokenKind::Greater | TokenKind::GreaterEquals => {
            is_number(left_type)
                && is_number(right_type)
                && left_type.kind != TypeBytecode::Float
                && right_type.kind != TypeBytecode::Float
        }
        TokenKind::Plus | TokenKind::Minus | TokenKind::Star => is_number(left_type) && is_number(right_type),
        // By a constant that is not zero.
        TokenKind::Slash | TokenKind::Percent => {
            is_number(left_type) && is_number(right_type) && right.known_truth() == Some(true)
        }
        _ => false,
    }
}

/// `list.length`, `text.toUpper()`: on a collection that is never null.
fn is_inert_member(receiver: &TypeValue, member: &Node) -> bool {
    use BuiltinMethodBytecode as M;
    let name = match &member.content {
        NodeContent::VarConstCall(property) => &property.name,
        NodeContent::FunctionCall(call) if call.callee.is_none() && !call.is_method && call.parameters.is_empty() => {
            &call.name
        }
        _ => return false,
    };
    let Some(method) = lookup_builtin_method(name).filter(|_| !receiver.is_nullable) else {
        return false;
    };
    match method.bytecode {
        M::Length | M::IsEmpty => {
            matches!(receiver.kind, TypeBytecode::String | TypeBytecode::List | TypeBytecode::Dict)
        }
        M::ToUpper | M::ToLower | M::Trim | M::TrimStart | M::TrimEnd | M::Chars => {
            receiver.kind == TypeBytecode::String
        }
        _ => false,
    }
}

/// Whether `op` calls a builtin method with a function, which can do anything.
fn runs_a_function(op: &NodeBinaryOperation) -> bool {
    let Some(NodeContent::FunctionCall(call)) = op.right.as_deref().map(|right| &right.content) else {
        return false;
    };
    // An unknown method is already reported.
    lookup_method_call(&call.name, &call.parameters)
        .is_none_or(|method| method.bytecode.takes_function())
}

fn type_of(node: &Node) -> &TypeValue {
    &node.effective().info.associated_type
}

fn is_number(ty: &TypeValue) -> bool {
    !ty.is_nullable && matches!(ty.kind, TypeBytecode::Int | TypeBytecode::UnsignedInt | TypeBytecode::Float)
}

/// Types whose values can all be compared with `==`, null included.
fn is_scalar(ty: &TypeValue) -> bool {
    matches!(
        ty.kind,
        TypeBytecode::Int | TypeBytecode::UnsignedInt | TypeBytecode::Float | TypeBytecode::Bool | TypeBytecode::Char
    )
}
