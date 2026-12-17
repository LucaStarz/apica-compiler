//! Code that does what it means, but could say it more simply: `!(a == b)`, `? c : true : false`,
//! `if (c) return true else return false`, an `else` after a `return`, and empty loops.

use apica_common::values::Value;
use crate::core::analyzer::Analyzer;
use crate::core::walk::{is_empty_block, single_statement};
use crate::nodes::node::{Node, NodeContent};
use crate::utils::position::Position;
use crate::utils::token::TokenKind;

/// The boolean that `node` is when it is a `true` or `false` written in the code.
fn written_bool(node: &Node) -> Option<bool> {
    match &node.content {
        NodeContent::Literal(literal) => match literal.value {
            Value::Boolean(Some(value)) => Some(value),
            _ => None,
        },
        _ => None,
    }
}

/// The boolean that a body returns when it is only `return true` or `return false`.
fn returned_bool(body: &Node) -> Option<bool> {
    match &single_statement(body)?.content {
        NodeContent::Return(ret) => written_bool(ret.expression.as_deref()?),
        _ => None,
    }
}

/// `!(a == b)`, to write `a != b`, and `!(a != b)`, to write `a == b`.
pub fn check_negated_comparison(operand: &Node, pos: Position, analyzer: &mut Analyzer) {
    let NodeContent::BinaryOp(op) = &operand.content else {
        return;
    };
    let (written, better) = match op.operator {
        TokenKind::EqualsEquals => ("!(a == b)", "a != b"),
        TokenKind::BangEquals => ("!(a != b)", "a == b"),
        _ => return,
    };
    analyzer.report_warning(pos, format!("`{written}` is simpler as `{better}`"));
}

/// `if (c) return true else return false`, to write `return c`.
pub fn check_boolean_return(condition: &Node, if_body: &Node, else_body: Option<&Node>, analyzer: &mut Analyzer) {
    let (Some(first), Some(second)) = (returned_bool(if_body), else_body.and_then(returned_bool)) else {
        return;
    };
    let message = match (first, second) {
        (true, false) => "This `if` returns its condition: write `return` followed by the condition",
        (false, true) => "This `if` returns the opposite of its condition: write `return !(…)` with the condition",
        _ => return,
    };
    analyzer.report_warning(condition.position, message);
}

/// `? c : true : false`, to write `c`.
pub fn check_boolean_ternary(true_value: &Node, false_value: &Node, pos: Position, analyzer: &mut Analyzer) {
    let message = match (written_bool(true_value), written_bool(false_value)) {
        (Some(true), Some(false)) => "This ternary gives its condition: write the condition alone",
        (Some(false), Some(true)) => "This ternary gives the opposite of its condition: write `!(…)` with the condition",
        _ => return,
    };
    analyzer.report_warning(pos, message);
}

/// `if (c) { … return } else { … }`: the `else` is not needed, its code can follow the `if`.
pub fn check_needless_else(else_body: &Node, analyzer: &mut Analyzer) {
    analyzer.report_warning(
        else_body.position,
        "This `else` is not needed: the `if` branch always leaves, so its code can follow the `if`",
    );
}

/// A loop whose body is empty: it does nothing, and never ends when its condition is always true.
pub fn check_empty_loop(condition: &Node, body: &Node, analyzer: &mut Analyzer) {
    if !is_empty_block(body) {
        return;
    }
    if condition.known_truth() == Some(true) {
        analyzer.report_warning(condition.position, "This loop does nothing and never ends: its body is empty");
    } else {
        analyzer.report_warning(condition.position, "The body of this loop is empty");
    }
}
