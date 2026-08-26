use crate::core::emitter::{Emitter, EmitterModifier};
use crate::core::id_gen::{IdGenerator, IdGeneratorModifier};
use crate::core::optimizer::Optimizer;
use crate::nodes::node::{Node, NodeTrait};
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
        emitter.add_modifier(EmitterModifier::UNPACK_COMPOUND);
        self.contained.emit(emitter, self.contained.position());
        emitter.remove_modifier(EmitterModifier::UNPACK_COMPOUND);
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
        } else if optimized.modifier.contains(OptimizedResultModifier::USELESS) {
            return OptimizedResult::new(
                OptimizedResultModifier::USELESS,
                None
            );
        } else if optimized.modifier.contains(OptimizedResultModifier::OPTIMIZED) {
            self.contained = Box::new(optimized.optimized.unwrap());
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