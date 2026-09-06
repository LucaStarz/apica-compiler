use crate::core::analyzer::analyzer::Analyzer;
use crate::core::context::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::constants::errors;
use crate::utils::position::Position;
use apica_common::bytecodes::apica::ApicaBytecode;
use crate::utils::info::analyze_info::AnalyzeInfo;
use crate::utils::modifiers::optimization::OptimizedResultModifier;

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

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, position: Position) -> AnalyzeInfo {
        if let Some(expression) = &mut self.expression {
            let mut expression_info = expression.analyze(analyzer, context, Position::copy(expression.position()));
            if expression_info.optimized_modifier().contains(OptimizedResultModifier::ALWAYS_NULL) {
                context.diagnostic_bag.add(Diagnostic::with_position(
                    DiagnosticKind::Error,
                    errors::ANL_ERROR_UNEXPECTED_RETURN.into(),
                    position,
                ))
            } else if let Some(optimized) = expression_info.take_optimized_result() {
                self.expression = Some(Box::new(optimized));
            }
        }

        AnalyzeInfo::new(OptimizedResultModifier::ALWAYS_NULL)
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