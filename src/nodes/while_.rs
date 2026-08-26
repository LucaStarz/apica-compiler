use apica_common::bytecodes::apica::ApicaBytecode;
use crate::core::emitter::Emitter;
use crate::core::id_gen::IdGenerator;
use crate::core::optimizer::{Optimizer, OptimizerModifier};
use crate::nodes::compound::NodeCompound;
use crate::nodes::node::{Node, NodeContent, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::{errors, warnings};
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;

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

    fn emit(&self, emitter: &mut Emitter, _position: &Position) {
        emitter.write_u64(ApicaBytecode::While as u64);
        self.condition.emit(emitter, self.condition.position());
        self.body.emit(emitter, self.body.position());
    }

    fn set_id(&mut self, id_gen: &mut IdGenerator, _position: Position) {
        self.condition.set_id(id_gen, Position::copy(self.condition.position()));
        self.body.set_id(id_gen, Position::copy(self.body.position()));
    }

    fn optimize(&mut self, optimizer: &mut Optimizer, _position: Position) -> OptimizedResult {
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
        } else if optimized_body.modifier.contains(OptimizedResultModifier::USELESS) {
            self.body = Box::new(Node::new(
                NodeContent::Compound(NodeCompound::new(vec![])),
                Position::copy(self.body.position()),
            ))
        }

        match is_useless {
            true => OptimizedResult::new(OptimizedResultModifier::ALWAYS_NULL | OptimizedResultModifier::USELESS, None),
            false => OptimizedResult::new(OptimizedResultModifier::ALWAYS_NULL, None),
        }
    }
}