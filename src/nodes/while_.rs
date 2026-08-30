use crate::core::analyzer::analyzer::Analyzer;
use crate::core::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
use crate::core::optimizer::{Optimizer, OptimizerModifier};
use crate::nodes::no_op::NodeNoOperation;
use crate::nodes::node::{Node, NodeContent, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;
use crate::utils::constants::{errors, warnings};
use apica_common::bytecodes::apica::ApicaBytecode;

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

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, _position: Position) {
        self.condition.analyze(analyzer, context, Position::copy(self.condition.position()));
        self.body.analyze(analyzer, context, Position::copy(self.body.position()));
    }

    fn optimize(&mut self, optimizer: &mut Optimizer, position: Position) -> OptimizedResult {
        let mut is_useless = false;

        let optimized_condition = self.condition.optimize(optimizer, Position::copy(self.condition.position()));
        if optimized_condition.modifier.contains(OptimizedResultModifier::ALWAYS_NULL) {
            optimizer.diagnostic_bag().add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::OPM_ERROR_UNEXPECTED_WHILE_CONDITION.into(),
                Position::copy(self.condition.position()),
            ));
        } else if optimized_condition.modifier.contains(OptimizedResultModifier::LITERAL) {
            if optimized_condition.literal_boolean_value() {
                is_useless = true;
                optimizer.diagnostic_bag().add(Diagnostic::with_position(
                    DiagnosticKind::Warning,
                    warnings::OPM_WRN_USELESS_WHILE.into(),
                    Position::copy(self.condition.position()),
                ));
            }
        } else if optimized_condition.modifier.contains(OptimizedResultModifier::OPTIMIZED) {
            self.condition = Box::new(optimized_condition.optimized.unwrap());
        }

        optimizer.add_modifier(OptimizerModifier::IGNORE_COMPOUND);
        let optimized_body = self.body.optimize(optimizer, Position::copy(self.body.position()));
        if optimized_body.modifier.contains(OptimizedResultModifier::OPTIMIZED) {
            self.body = Box::new(optimized_body.optimized.unwrap());
        }

        match is_useless {
            true => OptimizedResult::new(
                OptimizedResultModifier::ALWAYS_NULL | OptimizedResultModifier::OPTIMIZED, 
                Some(Node::new(
                    NodeContent::NoOp(NodeNoOperation::new()),
                    position,
                ))
            ),
            false => OptimizedResult::new(OptimizedResultModifier::ALWAYS_NULL, None),
        }
    }

    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, _position: &Position) {
        emitter.write_bytecode(context, ApicaBytecode::While);
        self.condition.emit(emitter, context, self.condition.position());
        self.body.emit(emitter, context, self.body.position());
    }
}