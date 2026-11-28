use std::io::Write;
use apica_common::utils::InternalError;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeInfo};
use crate::utils::indent::calculate_indent;

#[derive(Debug, Clone)]
pub struct NodeParameter {
    pub expression: Box<Node>,
    pub name: Option<String>,
}

impl NodeParameter {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        if let Some(n) = &self.name {
            writeln!(io, "{indent}NodeParameter<name: {n}>")
                .map_err(|_| InternalError::WriteFailed)?;
        } else {
            writeln!(io, "{indent}NodeParameter<name: ?>")
                .map_err(|_| InternalError::WriteFailed)?;
        }
        let mut indent_buf = [0u8; 512];
        self.expression
            .show(calculate_indent(indent, &mut indent_buf), io)
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        self.expression.emit(emitter)
    }

    pub fn analyze(
        &mut self,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        self.expression.analyze(analyzer)?;
        info.associated_type = self.expression.effective().info.associated_type.clone();
        Ok(())
    }
}