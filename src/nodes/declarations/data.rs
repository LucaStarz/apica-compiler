use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, SpecificationBytecode};
use apica_common::utils::InternalError;
use crate::core::emitter::Emitter;

#[derive(Debug, Clone)]
pub enum NodeDataContent {
    String(String),
    Bool(bool),
    UnsignedInteger(u64),
}

#[derive(Debug, Clone)]
pub struct NodeData {
    pub content: NodeDataContent,
    pub specification: SpecificationBytecode,
}

impl NodeData {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        write!(io, "{indent}NodeData<spec: {:?}, value: ", self.specification)
            .map_err(|_| InternalError::WriteFailed)?;
        match &self.content {
            NodeDataContent::String(s) => {
                writeln!(io, "{s}>").map_err(|_| InternalError::WriteFailed)
            }
            NodeDataContent::Bool(b) => {
                writeln!(io, "{b}>").map_err(|_| InternalError::WriteFailed)
            }
            NodeDataContent::UnsignedInteger(u) => {
                writeln!(io, "{u}>").map_err(|_| InternalError::WriteFailed)
            }
        }
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        emitter.write_op(ApicaBytecode::Specification)?;
        emitter.write_u16(self.specification as u16)?;
        match &self.content {
            NodeDataContent::String(s) => emitter.write_string(s),
            NodeDataContent::Bool(b) => emitter.write_bool(*b),
            NodeDataContent::UnsignedInteger(u) => emitter.write_u64(*u),
        }
    }
}