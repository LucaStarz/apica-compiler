//! Where the execution goes after a statement: whether it reaches the next one.
//!
//! Only valid on analyzed nodes, as the conditions known at compile time count.

use crate::nodes::control_flow::switch::NodeSwitch;
use crate::nodes::node::{Node, NodeContent};

/// What a statement can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Flow {
    /// The statement after it can run.
    completes: bool,
    /// It can leave the enclosing loop with `break`.
    breaks: bool,
    /// It has a syntax error: nothing is deduced from what is missing.
    is_broken: bool,
}

impl Flow {
    const NEXT: Self = Self { completes: true, breaks: false, is_broken: false };
    const STOP: Self = Self { completes: false, breaks: false, is_broken: false };
    const BROKEN: Self = Self { completes: false, breaks: false, is_broken: true };

    /// Both run, one after the other.
    fn then(self, next: Self) -> Self {
        Self { completes: self.completes && next.completes, ..self.or(next) }
    }

    /// Either of two branches runs.
    fn or(self, other: Self) -> Self {
        Self {
            completes: self.completes || other.completes,
            breaks: self.breaks || other.breaks,
            is_broken: self.is_broken || other.is_broken,
        }
    }
}

/// Whether the execution can go past `node`. `false` when it always ends with a `return`, a
/// `throw`, a `break` or a `continue`, or never ends.
pub fn completes(node: &Node) -> bool {
    flow(node).completes
}

/// Index of the first statement of `nodes` that never runs, because one before it does not
/// complete.
pub fn first_unreachable(nodes: &[Node]) -> Option<usize> {
    let last = nodes.iter().position(|node| !completes(node))?;
    (last + 1 < nodes.len() && !flow(&nodes[last]).is_broken).then_some(last + 1)
}

fn flow(node: &Node) -> Flow {
    match &node.content {
        NodeContent::Bad => Flow::BROKEN,
        NodeContent::Return(_) | NodeContent::Throw(_) | NodeContent::Continue => Flow::STOP,
        NodeContent::Break => Flow { breaks: true, ..Flow::STOP },
        NodeContent::Compound(compound) => {
            let mut result = Flow::NEXT;
            for child in &compound.nodes {
                result = result.then(flow(child));
                if !result.completes {
                    break;
                }
            }
            result
        }
        NodeContent::IfElse(if_else) => {
            let else_flow = || if_else.else_body.as_deref().map_or(Flow::NEXT, flow);
            match if_else.condition.known_truth() {
                Some(true) => flow(&if_else.if_body),
                Some(false) => else_flow(),
                None => flow(&if_else.if_body).or(else_flow()),
            }
        }
        NodeContent::Switch(switch) => switch_flow(switch),
        NodeContent::While(node) if node.tests_after => {
            let body = loop_flow(node.condition.known_truth() == Some(true), &node.body);
            let breaks = flow(&node.body).breaks;
            Flow { completes: breaks || body.completes && node.reaches_test(), ..body }
        }
        NodeContent::While(node) => loop_flow(node.condition.known_truth() == Some(true), &node.body),
        NodeContent::For(node) => loop_flow(node.condition.known_truth() == Some(true), &node.body),
        NodeContent::TryCatch(node) => {
            // The `try` can stop anywhere, so any `catch` can run.
            let body = node.catches.iter().fold(flow(&node.try_body), |all, clause| all.or(flow(&clause.body)));
            let finally = node.finally_body.as_deref().map_or(Flow::NEXT, flow);
            body.then(finally)
        }
        _ => Flow::NEXT,
    }
}

fn loop_flow(is_endless: bool, body: &Node) -> Flow {
    let body = flow(body);
    Flow { completes: !is_endless || body.breaks, breaks: false, is_broken: body.is_broken }
}

fn switch_flow(switch: &NodeSwitch) -> Flow {
    let mut result = Flow::STOP;
    for body in switch.live_bodies() {
        result = result.or(flow(body));
    }
    if switch.always_runs_a_branch() { result } else { result.or(Flow::NEXT) }
}
