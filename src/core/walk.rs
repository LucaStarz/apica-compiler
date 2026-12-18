//! Visits the nodes of an analyzed program.

use crate::core::analyzer::flow;
use crate::nodes::calls::func_call::{CompiledArg, NodeFunctionCall};
use crate::nodes::node::{Node, NodeContent};
use crate::utils::position::Position;
use crate::utils::token::TokenKind;

/// Calls `visit` on the direct children of `node` that the source contains, in order.
pub fn written_children<'n>(node: &'n Node, visit: &mut dyn FnMut(&'n Node)) {
    match &node.content {
        NodeContent::IfElse(n) => {
            visit(&n.condition);
            visit(&n.if_body);
            n.else_body.iter().for_each(|body| visit(body));
        }
        NodeContent::Switch(n) => {
            visit(&n.value);
            for case in &n.cases {
                case.values.iter().for_each(&mut *visit);
                visit(&case.body);
            }
            n.default_body.iter().for_each(|body| visit(body));
        }
        NodeContent::While(n) if n.tests_after => {
            visit(&n.body);
            visit(&n.condition);
        }
        NodeContent::While(n) => {
            visit(&n.condition);
            visit(&n.body);
        }
        NodeContent::For(n) => {
            n.init.iter().for_each(|init| visit(init));
            visit(&n.condition);
            visit(&n.body);
            n.end.iter().for_each(|end| visit(end));
        }
        NodeContent::Foreach(n) => {
            visit(&n.collection);
            n.range_end.iter().for_each(|end| visit(end));
            visit(&n.body);
        }
        NodeContent::Compound(n) => n.nodes.iter().for_each(visit),
        NodeContent::TernaryOp(n) => {
            visit(&n.condition);
            visit(&n.true_expression);
            visit(&n.false_expression);
        }
        NodeContent::PackageCall(n) => visit(&n.next),
        NodeContent::FunctionCall(n) => {
            visit_callee(n, visit);
            n.parameters.iter().for_each(visit);
        }
        _ => common_children(&node.content, visit),
    }
}

/// Calls `visit` on the direct children of `node` whose code is emitted, in the order they run:
/// the expressions replaced by the analyzer and the code that never runs are left out.
pub fn live_children<'n>(node: &'n Node, visit: &mut dyn FnMut(&'n Node)) {
    let target = node.effective();
    match &target.content {
        NodeContent::IfElse(n) => match n.condition.known_truth() {
            Some(true) => visit(&n.if_body),
            Some(false) => n.else_body.iter().for_each(|body| visit(body)),
            None => {
                visit(&n.condition);
                visit(&n.if_body);
                n.else_body.iter().for_each(|body| visit(body));
            }
        },
        NodeContent::Switch(n) => {
            visit(&n.value);
            n.cases.iter().flat_map(|case| &case.values).for_each(&mut *visit);
            n.live_bodies().for_each(visit);
        }
        NodeContent::While(n) if n.never_runs() => {}
        NodeContent::For(n) if n.never_runs => n.init.iter().for_each(|init| visit(init)),
        NodeContent::Foreach(n) if n.is_known_empty() => {}
        NodeContent::Compound(n) => n.live_nodes().iter().for_each(visit),
        NodeContent::PackageCall(n) => {
            if let NodeContent::FunctionCall(call) = &n.next.content {
                call.parameters.iter().for_each(visit);
            }
        }
        NodeContent::FunctionCall(n) => {
            visit_callee(n, visit);
            let Some(args) = &n.compiled_args else {
                n.parameters.iter().for_each(visit);
                return;
            };
            for arg in args {
                match arg {
                    CompiledArg::Single(value) | CompiledArg::Default(value) | CompiledArg::Spread { list: value, .. } => {
                        visit(value)
                    }
                    CompiledArg::Variadic { items, .. } => items.iter().for_each(&mut *visit),
                }
            }
        }
        NodeContent::While(_) | NodeContent::For(_) | NodeContent::Foreach(_) | NodeContent::TernaryOp(_) => {
            written_children(target, visit);
        }
        content => common_children(content, visit),
    }
}

fn visit_callee<'n>(call: &'n NodeFunctionCall, visit: &mut dyn FnMut(&'n Node)) {
    call.callee.iter().for_each(|callee| visit(callee));
}

