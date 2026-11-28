use std::io::Write;
use apica_common::utils::InternalError;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeInfo};
use crate::utils::indent::calculate_indent;

#[derive(Debug, Clone)]
pub struct NodeGlobalScope {
    pub contained: Box<Node>,
}

impl NodeGlobalScope {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodeGlobalScope").map_err(|_| InternalError::WriteFailed)?;
        let mut indent_buf = [0u8; 512];
        self.contained
            .show(calculate_indent(indent, &mut indent_buf), io)
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        let prev_global = emitter.is_global_scope;
        emitter.is_global_scope = true;
        self.contained.emit(emitter)?;
        emitter.is_global_scope = prev_global;
        Ok(())
    }

    pub fn analyze(
        &mut self,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        let prev = analyzer.current_scope;
        analyzer.current_scope = analyzer.global_scope;
        self.contained.analyze(analyzer)?;
        analyzer.current_scope = prev;
        info.associated_type = self.contained.info.associated_type.clone();
        Ok(())
    }
}