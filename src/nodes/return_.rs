use apica_common::bytecodes::apica::ApicaBytecode;
use crate::core::emitter::Emitter;
use crate::core::id_gen::IdGenerator;
use crate::core::optimizer::Optimizer;
use crate::nodes::node::{Node, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::errors;
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;

pub struct NodeReturn {
    expression: Option<Box<Node>>,
}

impl NodeReturn {
    pub fn new(expression: Option<Box<Node>>) -> NodeReturn {
        NodeReturn { expression }
    }
}

impl NodeTrait for NodeReturn {
    fn show(&self, indent: &mut String, end: char) {
        print!("{}NodeReturn<>{}", indent, end);
        if let Some(expression) = &self.expression {
            indent.push_str("  ");
            expression.show(indent, end);

            indent.pop();
            indent.pop();
        }
    }

    fn emit(&self, emitter: &mut Emitter, _position: &Position) {
        if let Some(expression) = &self.expression {
            emitter.write_u64(ApicaBytecode::FilledReturn as u64);
            expression.emit(emitter, expression.position());
        } else {
            emitter.write_u64(ApicaBytecode::BlankReturn as u64);
        }
    }

    fn set_id(&mut self, id_gen: &mut IdGenerator, _position: Position) {
        if let Some(expression) = &mut self.expression {
            expression.set_id(id_gen, Position::copy(expression.position()));
        }
    }

    fn optimize(&mut self, optimizer: &mut Optimizer, _position: Position) -> OptimizedResult {
        if let Some(expression) = &mut self.expression {
            let optimized = expression.optimize(optimizer, Position::copy(expression.position()));
            if optimized.modifier.contains(OptimizedResultModifier::ALWAYS_NULL) {
                optimizer.diagnostic_bag().add(Diagnostic::with_position(
                    DiagnosticKind::Error,
                    errors::OPM_ERROR_UNEXPECTED_RETURN.into(),
                    Position::copy(expression.position()),
                ));
            } else if optimized.modifier.contains(OptimizedResultModifier::OPTIMIZED) {
                *expression = Box::new(optimized.optimized.unwrap());
            }
        }

        OptimizedResult::new(
            OptimizedResultModifier::ALWAYS_NULL,
            None
        )
    }
}