use apica_common::bytecodes::specification::ApicaSpecificationBytecode;
use crate::core::emitter::Emitter;
use crate::core::id_gen::IdGenerator;
use crate::core::optimizer::Optimizer;
use crate::nodes::node::{Node, NodeTrait};
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;

pub struct NodeDataSpecifications {
    data_nodes: Vec<Node>,
}

impl NodeDataSpecifications {
    pub fn new(data_nodes: Vec<Node>) -> NodeDataSpecifications {
        NodeDataSpecifications { data_nodes }
    }

    pub fn data_nodes(&self) -> &Vec<Node> {
        &self.data_nodes
    }

    pub fn add_data_node(&mut self, data: Node) {
        self.data_nodes.push(data);
    }
}

impl NodeTrait for NodeDataSpecifications {
    fn show(&self, indent: &mut String, end: char) {
        print!("{}NodeDataSpecifications<>{}", indent, end);
        indent.push_str("  ");
        for node in self.data_nodes.iter() {
            node.show(indent, end);
        }

        indent.pop();
        indent.pop();
    }

    fn emit(&self, emitter: &mut Emitter, _position: &Position) {
        for data in self.data_nodes.iter() {
            data.emit(emitter, data.position());
        }

        emitter.write_spec_bytecode(ApicaSpecificationBytecode::EndOfSpecification);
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