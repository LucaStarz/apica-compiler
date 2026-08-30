use crate::core::analyzer::analyzer::Analyzer;
use crate::core::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
use crate::core::optimizer::Optimizer;
use crate::nodes::node::{Node, NodeContent, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;
use crate::utils::constants::{errors, warnings};
use crate::utils::modifiers::id::IdCheckerModifier;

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

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, _position: Position) {
        analyzer.id_check().add_modifier(IdCheckerModifier::GLOBAL);
        self.contained.analyze(analyzer, context, Position::copy(self.contained.position()));
        analyzer.id_check().remove_modifier(IdCheckerModifier::GLOBAL);
    }

    fn optimize(&mut self, optimizer: &mut Optimizer, position: Position) -> OptimizedResult {
        let optimized = self.contained.optimize(optimizer, Position::copy(self.contained.position()));
        if optimized.modifier.intersects(OptimizedResultModifier::LITERAL) {
            optimizer.diagnostic_bag().add(Diagnostic::with_position(
                DiagnosticKind::Warning,
                warnings::OPM_WRN_USELESS_GLOBAL.into(),
                position,
            ));
            return optimized;
        } else if optimized.modifier.contains(OptimizedResultModifier::ALWAYS_NULL) && !matches!(self.contained.content(), NodeContent::VarConstDecl(_)) {
            optimizer.diagnostic_bag().add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::OPM_ERROR_UNEXPECTED_GLOBAL_EXPRESSION.into(),
                position,
            ));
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
            OptimizedResultModifier::NONE,
            None
        )
    }

    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, _position: &Position) {
        self.contained.emit(emitter, context, self.contained.position());
    }
}