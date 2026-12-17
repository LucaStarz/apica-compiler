//! Branches that are the same, never chosen or empty, and errors that are hidden.

use crate::core::analyzer::Analyzer;
use crate::core::effects;
use crate::core::walk::{is_empty_block, is_repeatable, is_same, span};
use crate::nodes::control_flow::if_else::NodeIfElse;
use crate::nodes::control_flow::try_catch::CatchClause;
use crate::nodes::node::{Node, NodeContent};

pub fn check_if(node: &NodeIfElse, analyzer: &mut Analyzer) {
    if node.condition.known_truth().is_some() {
        return;
    }
    let position = node.condition.position;
    match node.else_body.as_deref() {
        None if is_empty_block(&node.if_body) => {
            let consequence = if effects::is_inert(&node.condition) { " and is not compiled" } else { "" };
            analyzer.report_warning(position, format!("This `if` has an empty body{consequence}"));
        }
        Some(else_body) if !is_empty_block(else_body) && is_same(&node.if_body, else_body) => {
            analyzer.report_warning(position, "Both branches of this `if` do the same thing");
        }
        _ => {}
    }

    // `if (a) … else if (b) … else if (a) …`
    if !is_repeatable(&node.condition) {
        return;
    }
    let mut next = node.else_body.as_deref();
    while let Some(Node { content: NodeContent::IfElse(other), .. }) = next {
        if is_same(&node.condition, &other.condition) {
            analyzer.report_warning_with(
                other.condition.position,
                "This condition is already tested by a previous `if`: this branch never runs",
                vec![(node.condition.position, "tested here".to_string())],
            );
            analyzer.mark_unused_code(span(&other.if_body));
            return;
        }
        // Computing this one can change the next ones.
        if !is_repeatable(&other.condition) {
            return;
        }
        next = other.else_body.as_deref();
    }
}

/// A `catch` that does nothing, unless the name of its variable starts with `_`.
pub fn check_catch(clause: &CatchClause, analyzer: &mut Analyzer) {
    let is_deliberate = clause.catch_var.as_deref().is_some_and(|name| name.starts_with('_'));
    if is_empty_block(&clause.body) && !is_deliberate {
        analyzer.report_warning(
            clause.var_position.unwrap_or(clause.body.position),
            "This `catch` hides the error: start the name of its variable with `_` if it is deliberate",
        );
    }
}

/// `x = x`
pub fn check_assignment(left: &Node, right: &Node, analyzer: &mut Analyzer) {
    if is_repeatable(left) && is_same(left, right) {
        let consequence = if matches!(left.content, NodeContent::VarConstCall(_)) { " and is not compiled" } else { "" };
        analyzer.report_warning(left.position, format!("This assignment gives a variable its own value{consequence}"));
    }
}
