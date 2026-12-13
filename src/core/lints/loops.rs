//! Loops whose condition cannot change.

use apica_common::bytecodes::{BuiltinMethodBytecode, TypeBytecode};
use crate::core::analyzer::Analyzer;
use crate::core::walk::{contains, modified_place, place_root};
use crate::nodes::declarations::structure::display_name;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::constants::lookup_builtin_method;
use crate::utils::token::TokenKind;

/// Warns when nothing in the `parts` of a loop (its body and its step) changes what its
/// condition depends on, nor leaves the loop. Called in the scope of the loop.
pub fn check_condition_changes(condition: &Node, parts: &[&Node], analyzer: &mut Analyzer) {
    let mut names = Vec::new();
    if condition.known_truth().is_some() || !collect_names(condition, &mut names) || names.is_empty() {
        return;
    }
    let mut is_global = false;
    let mut is_referenced = false;
    for name in &names {
        let Some(symbol) = analyzer.lookup_symbol(name) else {
            return;
        };
        if matches!(symbol.var_type.kind, TypeBytecode::Reference | TypeBytecode::Any) {
            return;
        }
        is_global |= symbol.is_global && !symbol.is_const;
        is_referenced |= analyzer.referenced_symbols.contains(&symbol.position);
    }

    let mut changes = |node: &Node| match &node.content {
        NodeContent::Return(_) | NodeContent::Break | NodeContent::Throw(_) | NodeContent::Bad => true,
        // It can change the globals, and what it has a reference to.
        NodeContent::FunctionCall(call)
            if (call.func_index.is_some() || call.callee.is_some()) && (is_global || is_referenced) =>
        {
            true
        }
        NodeContent::PackageCall(call) if call.builtin_id.is_none() && (is_global || is_referenced) => true,
        NodeContent::UnaryOp(op) if op.operator == TokenKind::Ampersand => {
            place_root(&op.operand).is_none_or(|(name, _)| names.contains(&name))
        }
        _ => modified_place(node).is_some_and(|place| match place_root(place) {
            Some((name, through_reference)) => names.contains(&name) || through_reference && is_referenced,
            None => is_referenced,
        }),
    };
    if parts.iter().any(|part| contains(part, &mut changes)) {
        return;
    }
    let mut listed: Vec<String> = names.iter().map(|name| format!("`{}`", display_name(name))).collect();
    let last = listed.pop().unwrap_or_default();
    let list = if listed.is_empty() { last } else { format!("{} or {last}", listed.join(", ")) };
    analyzer.report_warning(
        condition.position,
        format!("This loop never ends once it starts: nothing in it changes {list}"),
    );
}

/// Adds the variables `node` depends on to `names`. `false` when it depends on something else.
fn collect_names<'n>(node: &'n Node, names: &mut Vec<&'n str>) -> bool {
    match &node.content {
        _ if matches!(node.effective().content, NodeContent::Literal(_)) => true,
        NodeContent::VarConstCall(call) if call.function.is_none() => {
            if !names.contains(&call.name.as_str()) {
                names.push(&call.name);
            }
            true
        }
        NodeContent::Parameter(parameter) => collect_names(&parameter.expression, names),
        NodeContent::UnaryOp(op) => {
            matches!(op.operator, TokenKind::Bang | TokenKind::Minus | TokenKind::Tilde)
                && collect_names(&op.operand, names)
        }
        NodeContent::BinaryOp(op) => {
            let Some(right) = op.right.as_deref() else {
                return false;
            };
            if Analyzer::is_assignment_operator(op.operator) || !collect_names(&op.left, names) {
                return false;
            }
            if op.operator != TokenKind::Dot {
                return collect_names(right, names);
            }
            match &right.content {
                // An attribute, or a property such as `length`.
                NodeContent::VarConstCall(_) => true,
                NodeContent::FunctionCall(call) => {
                    !call.is_method
                        && op.place_method().is_none()
                        && lookup_builtin_method(&call.name).is_some_and(|method| {
                            !method.bytecode.takes_function() && method.bytecode != BuiltinMethodBytecode::RandomChoice
                        })
                        && call.parameters.iter().all(|parameter| collect_names(parameter, names))
                }
                _ => false,
            }
        }
        _ => false,
    }
}
