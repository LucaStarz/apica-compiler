use std::io::Write;
use apica_common::bytecodes::TypeBytecode;
use apica_common::operations::repr_type;
use apica_common::utils::InternalError;
use apica_common::values::TypeValue;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeInfo};
use crate::utils::indent::calculate_indent;

#[derive(Debug, Clone)]
pub struct NodeParameter {
    pub expression: Box<Node>,
    pub name: Option<String>,
    /// `f(...values)`: the list stands for its elements.
    pub spread: bool,
}

impl NodeParameter {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        if self.spread {
            writeln!(io, "{indent}NodeParameter<spread>").map_err(|_| InternalError::WriteFailed)?;
        } else if let Some(n) = &self.name {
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

    /// The type of the elements a spread argument gives, its errors reported.
    pub fn element_type(&self, analyzer: &mut Analyzer) -> TypeValue {
        let list = &self.expression.effective().info.associated_type;
        match (list.kind, list.contained.first()) {
            (TypeBytecode::List, Some(element)) => {
                if list.is_nullable {
                    analyzer.report_error(
                        self.expression.position,
                        format!("`...` needs a list that cannot be null, not {}", repr_type(list)),
                    );
                }
                element.clone()
            }
            (TypeBytecode::Any, _) => TypeValue::new(TypeBytecode::Any, true),
            _ => {
                analyzer.report_error(
                    self.expression.position,
                    format!("`...` spreads a list, not a value of type {}", repr_type(list)),
                );
                TypeValue::new(TypeBytecode::Any, true)
            }
        }
    }
}