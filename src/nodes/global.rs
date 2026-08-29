use crate::core::emitter::Emitter;
use crate::core::id_gen::{IdGenerator, IdGeneratorModifier};
use crate::core::optimizer::Optimizer;
use crate::nodes::node::{Node, NodeContent, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;
use crate::utils::warnings;

pub struct NodeGlobalScope {
    contained: Box<Node>,
}

impl NodeGlobalScope {
    pub fn new(contained: Box<Node>) -> NodeGlobalScope {
        NodeGlobalScope { contained }
    }
}

impl NodeTrait for NodeGlobalScope {
    fn show(&self, indent: &mut String, end: char) {
        print!("{}NodeGlobalScope<>{}", indent, end);
        indent.push_str("  ");

        self.contained.show(indent, end);
        indent.pop();
        indent.pop();
    }

    fn emit(&self, emitter: &mut Emitter, _position: &Position) {
        self.contained.emit(emitter, self.contained.position());
    }

    fn set_id(&mut self, id_gen: &mut IdGenerator, _position: Position) {
        id_gen.add_modifier(IdGeneratorModifier::GLOBAL);
        self.contained.set_id(id_gen, Position::copy(self.contained.position()));
        id_gen.remove_modifier(IdGeneratorModifier::GLOBAL);
    }

    fn optimize(&mut self, optimizer: &mut Optimizer, position: Position) -> OptimizedResult {
        let optimized = self.contained.optimize(optimizer, Position::copy(self.contained.position()));
        if optimized.modifier.contains(OptimizedResultModifier::LITERAL) {
            optimizer.diagnostic_bag().add(Diagnostic::with_position(
                DiagnosticKind::Warning,
                warnings::OPM_WRN_USELESS_GLOBAL.into(),
                position,
            ));
            return optimized;
        } else if optimized.modifier.contains(OptimizedResultModifier::OPTIMIZED) {
            let contained_node = optimized.optimized.unwrap();
            if matches!(contained_node.content(), NodeContent::NoOp(_)) {
                return OptimizedResult::new(
                    OptimizedResultModifier::OPTIMIZED,
                    Some(contained_node)
                );
            } else {
                self.contained = Box::new(contained_node);
            }
        }

        OptimizedResult::new(
            if optimized.modifier.contains(OptimizedResultModifier::ALWAYS_NULL) {
                OptimizedResultModifier::ALWAYS_NULL
            } else {
                OptimizedResultModifier::NONE
            },
            None
        )
    }
}