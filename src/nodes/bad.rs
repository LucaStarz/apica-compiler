use crate::core::emitter::Emitter;
use crate::core::id_gen::IdGenerator;
use crate::core::optimizer::Optimizer;
use crate::nodes::node::NodeTrait;
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;

pub struct NodeBad {

}

impl NodeBad {
    pub fn new() -> NodeBad {
        NodeBad {}
    }
}

impl NodeTrait for NodeBad {
    fn show(&self, indent: &mut String, end: char) {
        print!("{}NodeBad<>{}", indent, end);
    }

    fn emit(&self, _emitter: &mut Emitter, _position: &Position) {
        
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