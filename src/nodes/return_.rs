use crate::core::analyzer::analyzer::Analyzer;
use crate::core::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
use crate::core::optimizer::Optimizer;
use crate::nodes::node::{Node, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::constants::errors;
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;
use apica_common::bytecodes::apica::ApicaBytecode;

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

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, _position: Position) {
        if let Some(expression) = &mut self.expression {
            expression.analyze(analyzer, context, Position::copy(expression.position()));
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

    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, _position: &Position) {
        if let Some(expression) = &self.expression {
            emitter.write_bytecode(context, ApicaBytecode::FilledReturn);
            expression.emit(emitter, context, expression.position());
        } else {
            emitter.write_bytecode(context, ApicaBytecode::BlankReturn);
        }
    }
}