/// The children that are the same in the source and in the emitted code.
fn common_children<'n>(content: &'n NodeContent, visit: &mut dyn FnMut(&'n Node)) {
    match content {
        NodeContent::Return(n) => n.expression.iter().for_each(|value| visit(value)),
        NodeContent::Throw(n) => visit(&n.expression),
        NodeContent::TryCatch(n) => {
            visit(&n.try_body);
            n.catches.iter().for_each(|clause| visit(&clause.body));
            n.finally_body.iter().for_each(|body| visit(body));
        }
        NodeContent::UnaryOp(n) => visit(&n.operand),
        NodeContent::BinaryOp(n) => {
            visit(&n.left);
            let is_member = matches!(n.operator, TokenKind::Dot | TokenKind::QuestionDot);
            // The name of an attribute or of a property is not an expression.
            n.right
                .iter()
                .filter(|right| !is_member || matches!(right.content, NodeContent::FunctionCall(_)))
                .for_each(|right| visit(right));
        }
        NodeContent::Entrypoint(n) => visit(&n.body),
        NodeContent::GlobalScope(n) => visit(&n.contained),
        NodeContent::VarConstDecl(n) => n.expression.iter().for_each(|value| visit(value)),
        NodeContent::Parameter(n) => visit(&n.expression),
        NodeContent::FunctionDecl(n) => {
            // A constructor computes the default values of the attributes first.
            let layout = n.member.as_ref().and_then(|member| member.instance.as_ref());
            layout.iter().flat_map(|l| &l.fields).filter_map(|(_, value)| value.as_ref()).for_each(&mut *visit);
            visit(&n.body);
        }
        NodeContent::Lambda(n) => visit(&n.body),
        NodeContent::ListLiteral(n) => n.items.iter().for_each(visit),
        NodeContent::DictLiteral(n) => n.entries.iter().for_each(|(key, value)| {
            visit(key);
            visit(value);
        }),
        _ => {}
    }
}

/// Whether `test` is true for a node of the source of `node`, itself included.
pub fn contains(node: &Node, test: &mut dyn FnMut(&Node) -> bool) -> bool {
    if test(node) {
        return true;
    }
    let mut found = false;
    written_children(node, &mut |child| found = found || contains(child, test));
    found
}

/// The part of the source `node` covers, as the position of a statement can be the one of its
/// first word only.
pub fn span(node: &Node) -> Position {
    let mut result = node.position;
    written_children(node, &mut |child| {
        let child = span(child);
        if result == Position::empty() {
            result = child;
        } else if child != Position::empty() {
            result = Position::init(result.start.min(child.start), result.end.max(child.end));
        }
    });
    result
}

/// Whether two nodes are written the same way, wherever they are.
pub fn is_same(left: &Node, right: &Node) -> bool {
    if std::mem::discriminant(&left.content) != std::mem::discriminant(&right.content) {
        return false;
    }
    let text = |node: &Node| {
        let mut text = Vec::new();
        node.show(" ", &mut text).ok().map(|()| text)
    };
    text(left).is_some_and(|left| text(right) == Some(left))
}

/// Whether `node` is empty braces.
pub fn is_empty_block(node: &Node) -> bool {
    matches!(&node.content, NodeContent::Compound(compound) if compound.nodes.is_empty())
}

/// Whether evaluating `node` again gives the same value and does nothing else: constants,
/// variables, and what is read or computed from them.
pub fn is_repeatable(node: &Node) -> bool {
    let node = node.effective();
    match &node.content {
        NodeContent::Literal(_) | NodeContent::VarConstCall(_) => true,
        NodeContent::UnaryOp(op) => {
            !matches!(op.operator, TokenKind::PlusPlus | TokenKind::MinusMinus) && is_repeatable(&op.operand)
        }
        NodeContent::BinaryOp(op) => {
            !crate::core::analyzer::Analyzer::is_assignment_operator(op.operator)
                && is_repeatable(&op.left)
                && (op.field_index.is_some()
                    || match op.right.as_deref() {
                        Some(right) => is_repeatable(right),
                        None => false,
                    })
        }
        _ => false,
    }
}

/// Name of the variable that holds the place `node` (`name`, `name.x`, `name[i]`, `*name`), and
/// whether it is reached through a reference.
pub fn place_root(node: &Node) -> Option<(&str, bool)> {
    use apica_common::bytecodes::TypeBytecode;
    match &node.content {
        NodeContent::VarConstCall(call) => {
            Some((&call.name, node.info.associated_type.kind == TypeBytecode::Reference))
        }
        NodeContent::UnaryOp(op) if op.operator == TokenKind::Star => {
            place_root(&op.operand).map(|(name, _)| (name, true))
        }
        NodeContent::BinaryOp(op) if op.field_index.is_some() || op.operator == TokenKind::LeftBracket => {
            let is_reference = node.info.associated_type.kind == TypeBytecode::Reference;
            place_root(&op.left).map(|(name, through)| (name, through || is_reference))
        }
        _ => None,
    }
}

/// The place that `node` modifies itself (not through its children): the target of an
/// assignment, of `++` / `--`, or the receiver of a method that modifies it.
pub fn modified_place(node: &Node) -> Option<&Node> {
    match &node.content {
        NodeContent::UnaryOp(op) if matches!(op.operator, TokenKind::PlusPlus | TokenKind::MinusMinus) => {
            Some(&op.operand)
        }
        NodeContent::BinaryOp(op)
            if op.right.is_none()
                || crate::core::analyzer::Analyzer::is_assignment_operator(op.operator)
                || op.place_method().is_some() =>
        {
            Some(&op.left)
        }
        _ => None,
    }
}

