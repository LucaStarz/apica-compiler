use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::nodes::literals::literal::NodeLiteral;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::utils::optimized::OptimizedResultModifier;
use crate::utils::position::Position;

#[derive(Debug, Clone)]
pub struct NodeVarConstCall {
    pub name: String,
}

impl NodeVarConstCall {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodeVarConstCall<name: {}>", self.name)
            .map_err(|_| InternalError::WriteFailed)
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        let entry = emitter.get_variable(&self.name);
        emitter.write_op(if entry.is_global {
            ApicaBytecode::LoadGlobal
        } else {
            ApicaBytecode::LoadVar
        })?;
        emitter.write_u16(entry.slot)
    }

    pub fn analyze(
        &mut self,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        let Some(sym) = analyzer.lookup_symbol(&self.name).cloned() else {
            analyzer.report_error(pos, format!("Undefined identifier `{}`", self.name));
            info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
            return Ok(());
        };

        analyzer.mark_symbol_used(&self.name);
        analyzer.add_reference(pos, sym.position, false);
        info.associated_type = sym.var_type.clone();
        if sym.is_const {
            if let Some(cv) = sym.const_value {
                let mut lit_node =
                    Node::create(NodeContent::Literal(NodeLiteral { value: cv }), pos);
                lit_node.info.associated_type = sym.var_type;
                lit_node.info.optimized_modifier = OptimizedResultModifier::LITERAL;
                info.optimized_result = Some(Box::new(lit_node));
            }
        }
        Ok(())
    }
}