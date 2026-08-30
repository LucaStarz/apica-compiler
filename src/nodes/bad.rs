use crate::core::analyzer::analyzer::Analyzer;
use crate::core::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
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

    fn analyze(&mut self, _analyzer: &mut Analyzer, _context: &mut CompilerContext, _position: Position) {
        
    }

    fn optimize(&mut self, _optimizer: &mut Optimizer, _position: Position) -> OptimizedResult {
        OptimizedResult::new(
            OptimizedResultModifier::NONE,
            None
        )
    }

    fn emit(&self, _emitter: &mut Emitter, _context: &mut CompilerContext, _position: &Position) {
        
    }
}