/// The statements of a body that run when it is reached, without braces around them.
pub fn single_statement(body: &Node) -> Option<&Node> {
    match &body.content {
        NodeContent::Compound(compound) => match compound.live_nodes() {
            [single] => Some(single),
            _ => None,
        },
        _ if !flow::completes(body) => Some(body),
        _ => None,
    }
}

/// The node whose code is emitted for `node`: the one the analyzer replaced it with, if any.
pub fn effective_mut(node: &mut Node) -> &mut Node {
    match node.info.optimized_result {
        Some(ref mut replacement) => replacement,
        None => node,
    }
}

/// Calls `visit` on the direct children of the code emitted for `node` (see [`effective_mut`]),
/// the code that never runs included.
pub fn children_mut(node: &mut Node, visit: &mut dyn FnMut(&mut Node)) {
    match &mut effective_mut(node).content {
        NodeContent::IfElse(n) => {
            visit(&mut n.condition);
            visit(&mut n.if_body);
            n.else_body.iter_mut().for_each(|body| visit(body));
        }
        NodeContent::Switch(n) => {
            visit(&mut n.value);
            for case in &mut n.cases {
                case.values.iter_mut().for_each(&mut *visit);
                visit(&mut case.body);
            }
            n.default_body.iter_mut().for_each(|body| visit(body));
        }
        NodeContent::While(n) => {
            visit(&mut n.condition);
            visit(&mut n.body);
        }
        NodeContent::For(n) => {
            n.init.iter_mut().for_each(|init| visit(init));
            visit(&mut n.condition);
            visit(&mut n.body);
            n.end.iter_mut().for_each(|end| visit(end));
        }
        NodeContent::Foreach(n) => {
            visit(&mut n.collection);
            n.range_end.iter_mut().for_each(|end| visit(end));
            visit(&mut n.body);
        }
        NodeContent::Compound(n) => n.nodes.iter_mut().for_each(visit),
        NodeContent::TernaryOp(n) => {
            visit(&mut n.condition);
            visit(&mut n.true_expression);
            visit(&mut n.false_expression);
        }
        NodeContent::PackageCall(n) => visit(&mut n.next),
        NodeContent::FunctionCall(n) => {
            n.callee.iter_mut().for_each(|callee| visit(callee));
            match &mut n.compiled_args {
                Some(args) => {
                    for arg in args {
                        match arg {
                            CompiledArg::Single(value)
                            | CompiledArg::Default(value)
                            | CompiledArg::Spread { list: value, .. } => visit(value),
                            CompiledArg::Variadic { items, .. } => items.iter_mut().for_each(&mut *visit),
                        }
                    }
                }
                None => n.parameters.iter_mut().for_each(visit),
            }
        }
        NodeContent::Return(n) => n.expression.iter_mut().for_each(|value| visit(value)),
        NodeContent::Throw(n) => visit(&mut n.expression),
        NodeContent::TryCatch(n) => {
            visit(&mut n.try_body);
            n.catches.iter_mut().for_each(|clause| visit(&mut clause.body));
            n.finally_body.iter_mut().for_each(|body| visit(body));
        }
        NodeContent::UnaryOp(n) => visit(&mut n.operand),
        NodeContent::BinaryOp(n) => {
            visit(&mut n.left);
            let is_member = matches!(n.operator, TokenKind::Dot | TokenKind::QuestionDot);
            if let Some(right) = n.right.as_deref_mut()
                && (!is_member || matches!(right.content, NodeContent::FunctionCall(_)))
            {
                visit(right);
            }
        }
        NodeContent::Entrypoint(n) => visit(&mut n.body),
        NodeContent::GlobalScope(n) => visit(&mut n.contained),
        NodeContent::VarConstDecl(n) => n.expression.iter_mut().for_each(|value| visit(value)),
        NodeContent::Parameter(n) => visit(&mut n.expression),
        NodeContent::FunctionDecl(n) => {
            if let Some(layout) = n.member.as_mut().and_then(|member| member.instance.as_mut()) {
                layout.fields.iter_mut().filter_map(|(_, value)| value.as_mut()).for_each(&mut *visit);
            }
            visit(&mut n.body);
        }
        NodeContent::Lambda(n) => visit(&mut n.body),
        NodeContent::ListLiteral(n) => n.items.iter_mut().for_each(visit),
        NodeContent::DictLiteral(n) => n.entries.iter_mut().for_each(|(key, value)| {
            visit(key);
            visit(value);
        }),
        _ => {}
    }
}
