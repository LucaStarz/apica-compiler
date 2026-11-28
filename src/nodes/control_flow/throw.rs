use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeInfo};
use crate::utils::indent::calculate_indent;

#[derive(Debug, Clone)]
pub struct NodeThrow {
    pub expression: Box<Node>,
}

impl NodeThrow {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodeThrow").map_err(|_| InternalError::WriteFailed)?;
        let mut indent_buf = [0u8; 512];
        self.expression
            .show(calculate_indent(indent, &mut indent_buf), io)
    }

    pub fn analyze(
        &mut self,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        self.expression.analyze(analyzer)?;
        let thrown = &self.expression.effective().info;
        if thrown.is_void {
            analyzer.report_error(self.expression.position, "Cannot throw a void expression");
        } else if thrown.associated_type.kind != TypeBytecode::Error {
            analyzer.report_error(
                self.expression.position,
                format!(
                    "`throw` expects an <error>, got {}. Create one with `error(name, details)`",
                    apica_common::operations::repr_type(&thrown.associated_type)
                ),
            );
        }
        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Null, true);
        Ok(())
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        self.expression.emit(emitter)?;
        emitter.write_op(ApicaBytecode::Throw)
    }
}