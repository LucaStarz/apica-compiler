use apica_common::bytecodes::apica::ApicaBytecode;
use crate::core::emitter::Emitter;
use crate::core::id_gen::IdGenerator;
use crate::core::optimizer::Optimizer;
use crate::nodes::compound::NodeCompound;
use crate::nodes::node::{Node, NodeContent, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;
use crate::utils::{errors, warnings};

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

    fn emit(&self, emitter: &mut Emitter, _position: &Position) {
        emitter.write_bytecode(ApicaBytecode::QuestionOperation);

        self.condition.emit(emitter, self.condition.position());
        self.true_expression.emit(emitter, self.true_expression.position());
        self.false_expression.emit(emitter, self.false_expression.position());
    }

    fn set_id(&mut self, id_gen: &mut IdGenerator, _position: Position) {
        self.condition.set_id(id_gen, Position::copy(self.condition.position()));
        self.true_expression.set_id(id_gen, Position::copy(self.true_expression.position()));
        self.false_expression.set_id(id_gen, Position::copy(self.false_expression.position()));
    }

    fn optimize(&mut self, optimizer: &mut Optimizer, _position: Position) -> OptimizedResult {
        let mut useless_condition = TernaryUseless::NotUseless;
        let optimized_condition = self.condition.optimize(optimizer, Position::copy(self.condition.position()));

        if optimized_condition.modifier.contains(OptimizedResultModifier::ALWAYS_NULL) {
            optimizer.diagnostic_bag().add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::OPM_ERROR_UNEXPECTED_TERNARY_CONDITION.into(),
                Position::copy(self.condition.position()),
            ));
        } else if optimized_condition.modifier.contains(OptimizedResultModifier::LITERAL) {
            optimizer.diagnostic_bag().add(Diagnostic::with_position(
                DiagnosticKind::Warning,
                warnings::OPM_WRN_USELESS_TERNARY.into(),
                Position::copy(self.condition.position()),
            ));

            useless_condition = if optimized_condition.literal_boolean_value() { TernaryUseless::OnlyTrueExpressionUseful } else { TernaryUseless::OnlyFalseExpressionUseful };
        } else if optimized_condition.modifier.contains(OptimizedResultModifier::OPTIMIZED) {
            self.condition = Box::new(optimized_condition.optimized.unwrap());
        }

        let optimized_true_expression = self.true_expression.optimize(optimizer, Position::copy(self.true_expression.position()));
        if optimized_true_expression.modifier.contains(OptimizedResultModifier::ALWAYS_NULL) {
            optimizer.diagnostic_bag().add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::OPM_ERROR_UNEXPECTED_TERNARY_TRUE.into(),
                Position::copy(self.true_expression.position()),
            ));
        } else if optimized_true_expression.modifier.contains(OptimizedResultModifier::OPTIMIZED) {
            self.true_expression = Box::new(optimized_true_expression.optimized.unwrap());
        }

        let optimized_false_expression = self.false_expression.optimize(optimizer, Position::copy(self.false_expression.position()));
        if optimized_false_expression.modifier.contains(OptimizedResultModifier::ALWAYS_NULL) {
            optimizer.diagnostic_bag().add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::OPM_ERROR_UNEXPECTED_TERNARY_FALSE.into(),
                Position::copy(self.false_expression.position()),
            ));
        } else if optimized_false_expression.modifier.contains(OptimizedResultModifier::OPTIMIZED) {
            self.false_expression = Box::new(optimized_false_expression.optimized.unwrap());
        }

        match useless_condition {
            TernaryUseless::OnlyTrueExpressionUseful => {
                let optimized = std::mem::replace(
                    &mut self.true_expression,
                    Box::new(Node::new(NodeContent::Compound(NodeCompound::new(vec![])), Position::new()))
                );

                OptimizedResult::new(
                    OptimizedResultModifier::OPTIMIZED,
                    Some(*optimized),
                )
            },

            TernaryUseless::OnlyFalseExpressionUseful => {
                let optimized = std::mem::replace(
                    &mut self.false_expression,
                    Box::new(Node::new(NodeContent::Compound(NodeCompound::new(vec![])), Position::new()))
                );

                OptimizedResult::new(
                    OptimizedResultModifier::OPTIMIZED,
                    Some(*optimized),
                )
            },

            TernaryUseless::NotUseless => OptimizedResult::new(OptimizedResultModifier::NONE, None),
        }
    }
}