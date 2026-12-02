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
pub struct NodeWhile {
    pub condition: Box<Node>,
    pub body: Box<Node>,
}

impl NodeWhile {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodeWhile").map_err(|_| InternalError::WriteFailed)?;
        let mut indent_buf = [0u8; 512];
        let child_indent = calculate_indent(indent, &mut indent_buf);
        self.condition.show(child_indent, io)?;
        self.body.show(child_indent, io)
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        let loop_start = emitter.current_offset();
        emitter.push_loop(loop_start);

        self.condition.emit(emitter)?;
        emitter.write_op(ApicaBytecode::JumpIfFalse)?;
        let exit_patch = emitter.emit_jump_placeholder()?;

        emitter.emit_statement(&self.body)?;
        emitter.emit_loop_back(loop_start)?;

        emitter.patch_jump(exit_patch)?;
        emitter.pop_loop()
    }

    pub fn analyze(
        &mut self,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        self.condition.analyze(analyzer)?;
        self.body.analyze(analyzer)?;

        let eff_cond = self.condition.effective();
        if let NodeContent::Literal(NodeLiteral {
                                        value: Value::Boolean(Some(false)),
                                    }) = &eff_cond.content
        {
            info.optimized_result = Some(Node::boxed(NodeContent::NoOp, pos));
        }
        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Null, true);
        Ok(())
    }
}