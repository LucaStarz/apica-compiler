use crate::core::analyzer::analyzer::Analyzer;
use crate::core::context::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeContent, NodeTrait};
use crate::nodes::specials::no_op::NodeNoOperation;
use crate::utils::constants::{errors, warnings};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::position::Position;
use apica_common::bytecodes::apica::ApicaBytecode;
use apica_common::bytecodes::types::ApicaTypeBytecode;
use crate::utils::info::analyze_info::AnalyzeInfo;
use crate::utils::modifiers::analyze::AnalyzerModifier;
use crate::utils::modifiers::optimization::OptimizedResultModifier;

pub struct NodeWhile {
    condition: Box<Node>,
    body: Box<Node>,
}

impl NodeWhile {
    pub fn new(condition: Box<Node>, body: Box<Node>) -> NodeWhile {
        NodeWhile { condition, body }
    }
}

impl NodeTrait for NodeWhile {
    fn show(&self, indent: &mut String, end: char) {
        print!("{}NodeWhile<>{}", indent, end);
        indent.push_str("  ");

        self.condition.show(indent, end);
        self.body.show(indent, end);
        indent.pop();
        indent.pop();
    }

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, position: Position) -> AnalyzeInfo {
        let mut is_useless = false;

        let mut condition_info = self.condition.analyze(analyzer, context, Position::copy(self.condition.position()));
        if condition_info.optimized_modifier().contains(OptimizedResultModifier::ALWAYS_NULL) {
            context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::ANL_ERROR_UNEXPECTED_WHILE_CONDITION.into(),
                Position::copy(self.condition.position()),
            ));
        } else if let Some(optimized) = condition_info.take_optimized_result() {
            if AnalyzeInfo::check_is_true(&optimized) {
                is_useless = true;
                context.diagnostic_bag.add(Diagnostic::with_position(
                    DiagnosticKind::Warning,
                    warnings::ANL_WRN_USELESS_WHILE.into(),
                    Position::copy(self.condition.position()),
                ));
            } else {
                self.condition = Box::new(optimized);
            }
        }

        analyzer.analyzer_modifier().insert(AnalyzerModifier::IGNORE_COMPOUND);
        let mut body_info = self.body.analyze(analyzer, context, Position::copy(self.body.position()));
        analyzer.analyzer_modifier().remove(AnalyzerModifier::IGNORE_COMPOUND);
        
        if let Some(optimized) = body_info.take_optimized_result() {
            self.body = Box::new(optimized);
        }
        
        if is_useless {
            AnalyzeInfo::with_data(
                OptimizedResultModifier::ALWAYS_NULL,
                Node::new(NodeContent::NoOp(NodeNoOperation::new()), position),
                ApicaTypeBytecode::Any,
            )
        } else {
            AnalyzeInfo::new(OptimizedResultModifier::ALWAYS_NULL)
        }
    }

    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, _position: &Position) {
        emitter.write_bytecode(context, ApicaBytecode::While);
        self.condition.emit(emitter, context, self.condition.position());
        self.body.emit(emitter, context, self.body.position());
    }
}