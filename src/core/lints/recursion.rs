//! Functions that call themselves whatever happens: they never end.

use std::ops::ControlFlow;
use crate::nodes::declarations::func_decl::NodeFunctionDeclaration;
use crate::nodes::node::{Node, NodeContent};
use crate::core::walk::live_children;
use crate::utils::token::TokenKind;

/// What the code can do before the function calls itself.
#[derive(Debug, Clone, Copy, Default)]
struct Escapes {
    /// Reach the next statement.
    next: bool,
    /// Leave the function: `return`, or an error.
    exits: bool,
    /// Leave the enclosing loop.
    breaks: bool,
    /// The function calls itself on one of the paths.
    recurses: bool,
}

impl Escapes {
    const NEXT: Self = Self { next: true, exits: false, breaks: false, recurses: false };

    fn or(self, other: Self) -> Self {
        Self {
            next: self.next || other.next,
            exits: self.exits || other.exits,
            breaks: self.breaks || other.breaks,
            recurses: self.recurses || other.recurses,
        }
    }

    /// `other` runs after `self`, if it is reached.
    fn then(self, other: impl FnOnce() -> Self) -> Self {
        if !self.next {
            return self;
        }
        let other = other();
        Self { next: other.next, ..self.or(other) }
    }
}

/// Whether every path of `decl`, which is analyzed, calls it again.
pub fn never_ends(decl: &NodeFunctionDeclaration) -> bool {
    let escapes = statement(&decl.body, decl.func_index);
    escapes.recurses && !escapes.next && !escapes.exits
}

fn statement(node: &Node, function: u16) -> Escapes {
    let optional = |node: Option<&Node>| node.map_or(Escapes::NEXT, |node| statement(node, function));
    match &node.content {
        NodeContent::Return(n) => {
            let value = n.expression.as_deref().map_or(Escapes::NEXT, |value| expression(value, function));
            value.then(|| Escapes { exits: true, ..Escapes::default() })
        }
        NodeContent::Break => Escapes { breaks: true, ..Escapes::default() },
        NodeContent::Continue => Escapes::default(),
        NodeContent::Compound(n) => {
            let result = n.live_nodes().iter().try_fold(Escapes::NEXT, |before, child| {
                let after = before.then(|| statement(child, function));
                if after.next { ControlFlow::Continue(after) } else { ControlFlow::Break(after) }
            });
            match result {
                ControlFlow::Continue(escapes) | ControlFlow::Break(escapes) => escapes,
            }
        }
        NodeContent::IfElse(n) => match n.condition.known_truth() {
            Some(true) => statement(&n.if_body, function),
            Some(false) => optional(n.else_body.as_deref()),
            None => expression(&n.condition, function)
                .then(|| statement(&n.if_body, function).or(optional(n.else_body.as_deref()))),
        },
        NodeContent::Switch(n) => expression(&n.value, function).then(|| {
            let start = if n.always_runs_a_branch() { Escapes::default() } else { Escapes::NEXT };
            n.live_bodies().fold(start, |all, body| all.or(statement(body, function)))
        }),
        NodeContent::While(n) if n.tests_after => {
            let is_endless = n.condition.known_truth() == Some(true);
            let body = statement(&n.body, function);
            let mut all = body.then(|| expression(&n.condition, function));
            // A `continue` reaches the condition, whatever comes before it.
            if n.reaches_test() && !body.next {
                all = all.or(expression(&n.condition, function));
            }
            Escapes { next: all.next && !is_endless || body.breaks, breaks: false, ..all }
        }
        NodeContent::While(n) => repeated(&n.condition, &n.body, function),
        NodeContent::For(n) => {
            optional(n.init.as_deref()).then(|| if n.never_runs { Escapes::NEXT } else { repeated(&n.condition, &n.body, function) })
        }
        NodeContent::Foreach(n) => expression(&n.collection, function).then(|| {
            let body = statement(&n.body, function);
            Escapes { next: true, breaks: false, ..body }
        }),
        // Errors are caught there, among them the one of an endless recursion.
        NodeContent::TryCatch(_) | NodeContent::Throw(_) | NodeContent::Bad => {
            Escapes { next: true, exits: true, ..Escapes::default() }
        }
        NodeContent::VarConstDecl(n) => {
            n.expression.as_deref().map_or(Escapes::NEXT, |value| expression(value, function))
        }
        NodeContent::GlobalScope(n) => statement(&n.contained, function),
        _ => expression(node, function),
    }
}

fn repeated(condition: &Node, body: &Node, function: u16) -> Escapes {
    let is_endless = condition.known_truth() == Some(true);
    let first = if is_endless { Escapes::NEXT } else { expression(condition, function) };
    first.then(|| {
        let body = statement(body, function);
        Escapes { next: !is_endless || body.breaks, breaks: false, ..body }
    })
}

/// `next` is whether the value can be computed without calling `function`, `exits` whether
/// something else can stop it: an error, or a function that can throw one.
fn expression(node: &Node, function: u16) -> Escapes {
    let target = node.effective();
    let may_fail = Escapes { next: true, exits: true, ..Escapes::default() };
    let mut result = Escapes::NEXT;
    match &target.content {
        NodeContent::Lambda(_) => return result,
        NodeContent::TernaryOp(n) => {
            return expression(&n.condition, function)
                .then(|| expression(&n.true_expression, function).or(expression(&n.false_expression, function)));
        }
        NodeContent::BinaryOp(n)
            if matches!(
                n.operator,
                TokenKind::AmpersandAmpersand | TokenKind::PipePipe | TokenKind::QuestionQuestion
            ) =>
        {
            return expression(&n.left, function).then(|| {
                n.right.as_deref().map_or(Escapes::NEXT, |right| expression(right, function)).or(Escapes::NEXT)
            });
        }
        _ => {}
    }
    live_children(target, &mut |child| result = result.then(|| expression(child, function)));
    result.then(|| match &target.content {
        NodeContent::FunctionCall(call) if call.func_index == Some(function) && call.callee.is_none() => {
            Escapes { recurses: true, ..Escapes::default() }
        }
        // A function, or the builtin `error`.
        NodeContent::FunctionCall(_) => may_fail,
        NodeContent::BinaryOp(op) => {
            let is_null = op.left.effective().info.associated_type.is_nullable;
            let can_fail = match op.operator {
                TokenKind::Dot => is_null || op.place_method().is_some(),
                TokenKind::LeftBracket | TokenKind::As => true,
                TokenKind::Slash | TokenKind::Percent | TokenKind::SlashEquals | TokenKind::PercentEquals => {
                    op.right.as_deref().is_none_or(|right| right.known_truth() != Some(true))
                }
                _ => false,
            };
            if can_fail { may_fail } else { Escapes::NEXT }
        }
        _ => Escapes::NEXT,
    })
}
