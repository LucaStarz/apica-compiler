use apica_common::bytecodes::apica::ApicaBytecode;
use crate::core::emitter::Emitter;
use crate::core::id_gen::IdGenerator;
use crate::core::optimizer::Optimizer;
use crate::nodes::compound::NodeCompound;
use crate::nodes::node::{Node, NodeContent, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::{errors, warnings};
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;

pub struct NodeIfElse {
    condition: Box<Node>,
    if_body: Box<Node>,
    else_body: Option<Box<Node>>,
}

impl NodeIfElse {
    pub fn new(condition: Box<Node>, if_body: Box<Node>, else_body: Option<Box<Node>>) -> NodeIfElse {
        NodeIfElse { condition, if_body, else_body }
    }
}

impl NodeTrait for NodeIfElse {
    fn show(&self, indent: &mut String, end: char) {
        print!("{}NodeIfElse<>{}", indent, end);
        indent.push_str("  ");

        self.condition.show(indent, end);
        self.if_body.show(indent, end);
        if let Some(else_body) = &self.else_body {
            else_body.show(indent, end);
        }

        indent.pop();
        indent.pop();
    }

    fn emit(&self, emitter: &mut Emitter, _position: &Position) {
        if let Some(else_body) = &self.else_body {
            emitter.write_u64(ApicaBytecode::IfElse as u64);
            self.condition.emit(emitter, self.condition.position());
            self.if_body.emit(emitter, self.if_body.position());
            else_body.emit(emitter, else_body.position());
        } else {
            emitter.write_u64(ApicaBytecode::If as u64);
            self.condition.emit(emitter, self.condition.position());
            self.if_body.emit(emitter, self.if_body.position());
        }
    }

    fn set_id(&mut self, id_gen: &mut IdGenerator, _position: Position) {
        self.condition.set_id(id_gen, Position::copy(self.condition.position()));
        self.if_body.set_id(id_gen, Position::copy(self.if_body.position()));
        if let Some(else_body) = self.else_body.as_mut() {
            else_body.set_id(id_gen, Position::copy(else_body.position()));
        }
    }

    fn optimize(&mut self, optimizer: &mut Optimizer, position: Position) -> OptimizedResult {
        let mut useless: u8 = 0;
        let optimized_condition = self.condition.optimize(optimizer, Position::copy(self.condition.position()));

        if optimized_condition.modifier.contains(OptimizedResultModifier::ALWAYS_NULL) {
            optimizer.diagnostic_bag().add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::OPM_ERROR_UNEXPECTED_IF_CONDITION.into(),
                Position::copy(self.condition.position()),
            ));
        } else if optimized_condition.modifier.contains(OptimizedResultModifier::LITERAL) {
            optimizer.diagnostic_bag().add(Diagnostic::with_position(
                DiagnosticKind::Warning,
                warnings::OPM_WRN_USELESS_IF.into(),
                Position::copy(&position),
            ));
            
            match optimized_condition.literal_boolean_value() {
                true => useless = 1,
                false => useless = if self.else_body.is_some() { 2 } else { 3 },
            }
        } else if optimized_condition.modifier.contains(OptimizedResultModifier::OPTIMIZED) {
            self.condition = Box::new(optimized_condition.optimized.unwrap());
        }

        let optimized_if_body = self.if_body.optimize(optimizer, Position::copy(self.if_body.position()));
        if optimized_if_body.modifier.contains(OptimizedResultModifier::OPTIMIZED) {
            self.if_body = Box::new(optimized_if_body.optimized.unwrap());
        } else if optimized_if_body.modifier.contains(OptimizedResultModifier::USELESS) {
            self.if_body = Box::new(Node::new(
                NodeContent::Compound(NodeCompound::new(vec![])),
                Position::copy(self.if_body.position()),
            ));

            optimizer.diagnostic_bag().add(Diagnostic::with_position(
                DiagnosticKind::Warning,
                warnings::OPM_WRN_USELESS_IF.into(),
                position,
            ))
        }

        if let Some(else_body) = &mut self.else_body {
            let optimized_else_body = else_body.optimize(optimizer, Position::copy(else_body.position()));
            if optimized_else_body.modifier.contains(OptimizedResultModifier::OPTIMIZED) {
                *else_body = Box::new(optimized_else_body.optimized.unwrap());
            } else if optimized_else_body.modifier.contains(OptimizedResultModifier::USELESS) {
                *else_body = Box::new(Node::new(
                    NodeContent::Compound(NodeCompound::new(vec![])),
                    Position::copy(else_body.position()),
                ))
            }
        }

        match useless {
            1 => {
                let optimized = std::mem::replace(
                    &mut self.if_body,
                    Box::new(Node::new(NodeContent::Compound(NodeCompound::new(vec![])), Position::new()))
                );

                OptimizedResult::new(
                    OptimizedResultModifier::ALWAYS_NULL | OptimizedResultModifier::OPTIMIZED,
                    Some(*optimized)
                )
            },

            2 => {
                let optimized = std::mem::replace(
                    self.else_body.as_mut().unwrap(),
                    Box::new(Node::new(NodeContent::Compound(NodeCompound::new(vec![])), Position::new()))
                );

                OptimizedResult::new(
                    OptimizedResultModifier::ALWAYS_NULL | OptimizedResultModifier::OPTIMIZED,
                    Some(*optimized)
                )
            },

            3 => OptimizedResult::new(
                OptimizedResultModifier::ALWAYS_NULL | OptimizedResultModifier::USELESS,
                None
            ),

            _ => OptimizedResult::new(OptimizedResultModifier::ALWAYS_NULL, None),
        }
    }
}