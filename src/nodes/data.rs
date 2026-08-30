use apica_common::bytecodes::specification::ApicaSpecificationBytecode;
use crate::core::analyzer::analyzer::Analyzer;
use crate::core::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
use crate::core::optimizer::Optimizer;
use crate::nodes::node::NodeTrait;
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;

pub enum NodeDataContent {
    Bool(bool),
    String(String),
    U32(u32),
    U64(u64),
}

impl NodeDataContent {
    pub fn show(&self) {
        match self { 
            NodeDataContent::Bool(c) => print!("{}", c),
            NodeDataContent::String(s) => print!("{}", s),
            NodeDataContent::U32(u) => print!("{}", u),
            NodeDataContent::U64(u) => print!("{}", u),
        }
    }
}

pub struct NodeData {
    value: NodeDataContent,
    bytecode: ApicaSpecificationBytecode,
}

impl NodeData {
    pub fn new(value: NodeDataContent, bytecode: ApicaSpecificationBytecode) -> NodeData {
        NodeData { value, bytecode }
    }

    pub fn bytecode(&self) -> &ApicaSpecificationBytecode {
        &self.bytecode
    }
}

impl NodeTrait for NodeData {
    fn show(&self, indent: &mut String, end: char) {
        print!("{}NodeData<code: {:?}, value: ", indent, self.bytecode);
        self.value.show();
        print!(">{}", end);
    }

    fn analyze(&mut self, analyzer: &mut Analyzer, _context: &mut CompilerContext, _position: Position) {
        match self.bytecode { 
            ApicaSpecificationBytecode::Title => analyzer.spec_check().detect_title(),
            ApicaSpecificationBytecode::Id => analyzer.spec_check().detect_id(),
            ApicaSpecificationBytecode::Version => analyzer.spec_check().detect_version(),
            
            _ => {},
        }
    }

    fn optimize(&mut self, _optimizer: &mut Optimizer, _position: Position) -> OptimizedResult {
        OptimizedResult::new(
            OptimizedResultModifier::NONE,
            None
        )
    }

    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, _position: &Position) {
        emitter.write_spec_bytecode(context, self.bytecode);
        match &self.value {
            NodeDataContent::Bool(val) => emitter.write_u8(context, if *val { 1 } else { 0 }),
            NodeDataContent::String(val) => emitter.write_string(context, &val),
            NodeDataContent::U32(val) => emitter.write_u32(context, *val),
            NodeDataContent::U64(val) => emitter.write_u64(context, *val),
        }
    }
}