use std::io::Write;
use apica_common::bytecodes::ApicaBytecode;
use apica_common::utils::InternalError;
use apica_common::values::Value;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::nodes::literals::literal::NodeLiteral;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::utils::indent::calculate_indent;

#[derive(Debug, Clone)]
pub struct NodeTernaryOperation {
    pub condition: Box<Node>,
    pub true_expression: Box<Node>,
    pub false_expression: Box<Node>,
}

impl NodeTernaryOperation {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodeTernaryOperation").map_err(|_| InternalError::WriteFailed)?;
        let mut indent_buf = [0u8; 512];
        let child_indent = calculate_indent(indent, &mut indent_buf);
        self.condition.show(child_indent, io)?;
        self.true_expression.show(child_indent, io)?;
        self.false_expression.show(child_indent, io)
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        self.condition.emit(emitter)?;
        emitter.write_op(ApicaBytecode::JumpIfFalse)?;
        let else_patch = emitter.emit_jump_placeholder()?;

        self.true_expression.emit(emitter)?;
        emitter.write_op(ApicaBytecode::Jump)?;
        let end_patch = emitter.emit_jump_placeholder()?;

        emitter.patch_jump(else_patch)?;
        self.false_expression.emit(emitter)?;
        emitter.patch_jump(end_patch)
    }

    pub fn analyze(
        &mut self,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        self.condition.analyze(analyzer)?;
        self.true_expression.analyze(analyzer)?;
        self.false_expression.analyze(analyzer)?;

        let eff_cond = self.condition.effective();
        if let NodeContent::Literal(NodeLiteral {
                                        value: Value::Boolean(Some(b)),
                                    }) = &eff_cond.content
        {
            let chosen = if *b {
                self.true_expression.effective().clone()
            } else {
                self.false_expression.effective().clone()
            };
            info.associated_type = chosen.info.associated_type.clone();
            info.optimized_result = Some(Box::new(chosen));
            return Ok(());
        }

        info.associated_type = self.true_expression.effective().info.associated_type.clone();
        Ok(())
    }
}