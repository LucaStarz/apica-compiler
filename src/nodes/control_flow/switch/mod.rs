mod checks;
mod emission;

use std::io::Write;
use apica_common::operations::equals;
use std::cmp::Ordering;
use crate::utils::token::TokenKind;
use apica_common::results::Element;
use apica_common::utils::{InternalError, boolean_state};
use crate::nodes::node::{Node, NodeContent};
use crate::utils::indent::calculate_indent;
use checks::compare_ordered;

/// `case a, b:` and the statements it runs.
#[derive(Debug, Clone)]
pub struct SwitchCase {
    pub values: Vec<Node>,
    pub body: Box<Node>,
}

/// `switch (value) { case a, b: …  default: … }`. Exactly one branch runs, the first one
/// with an equal value, else `default`: a branch never falls through to the next one.
#[derive(Debug, Clone)]
pub struct NodeSwitch {
    pub value: Box<Node>,
    pub cases: Vec<SwitchCase>,
    pub default_body: Option<Box<Node>>,
    /// Set by the analyzer: without a `default`, the cases handle every member of the
    /// enumeration.
    pub is_exhaustive: bool,
}

/// A case that can run.
struct LiveCase<'n> {
    /// Index in [`NodeSwitch::cases`].
    index: usize,
    /// The values to compare with the one of the `switch`.
    tested: Vec<&'n Node>,
    /// Whether the case runs even when none of them is equal.
    always: bool,
}

/// The bounds of a range `case start..end:`, if `value` is one.
pub fn case_range(value: &Node) -> Option<(&Node, &Node)> {
    match &value.content {
        NodeContent::BinaryOp(op) if op.operator == TokenKind::DotDot => Some((&op.left, op.right.as_deref()?)),
        _ => None,
    }
}

impl NodeSwitch {
    /// Bodies of every branch, `default` included.
    pub fn bodies_mut(&mut self) -> impl Iterator<Item = &mut Node> {
        self.cases
            .iter_mut()
            .map(|case| &mut *case.body)
            .chain(self.default_body.as_deref_mut())
    }

    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodeSwitch").map_err(|_| InternalError::WriteFailed)?;
        let mut indent_buf = [0u8; 512];
        let child_indent = calculate_indent(indent, &mut indent_buf);
        let mut branch_buf = [0u8; 512];
        let branch_indent = calculate_indent(child_indent, &mut branch_buf);

        self.value.show(child_indent, io)?;
        for case in &self.cases {
            writeln!(io, "{child_indent}SwitchCase<values: {}>", case.values.len())
                .map_err(|_| InternalError::WriteFailed)?;
            for value in &case.values {
                value.show(branch_indent, io)?;
            }
            case.body.show(branch_indent, io)?;
        }
        if let Some(body) = &self.default_body {
            writeln!(io, "{child_indent}SwitchDefault").map_err(|_| InternalError::WriteFailed)?;
            body.show(branch_indent, io)?;
        }
        Ok(())
    }

    /// The cases that can run, in order. A value known to differ from the one of the `switch`
    /// is left out, and nothing is tested after a case that always matches.
    fn live_cases(&self) -> Vec<LiveCase<'_>> {
        let mut live = Vec::with_capacity(self.cases.len());
        for (index, case) in self.cases.iter().enumerate() {
            let mut tested = Vec::with_capacity(case.values.len());
            let mut always = false;
            for value in &case.values {
                match self.known_match(value) {
                    Some(false) => {}
                    Some(true) => {
                        always = true;
                        break;
                    }
                    None => tested.push(value),
                }
            }
            if always || !tested.is_empty() {
                live.push(LiveCase { index, tested, always });
            }
            if always {
                break;
            }
        }
        // The previous cases handle everything else: nothing is left to compare.
        if self.is_exhaustive
            && let Some(last) = live.last_mut()
            && last.tested.iter().all(|value| matches!(value.effective().content, NodeContent::Literal(_)))
        {
            last.tested.clear();
            last.always = true;
        }
        live
    }

    /// Bodies of the branches that can run, `default` included.
    pub fn live_bodies(&self) -> impl Iterator<Item = &Node> {
        let live = self.live_cases();
        let is_default_dead = live.last().is_some_and(|case| case.always);
        live.into_iter()
            .map(|case| &*self.cases[case.index].body)
            .chain(self.default_body.as_deref().filter(move |_| !is_default_dead))
    }

    /// Whether one of the branches runs, whatever the value.
    pub fn always_runs_a_branch(&self) -> bool {
        self.is_exhaustive || self.default_body.is_some() || self.live_cases().last().is_some_and(|case| case.always)
    }

    /// Whether a case value equals the one of the `switch`, when both are known.
    fn known_match(&self, case: &Node) -> Option<bool> {
        if let Some((start, end)) = case_range(case) {
            let (NodeContent::Literal(value), NodeContent::Literal(start), NodeContent::Literal(end)) =
                (&self.value.effective().content, &start.effective().content, &end.effective().content)
            else {
                return None;
            };
            let from = compare_ordered(&value.value, &start.value)?;
            let to = compare_ordered(&value.value, &end.value)?;
            return Some(from != Ordering::Less && to == Ordering::Less);
        }
        let (NodeContent::Literal(value), NodeContent::Literal(case)) =
            (&self.value.effective().content, &case.effective().content)
        else {
            return None;
        };
        let result = equals(&Element::init(value.value.clone()), &Element::init(case.value.clone())).ok()?;
        Some(boolean_state(&result.value))
    }
}
