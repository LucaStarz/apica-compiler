use std::io::Write;
use apica_common::bytecodes::ApicaBytecode;
use apica_common::utils::InternalError;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::core::walk::span;
use crate::nodes::node::{Node, NodeInfo};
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
        let else_patches = emitter.emit_jumps(&self.condition, false)?;

        self.true_expression.emit(emitter)?;
        emitter.write_op(ApicaBytecode::Jump)?;
        let end_patch = emitter.emit_jump_placeholder()?;

        emitter.patch_jumps(else_patches)?;
        self.false_expression.emit(emitter)?;
        emitter.patch_jump(end_patch)
    }

    pub fn analyze(
        &mut self,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        analyzer.analyze_condition(&mut self.condition)?;
        let truth = self.condition.known_truth();
        analyzer.analyze_branch(truth == Some(false), |analyzer| self.true_expression.analyze(analyzer))?;
        analyzer.analyze_branch(truth == Some(true), |analyzer| self.false_expression.analyze(analyzer))?;

        if let Some(truth) = truth {
            let (chosen, message) = if truth {
                (&self.true_expression, "This condition is always true: the second value is never used and is not compiled")
            } else {
                (&self.false_expression, "This condition is always false: the first value is never used and is not compiled")
            };
            analyzer.report_warning(self.condition.position, message);
            let unused = if truth { &self.false_expression } else { &self.true_expression };
            analyzer.mark_unused_code(span(unused));
            let chosen = chosen.effective().clone();
            info.associated_type = chosen.info.associated_type.clone();
            info.optimized_result = Some(Box::new(chosen));
            return Ok(());
        }

        info.associated_type = self.true_expression.effective().info.associated_type.clone();
        Ok(())
    }
}