use std::io::Write;
use apica_common::utils::InternalError;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::core::flow;
use crate::core::walk::span;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::utils::indent::calculate_indent;
use crate::utils::position::Position;

#[derive(Debug, Clone, Default)]
pub struct NodeCompound {
    pub nodes: Vec<Node>,
    /// Set by the analyzer: index of the first statement that never runs, after a jump.
    pub unreachable_from: Option<usize>,
}

impl From<Vec<Node>> for NodeCompound {
    fn from(nodes: Vec<Node>) -> Self {
        Self { nodes, unreachable_from: None }
    }
}

impl NodeCompound {
    /// The statements that can run.
    pub fn live_nodes(&self) -> &[Node] {
        &self.nodes[..self.unreachable_from.unwrap_or(self.nodes.len())]
    }

    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        if indent.is_empty() {
            writeln!(io, "ROOT").map_err(|_| InternalError::WriteFailed)?;
        } else {
            writeln!(io, "{indent}NodeCompound").map_err(|_| InternalError::WriteFailed)?;
        }
        let mut indent_buf = [0u8; 512];
        let child_indent = calculate_indent(indent, &mut indent_buf);
        for node in &self.nodes {
            node.show(child_indent, io)?;
        }
        Ok(())
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        let inner = !emitter.is_global_scope;
        if inner {
            emitter.write_enter_scope()?;
        }
        for node in self.live_nodes() {
            emitter.emit_statement(node)?;
        }
        self.nodes[self.live_nodes().len()..].iter().for_each(|node| emitter.skip_dead_code(node));
        if inner {
            emitter.write_exit_scope()?;
        }
        Ok(())
    }

    pub fn analyze(
        &mut self,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        analyzer.push_scope();
        let mut has_effective = false;
        for child in &mut self.nodes {
            analyzer.analyze_statement(child)?;
            if !matches!(child.effective().content, NodeContent::NoOp) {
                has_effective = true;
            }
        }
        analyzer.pop_scope();

        self.unreachable_from = flow::first_unreachable(&self.nodes);
        if let Some(dead) = self.unreachable_from.and_then(|from| self.nodes.get(from)) {
            analyzer.report_warning(dead.position, "This code never runs and is not compiled");
            let dead = self.nodes[self.live_nodes().len()..].iter().map(span);
            if let Some(code) = dead.reduce(|all, next| Position::init(all.start, next.end.max(all.end))) {
                analyzer.mark_unused_code(code);
            }
        }

        if !has_effective && self.nodes.is_empty() {
            info.optimized_result = Some(Node::boxed(NodeContent::NoOp, pos));
        }
        Ok(())
    }
}