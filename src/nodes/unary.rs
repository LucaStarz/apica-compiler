use apica_common::bytecodes::apica::ApicaBytecode;
use apica_common::values::value::{Value, ValueTrait};
use crate::core::emitter::Emitter;
use crate::core::id_gen::IdGenerator;
use crate::core::optimizer::Optimizer;
use crate::nodes::literal::NodeLiteral;
use crate::nodes::node::{Node, NodeContent, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::errors;
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;
use crate::utils::token::TokenKind;

pub struct NodeUnaryOperation {
    operator: TokenKind,
    operand: Box<Node>,
    id: u64
}

impl NodeUnaryOperation {
    pub fn new(operator: TokenKind, operand: Box<Node>) -> NodeUnaryOperation {
        NodeUnaryOperation { operator, operand, id: 0 }
    }

    fn optimize_operation(&mut self, optimizer: &mut Optimizer, position: Position) -> OptimizedResult {
        let no_optimization = OptimizedResult::new(
            OptimizedResultModifier::NONE,
            None
        );

        if let NodeContent::Literal(literal) = self.operand.content() {
            let result = match self.operator {
                TokenKind::Bang => literal.value().unary_not(),
                TokenKind::Tilde => literal.value().bitwise_not(),

                _ => None,
            };

            match result {
                Some(result) => if let Value::Error(err) = result {
                    optimizer.diagnostic_bag().add(Diagnostic::from_error(
                        &err,
                        position,
                    ));
                    no_optimization
                } else {
                    OptimizedResult::new(
                        OptimizedResultModifier::LITERAL | OptimizedResultModifier::OPTIMIZED,
                        Some(Node::new(
                            NodeContent::Literal(NodeLiteral::new(result)),
                            position,
                        ))
                    )
                },
                None => no_optimization,
            }
        } else {
            no_optimization
        }
    }
}

impl NodeTrait for NodeUnaryOperation {
    fn show(&self, indent: &mut String, end: char) {
        print!("{}NodeUnaryOperation<op: {:?}>{}", indent, self.operator, end);
        indent.push_str("  ");
        self.operand.show(indent, end);
        
        indent.pop();
        indent.pop();
    }

    fn emit(&self, emitter: &mut Emitter, position: &Position) {
        match self.operator {
            TokenKind::PlusPlus => {
                emitter.write_u64(ApicaBytecode::LeftIncrement as u64);
                emitter.write_u64(self.id);
                return;
            },
            TokenKind::MinusMinus => {
                emitter.write_u64(ApicaBytecode::LeftDecrement as u64);
                emitter.write_u64(self.id);
                return;
            },

            TokenKind::Bang => emitter.write_u64(ApicaBytecode::Not as u64),

            _ => {
                emitter.diagnostic_bag().add(Diagnostic::with_position(
                    DiagnosticKind::Error,
                    errors::EMT_ERROR_INCORRECT_UNARY_OPERATOR.into(),
                    Position::copy(position),
                ))
            },
        }

        self.operand.emit(emitter, self.operand.position());
    }

    fn set_id(&mut self, id_gen: &mut IdGenerator, _position: Position) {
        self.operand.set_id(id_gen, Position::copy(self.operand.position()));
    }

    fn optimize(&mut self, optimizer: &mut Optimizer, position: Position) -> OptimizedResult {
        let optimized_operand = self.operand.optimize(optimizer, Position::copy(self.operand.position()));
        let mut id: Option<u64> = None;

        if optimized_operand.modifier.contains(OptimizedResultModifier::ALWAYS_NULL) {
            optimizer.diagnostic_bag().add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::OPM_ERROR_UNEXPECTED_OPERAND.into(),
                Position::copy(self.operand.position()),
            ))
        } else if optimized_operand.modifier.contains(OptimizedResultModifier::OPTIMIZED) {
            self.operand = Box::new(optimized_operand.optimized.unwrap());
        } else if optimized_operand.modifier.contains(OptimizedResultModifier::VAR_CONST_ACCESS) {
            if let NodeContent::Literal(literal) = optimized_operand.optimized.unwrap().content()
                && let Value::U64(value) = literal.value() && let Some(id_val) = value.value() {
                id = Some(id_val);
                self.id = id_val;
            }
        }
        
        match self.operator {
            TokenKind::PlusPlus | TokenKind::MinusMinus => {
                let result = optimized_operand.modifier.check_var_const_access(optimizer, Position::copy(&position));
                if id.is_none() {
                    optimizer.diagnostic_bag().add(Diagnostic::with_position(
                        DiagnosticKind::Error,
                        errors::OPM_ERROR_OPERATOR_EXPECTED_VAR_CONST.into(),
                        position
                    ));
                }

                result
            },

            _ => self.optimize_operation(optimizer, position),
        }
    }
}