use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use apica_common::values::Value;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::nodes::literals::literal::NodeLiteral;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::utils::optimized::OptimizedResultModifier;
use crate::utils::position::Position;
use crate::utils::type_spec::TypeSpec;

#[derive(Debug, Clone)]
pub struct NodeTypeof {
    pub target_type: TypeSpec,
}

impl NodeTypeof {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        write!(io, "{indent}NodeTypeof<type: ").map_err(|_| InternalError::WriteFailed)?;
        self.target_type.format(io)?;
        writeln!(io, ">").map_err(|_| InternalError::WriteFailed)
    }

    pub fn analyze(
        &mut self,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        if let Some(resolved) = analyzer.resolve_type(&self.target_type) {
            let mut lit = Node::create(
                NodeContent::Literal(NodeLiteral {
                    value: Value::Type(Box::new(resolved)),
                }),
                pos,
            );
            lit.info.associated_type = Analyzer::make_simple_type(TypeBytecode::Type, false);
            lit.info.optimized_modifier = OptimizedResultModifier::LITERAL;
            info.optimized_result = Some(Box::new(lit));
        } else {
            analyzer.report_error(
                pos,
                format!(
                    "Invalid or unknown type {} in typeof{}",
                    self.target_type.repr(),
                    analyzer.type_hint(&self.target_type)
                ),
            );
        }
        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Type, false);
        Ok(())
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        // A resolved type is folded into a literal by the analyzer.
        emitter.write_op(ApicaBytecode::LoadNull)
    }
}