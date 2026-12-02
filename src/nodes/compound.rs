use std::io::Write;
use apica_common::utils::InternalError;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::utils::indent::calculate_indent;
use crate::utils::position::Position;

#[derive(Debug, Clone, Default)]
pub struct NodeCompound {
    pub nodes: Vec<Node>,
}

impl NodeCompound {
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
        for node in &self.nodes {
            emitter.emit_statement(node)?;
        }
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
            child.analyze(analyzer)?;
            if !matches!(child.effective().content, NodeContent::NoOp) {
                has_effective = true;
            }
        }
        analyzer.pop_scope();

        if !has_effective && self.nodes.is_empty() {
            info.optimized_result = Some(Node::boxed(NodeContent::NoOp, pos));
        }
        Ok(())
    }
}