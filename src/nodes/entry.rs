use apica_common::bytecodes::apica::ApicaBytecode;
use apica_common::bytecodes::entrypoint::ApicaEntrypointBytecode;
use crate::core::emitter::Emitter;
use crate::core::id_gen::IdGenerator;
use crate::core::optimizer::{Optimizer, OptimizerModifier};
use crate::nodes::node::{Node, NodeTrait};
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;

pub struct NodeEntrypoint {
    body: Box<Node>,
    bytecode: ApicaEntrypointBytecode,
}

impl NodeEntrypoint {
    pub fn new(body: Box<Node>, bytecode: ApicaEntrypointBytecode) -> NodeEntrypoint {
        NodeEntrypoint { body, bytecode }
    }

    pub fn bytecode(&self) -> &ApicaEntrypointBytecode {
        &self.bytecode
    }

    pub fn mut_body(&mut self) -> &mut Node {
        &mut self.body
    }
}

impl NodeTrait for NodeEntrypoint {
    fn show(&self, indent: &mut String, end: char) {
        print!("{}NodeEntrypoint<entry: {:?}>{}", indent, self.bytecode, end);
        indent.push_str("  ");
        self.body.show(indent, end);
        
        indent.pop();
        indent.pop();
    }

    fn emit(&self, emitter: &mut Emitter, _position: &Position) {
        emitter.write_bytecode(ApicaBytecode::Entrypoint);
        emitter.write_entrypoint_bytecode(self.bytecode);

        self.body.emit(emitter, self.body.position());
    }

    fn set_id(&mut self, id_gen: &mut IdGenerator, _position: Position) {
        self.body.set_id(id_gen, Position::copy(self.body.position()));
    }

    fn optimize(&mut self, optimizer: &mut Optimizer, _position: Position) -> OptimizedResult {
        optimizer.add_modifier(OptimizerModifier::IGNORE_COMPOUND);
        let optimized_body = self.body.optimize(optimizer, Position::copy(self.body.position()));
        if optimized_body.modifier.contains(OptimizedResultModifier::OPTIMIZED) {
            self.body = Box::new(optimized_body.optimized.unwrap());
        }

        OptimizedResult::new(
            OptimizedResultModifier::NONE,
            None
        )
    }
}