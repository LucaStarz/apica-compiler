use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeInfo};
use crate::utils::indent::calculate_indent;

#[derive(Debug, Clone)]
pub struct NodeFor {
    pub init: Option<Box<Node>>,
    pub condition: Box<Node>,
    pub end: Option<Box<Node>>,
    pub body: Box<Node>,
}

impl NodeFor {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodeFor").map_err(|_| InternalError::WriteFailed)?;
        let mut indent_buf = [0u8; 512];
        let child_indent = calculate_indent(indent, &mut indent_buf);
        if let Some(init_n) = &self.init {
            init_n.show(child_indent, io)?;
        }
        self.condition.show(child_indent, io)?;
        if let Some(end_n) = &self.end {
            end_n.show(child_indent, io)?;
        }
        self.body.show(child_indent, io)
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        emitter.write_enter_scope()?;
        if let Some(init_stmt) = &self.init {
            emitter.emit_statement(init_stmt)?;
        }

        let loop_start = emitter.current_offset();
        emitter.push_loop_with_deferred_continue();

        self.condition.emit(emitter)?;
        emitter.write_op(ApicaBytecode::JumpIfFalse)?;
        let exit_patch = emitter.emit_jump_placeholder()?;

        emitter.emit_statement(&self.body)?;
        emitter.set_loop_continue_target()?;
        if let Some(end_stmt) = &self.end {
            emitter.emit_statement(end_stmt)?;
        }

        emitter.emit_loop_back(loop_start)?;
        emitter.patch_jump(exit_patch)?;
        emitter.pop_loop()?;
        emitter.write_exit_scope()
    }

    pub fn analyze(
        &mut self,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        analyzer.push_scope();
        if let Some(init_stmt) = &mut self.init {
            init_stmt.analyze(analyzer)?;
        }
        self.condition.analyze(analyzer)?;
        if let Some(end_stmt) = &mut self.end {
            end_stmt.analyze(analyzer)?;
        }
        self.body.analyze(analyzer)?;
        analyzer.pop_scope();

        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Null, true);
        Ok(())
    }
}