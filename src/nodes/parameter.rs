use crate::core::emitter::Emitter;
use crate::core::id_gen::IdGenerator;
use crate::core::optimizer::Optimizer;
use crate::nodes::node::{Node, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::errors;
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;

pub struct NodeParameter {
    expression: Box<Node>,
    name: Option<String>,
}

impl NodeParameter {
    pub fn new(expression: Box<Node>, name: Option<String>) -> NodeParameter {
        NodeParameter { expression, name }
    }
}

impl NodeTrait for NodeParameter {
    fn show(&self, indent: &mut String, end: char) {
        let name = if let Some(name) = &self.name { name.as_str() } else { "?" };
        print!("{}NodeParameter<name: {}>{}", indent, name, end);
        indent.push_str("  ");
        
        self.expression.show(indent, end);
        indent.pop();
        indent.pop();
    }

    fn emit(&self, emitter: &mut Emitter, _position: &Position) {
        self.expression.emit(emitter, self.expression.position());
    }

    fn set_id(&mut self, id_gen: &mut IdGenerator, _position: Position) {
        self.expression.set_id(id_gen, Position::copy(self.expression.position()));
    }

    fn optimize(&mut self, optimizer: &mut Optimizer, _position: Position) -> OptimizedResult {
        let optimized = self.expression.optimize(optimizer, Position::copy(self.expression.position()));
        if optimized.modifier.contains(OptimizedResultModifier::ALWAYS_NULL) {
            optimizer.diagnostic_bag().add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::OPM_ERROR_UNEXPECTED_PARAMETER.into(),
                Position::copy(self.expression.position()),
            ))
        } else if optimized.modifier.contains(OptimizedResultModifier::OPTIMIZED) {
            self.expression = Box::new(optimized.optimized.unwrap());
        }

        OptimizedResult::new(
            OptimizedResultModifier::NONE,
            None
        )
    }
}