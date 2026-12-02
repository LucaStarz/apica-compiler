use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use apica_common::values::Value;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::nodes::literals::literal::NodeLiteral;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::utils::indent::calculate_indent;
use crate::utils::position::Position;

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
        self.condition.emit(emitter)?;
        emitter.write_op(ApicaBytecode::JumpIfFalse)?;
        let else_patch = emitter.emit_jump_placeholder()?;

        emitter.emit_statement(&self.if_body)?;
        if let Some(eb) = &self.else_body {
            emitter.write_op(ApicaBytecode::Jump)?;
            let end_patch = emitter.emit_jump_placeholder()?;
            emitter.patch_jump(else_patch)?;
            emitter.emit_statement(eb)?;
            emitter.patch_jump(end_patch)?;
        } else {
            emitter.patch_jump(else_patch)?;
        }
        Ok(())
    }

    pub fn analyze(
        &mut self,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        self.condition.analyze(analyzer)?;
        self.if_body.analyze(analyzer)?;
        if let Some(eb) = &mut self.else_body {
            eb.analyze(analyzer)?;
        }

        let eff_cond = self.condition.effective();
        if let NodeContent::Literal(NodeLiteral {
                                        value: Value::Boolean(Some(b)),
                                    }) = &eff_cond.content
        {
            if *b {
                info.optimized_result = Some(Box::new(self.if_body.effective().clone()));
            } else if let Some(eb) = &self.else_body {
                info.optimized_result = Some(Box::new(eb.effective().clone()));
            } else {
                info.optimized_result = Some(Node::boxed(NodeContent::NoOp, pos));
            }
        }
        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Null, true);
        Ok(())
    }
}