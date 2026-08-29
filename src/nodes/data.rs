use apica_common::bytecodes::specification::ApicaSpecificationBytecode;
use crate::core::emitter::Emitter;
use crate::core::id_gen::IdGenerator;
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

    fn emit(&self, emitter: &mut Emitter, _position: &Position) {
        emitter.write_spec_bytecode(self.bytecode);
        match &self.value {
            NodeDataContent::Bool(val) => emitter.write_u8(if *val { 1 } else { 0 }),
            NodeDataContent::String(val) => emitter.write_string(&val),
            NodeDataContent::U32(val) => emitter.write_u32(*val),
            NodeDataContent::U64(val) => emitter.write_u64(*val),
        }
    }

    fn set_id(&mut self, _id_gen: &mut IdGenerator, _position: Position) {

    }

    fn optimize(&mut self, _optimizer: &mut Optimizer, _position: Position) -> OptimizedResult {
        OptimizedResult::new(
            OptimizedResultModifier::NONE,
            None
        )
    }
}