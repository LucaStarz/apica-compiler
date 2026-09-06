use crate::core::analyzer::analyzer::Analyzer;
use crate::core::context::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
use crate::nodes::compound::NodeCompound;
use crate::nodes::node::{Node, NodeContent, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::position::Position;
use crate::utils::constants::{errors, warnings};
use apica_common::bytecodes::apica::ApicaBytecode;
use crate::utils::info::analyze_info::AnalyzeInfo;
use crate::utils::modifiers::optimization::OptimizedResultModifier;

enum TernaryUseless {
    NotUseless,
    OnlyTrueExpressionUseful,
    OnlyFalseExpressionUseful,
}

pub struct NodeTernaryOperation {
    condition: Box<Node>,
    true_expression: Box<Node>,
    false_expression: Box<Node>,
}

impl NodeTernaryOperation {
    pub fn new(condition: Box<Node>, true_expression: Box<Node>, false_expression: Box<Node>) -> NodeTernaryOperation {
        NodeTernaryOperation { condition, true_expression, false_expression }
    }
}

impl NodeTrait for NodeTernaryOperation {
    fn show(&self, indent: &mut String, end: char) {
        print!("{}NodeTernaryOperation<>{}", indent, end);
        indent.push_str("  ");
        
        self.condition.show(indent, end);
        self.true_expression.show(indent, end);
        self.false_expression.show(indent, end);
        
        indent.pop();
        indent.pop();
    }

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, position: Position) -> AnalyzeInfo {
        let mut useless_state = TernaryUseless::NotUseless;
        
        let mut condition_info = self.condition.analyze(analyzer, context, Position::copy(self.condition.position()));
        if condition_info.optimized_modifier().contains(OptimizedResultModifier::ALWAYS_NULL) {
            context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::ANL_ERROR_UNEXPECTED_TERNARY_CONDITION.into(),
                Position::copy(self.condition.position()),
            ));
        } else if let Some(optimized) = condition_info.take_optimized_result() {
            if condition_info.optimized_modifier().contains(OptimizedResultModifier::LITERAL) {
                useless_state = if AnalyzeInfo::check_is_true(&optimized) {
                    TernaryUseless::OnlyTrueExpressionUseful
                } else {
                    TernaryUseless::OnlyFalseExpressionUseful
                };
                
                context.diagnostic_bag.add(Diagnostic::with_position(
                    DiagnosticKind::Warning,
                    warnings::ANL_WRN_USELESS_TERNARY.into(),
                    position,
                ));
            } else {
                self.condition = Box::new(optimized);
            }
        }
        
        let mut true_expression_info = self.true_expression.analyze(analyzer, context, Position::copy(self.true_expression.position()));
        if true_expression_info.optimized_modifier().contains(OptimizedResultModifier::ALWAYS_NULL) {
            context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::ANL_ERROR_UNEXPECTED_TERNARY_TRUE.into(),
                Position::copy(self.true_expression.position()),
            ));
        } else if let Some(optimized) = true_expression_info.take_optimized_result() {
            self.true_expression = Box::new(optimized);
        }
        
        let mut false_expression_info = self.false_expression.analyze(analyzer, context, Position::copy(self.false_expression.position()));
        if false_expression_info.optimized_modifier().contains(OptimizedResultModifier::ALWAYS_NULL) {
            context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::ANL_ERROR_UNEXPECTED_TERNARY_FALSE.into(),
                Position::copy(self.false_expression.position()),
            ));
        } else if let Some(optimized) = false_expression_info.take_optimized_result() {
            self.false_expression = Box::new(optimized);
        }
        
        match useless_state {
            TernaryUseless::OnlyTrueExpressionUseful => {
                let optimized = std::mem::replace(
                    &mut self.true_expression,
                    Box::new(Node::new(NodeContent::Compound(NodeCompound::new(vec![])), Position::new()))
                );

                AnalyzeInfo::with_data(
                    OptimizedResultModifier::NONE,
                    *optimized,
                    true_expression_info.associated_type().clone()
                )
            },

            TernaryUseless::OnlyFalseExpressionUseful => {
                let optimized = std::mem::replace(
                    &mut self.false_expression,
                    Box::new(Node::new(NodeContent::Compound(NodeCompound::new(vec![])), Position::new()))
                );

                AnalyzeInfo::with_data(
                    OptimizedResultModifier::NONE,
                    *optimized,
                    false_expression_info.associated_type().clone()
                )
            },

            TernaryUseless::NotUseless => if *true_expression_info.associated_type() == *false_expression_info.associated_type() {
                AnalyzeInfo::with_type(OptimizedResultModifier::NONE, true_expression_info.associated_type().clone())
            } else {
                AnalyzeInfo::new(OptimizedResultModifier::NONE)
            },
        }
    }
    
    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, _position: &Position) {
        emitter.write_bytecode(context, ApicaBytecode::QuestionOperation);

        self.condition.emit(emitter, context, self.condition.position());
        self.true_expression.emit(emitter, context, self.true_expression.position());
        self.false_expression.emit(emitter, context, self.false_expression.position());
    }
}