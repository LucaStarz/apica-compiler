use apica_common::bytecodes::apica::ApicaBytecode;
use crate::core::emitter::Emitter;
use crate::core::id_gen::IdGenerator;
use crate::core::optimizer::Optimizer;
use crate::nodes::node::NodeTrait;
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;

pub struct NodeContinue {
    
}

impl NodeContinue {
    pub fn new() -> NodeContinue {
        NodeContinue {}
    }
}

impl NodeTrait for NodeContinue {
    fn show(&self, indent: &mut String, end: char) {
        print!("{}NodeContinue<>{}", indent, end);
    }

    fn emit(&self, emitter: &mut Emitter, _position: &Position) {
        emitter.write_u64(ApicaBytecode::Continue as u64);
    }

    fn set_id(&mut self, _id_gen: &mut IdGenerator, _position: Position) {

    }

    fn optimize(&mut self, _optimizer: &mut Optimizer, _position: Position) -> OptimizedResult {
        OptimizedResult::new(
            OptimizedResultModifier::ALWAYS_NULL,
            None
        )
    }
}