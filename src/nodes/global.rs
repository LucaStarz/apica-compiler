use crate::core::analyzer::analyzer::Analyzer;
use crate::core::context::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeContent, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::position::Position;
use crate::utils::constants::{errors, warnings};
use crate::utils::info::analyze_info::AnalyzeInfo;
use crate::utils::modifiers::analyze::AnalyzerModifier;
use crate::utils::modifiers::optimization::OptimizedResultModifier;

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

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, position: Position) -> AnalyzeInfo {
        analyzer.analyzer_modifier().insert(AnalyzerModifier::GLOBAL);
        let mut contained_info = self.contained.analyze(analyzer, context, Position::copy(self.contained.position()));
        analyzer.analyzer_modifier().remove(AnalyzerModifier::GLOBAL);
        
        if contained_info.optimized_modifier().contains(OptimizedResultModifier::LITERAL) {
            context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                warnings::ANL_WRN_USELESS_GLOBAL.into(),
                position,
            ));
            return contained_info;
        } else if contained_info.optimized_modifier().contains(OptimizedResultModifier::ALWAYS_NULL) && !matches!(self.contained.content(), NodeContent::VarConstDecl(_)) {
            context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::ANL_ERROR_UNEXPECTED_GLOBAL_EXPRESSION.into(),
                position,
            ));
        } else if let Some(optimized) = contained_info.take_optimized_result() {
            if matches!(optimized.content(), NodeContent::NoOp(_)) {
                return AnalyzeInfo::with_data(
                    OptimizedResultModifier::NONE,
                    optimized,
                    *contained_info.associated_type(),
                );
            } else {
                self.contained = Box::new(optimized);
            }
        }
        
        AnalyzeInfo::new(OptimizedResultModifier::NONE)
    }

    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, _position: &Position) {
        self.contained.emit(emitter, context, self.contained.position());
    }
}