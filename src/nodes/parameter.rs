use crate::core::analyzer::analyzer::Analyzer;
use crate::core::context::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::constants::errors;
use crate::utils::info::analyze_info::AnalyzeInfo;
use crate::utils::modifiers::optimization::OptimizedResultModifier;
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

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, position: Position) -> AnalyzeInfo {
        let mut expression_info = self.expression.analyze(analyzer, context, Position::copy(self.expression.position()));
        if expression_info.optimized_modifier().contains(OptimizedResultModifier::ALWAYS_NULL) {
            context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::ANL_ERROR_UNEXPECTED_PARAMETER.into(),
                position,
            ));
        } else if let Some(optimized) = expression_info.take_optimized_result() {
            self.expression = Box::new(optimized);
        }
        
        AnalyzeInfo::with_type(OptimizedResultModifier::NONE, *expression_info.associated_type())
    }

    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, _position: &Position) {
        self.expression.emit(emitter, context, self.expression.position());
    }
}