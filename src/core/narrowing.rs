//! Null checks: where a nullable variable is known not to be null, so that it can be used
//! where a `!` type is expected.
//!
//! A condition such as `x != null` makes `x` non-null in the code it guards, and
//! `if (x == null) return` makes it non-null in the rest of the block. Assigning a value that
//! may be null, or taking a reference to the variable, forgets what was known. Only locals,
//! parameters and constants are concerned: any function call can change a global variable.

use std::collections::HashSet;
use apica_common::values::Value;
use crate::core::walk;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::position::Position;
use crate::utils::token::TokenKind;

/// A variable known not to be null: the position of its declaration and its name.
pub type NonNullKey = (Position, String);

/// Names of the variables that are not null when `condition` evaluates to `when`.
pub fn non_null_facts(condition: &Node, when: bool) -> Vec<String> {
    let mut facts = Vec::new();
    collect_facts(condition, when, &mut facts);
    facts
}

fn collect_facts(condition: &Node, when: bool, facts: &mut Vec<String>) {
    match &condition.content {
        NodeContent::UnaryOp(op) if op.operator == TokenKind::Bang => {
            collect_facts(&op.operand, !when, facts);
        }
        NodeContent::BinaryOp(op) => {
            let Some(right) = op.right.as_deref() else {
                return;
            };
            match op.operator {
                // `a && b` is true when both are; `a || b` is false when both are.
                TokenKind::AmpersandAmpersand if when => {
                    collect_facts(&op.left, true, facts);
                    collect_facts(right, true, facts);
                }
                TokenKind::PipePipe if !when => {
                    collect_facts(&op.left, false, facts);
                    collect_facts(right, false, facts);
                }
                TokenKind::BangEquals | TokenKind::EqualsEquals => {
                    // `x != null` is true, or `x == null` is false.
                    if when != (op.operator == TokenKind::BangEquals) {
                        return;
                    }
                    let name = match (&op.left.content, &right.content) {
                        (NodeContent::VarConstCall(vc), other) | (other, NodeContent::VarConstCall(vc))
                            if is_null_literal(other) =>
                        {
                            &vc.name
                        }
                        _ => return,
                    };
                    facts.push(name.clone());
                }
                _ => {}
            }
        }
        _ => {}
    }
}

fn is_null_literal(content: &NodeContent) -> bool {
    matches!(content, NodeContent::Literal(lit) if matches!(lit.value, Value::Null))
}

/// Names of the variables that `node` may set to null: assigned with `=`, or referenced with
/// `&` (the reference can then change them).
pub fn reassigned_names(node: &Node) -> HashSet<String> {
    let mut names = HashSet::new();
    collect_reassigned(node, &mut names);
    names
}

fn collect_reassigned(node: &Node, names: &mut HashSet<String>) {
    match &node.content {
        NodeContent::BinaryOp(op) if op.operator == TokenKind::Equals => {
            if let NodeContent::VarConstCall(vc) = &op.left.content {
                names.insert(vc.name.clone());
            }
        }
        NodeContent::UnaryOp(op) if op.operator == TokenKind::Ampersand => {
            if let NodeContent::VarConstCall(vc) = &op.operand.content {
                names.insert(vc.name.clone());
            }
        }
        // A lambda only sees its parameters and the globals.
        NodeContent::Lambda(_) => return,
        _ => {}
    }
    walk::written_children(node, &mut |child| collect_reassigned(child, names));
}
