use crate::core::analyzer::analyzer::Analyzer;
use crate::core::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
use crate::core::optimizer::Optimizer;
use crate::nodes::node::{Node, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::constants::errors;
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

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, _position: Position) {
        self.expression.analyze(analyzer, context, Position::copy(self.expression.position()));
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

    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, _position: &Position) {
        self.expression.emit(emitter, context, self.expression.position());
    }
}