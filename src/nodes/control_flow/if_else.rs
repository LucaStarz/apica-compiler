use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::core::flow;
use crate::core::lints::branches;
use crate::core::walk::span;
use crate::nodes::node::{Node, NodeInfo};
use crate::utils::indent::calculate_indent;

#[derive(Debug, Clone)]
pub struct NodeIfElse {
    pub condition: Box<Node>,
    pub if_body: Box<Node>,
    pub else_body: Option<Box<Node>>,
}

impl NodeIfElse {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodeIfElse").map_err(|_| InternalError::WriteFailed)?;
        let mut indent_buf = [0u8; 512];
        let child_indent = calculate_indent(indent, &mut indent_buf);
        self.condition.show(child_indent, io)?;
        self.if_body.show(child_indent, io)?;
        if let Some(eb) = &self.else_body {
            eb.show(child_indent, io)?;
        }
        Ok(())
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        if let Some(truth) = self.condition.known_truth() {
            let (live, dead) = if truth {
                (Some(&self.if_body), self.else_body.as_ref())
            } else {
                (self.else_body.as_ref(), Some(&self.if_body))
            };
            if let Some(body) = dead {
                emitter.skip_dead_code(body);
            }
            return live.map_or(Ok(()), |body| emitter.emit_statement(body));
        }

        let else_patches = emitter.emit_jumps(&self.condition, false)?;

        emitter.emit_statement(&self.if_body)?;
        if let Some(eb) = &self.else_body {
            let end_patch = if flow::completes(&self.if_body) {
                emitter.write_op(ApicaBytecode::Jump)?;
                Some(emitter.emit_jump_placeholder()?)
            } else {
                None
            };
            emitter.patch_jumps(else_patches)?;
            emitter.emit_statement(eb)?;
            if let Some(patch) = end_patch {
                emitter.patch_jump(patch)?;
            }
        } else {
            emitter.patch_jumps(else_patches)?;
        }
        Ok(())
    }

    pub fn analyze(
        &mut self,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        analyzer.analyze_condition(&mut self.condition)?;
        let truth = self.condition.known_truth();
        analyzer.analyze_branch(truth == Some(false), |analyzer| analyzer.analyze_statement(&mut self.if_body))?;
        if let Some(eb) = &mut self.else_body {
            analyzer.analyze_branch(truth == Some(true), |analyzer| analyzer.analyze_statement(eb))?;
        }

        branches::check_if(self, analyzer);
        let dead = match truth {
            Some(true) => self.else_body.as_deref(),
            Some(false) => Some(&*self.if_body),
            None => None,
        };
        if let Some(code) = dead.map(span) {
            analyzer.mark_unused_code(code);
        }
        match truth {
            Some(false) => analyzer.report_warning(
                self.condition.position,
                "This condition is always false: the `if` branch never runs and is not compiled",
            ),
            Some(true) if self.else_body.is_some() => analyzer.report_warning(
                self.condition.position,
                "This condition is always true: the `else` branch never runs and is not compiled",
            ),
            _ => {}
        }
        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Null, true);
        Ok(())
    }
}