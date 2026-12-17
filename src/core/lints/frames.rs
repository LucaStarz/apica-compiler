//! Work that `entry update` repeats on every frame when it should be done once: loading a
//! resource, or creating a timer.

use crate::core::analyzer::Analyzer;
use crate::core::walk::written_children;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::token::TokenKind;

/// Builtins that load a resource from a file, or create one.
const LOADERS: &[&str] = &["LoadFont", "LoadShader", "LoadSound", "LoadSpritesheet2D", "LoadAppIcon", "CreateCanvas"];
/// Builtins that create a timer.
const TIMERS: &[&str] = &["Every", "After"];

/// Reports the loaders and the timers that the body of `entry update` calls whatever happens,
/// so on every frame. A call under a condition, in a loop or in a lambda is left alone: it may
/// run only once (`if (level_changed) …`).
pub fn check_update(body: &Node, analyzer: &mut Analyzer) {
    let mut calls = Vec::new();
    collect_unconditional_calls(body, &mut calls);
    for (name, position) in calls {
        if LOADERS.contains(&name.as_str()) {
            analyzer.report_warning(
                position,
                format!("`APICA::{name}` runs on every frame here: call it once in `entry init` and keep the result in a global"),
            );
        } else if TIMERS.contains(&name.as_str()) {
            analyzer.report_warning(
                position,
                format!("`APICA::{name}` creates a new timer on every frame here: call it once, in `entry init`"),
            );
        }
    }
}

fn collect_unconditional_calls(node: &Node, calls: &mut Vec<(String, crate::utils::position::Position)>) {
    match &node.content {
        NodeContent::PackageCall(call) if call.builtin_id.is_some() => {
            if let NodeContent::FunctionCall(function) = &call.next.content {
                calls.push((function.name.clone(), node.position));
            }
            written_children(node, &mut |child| collect_unconditional_calls(child, calls));
        }
        // Only what always runs: the condition of a branch or a loop, not its bodies.
        NodeContent::IfElse(n) => collect_unconditional_calls(&n.condition, calls),
        NodeContent::Switch(n) => collect_unconditional_calls(&n.value, calls),
        NodeContent::While(n) if !n.tests_after => collect_unconditional_calls(&n.condition, calls),
        NodeContent::For(n) => {
            n.init.iter().for_each(|init| collect_unconditional_calls(init, calls));
            collect_unconditional_calls(&n.condition, calls);
        }
        NodeContent::Foreach(n) => collect_unconditional_calls(&n.collection, calls),
        NodeContent::TernaryOp(n) => collect_unconditional_calls(&n.condition, calls),
        NodeContent::TryCatch(n) => collect_unconditional_calls(&n.try_body, calls),
        NodeContent::BinaryOp(op) if matches!(op.operator, TokenKind::AmpersandAmpersand | TokenKind::PipePipe | TokenKind::QuestionQuestion) => {
            collect_unconditional_calls(&op.left, calls);
        }
        NodeContent::Lambda(_) => {}
        _ => written_children(node, &mut |child| collect_unconditional_calls(child, calls)),
    }
}
