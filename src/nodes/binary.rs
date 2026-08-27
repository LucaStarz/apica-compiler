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

pub struct NodeBinaryOperation {
    operator: TokenKind,
    left: Box<Node>,
    right: Option<Box<Node>>,
    id: u64,
}

impl NodeBinaryOperation {
    pub fn new(operator: TokenKind, left: Box<Node>, right: Option<Box<Node>>) -> NodeBinaryOperation {
        NodeBinaryOperation { operator, left, right, id: 0 }
    }

    fn optimize_operation(&mut self, optimizer: &mut Optimizer, position: Position) -> OptimizedResult {
        let no_optimization = OptimizedResult::new(
            OptimizedResultModifier::NONE,
            None
        );

        if let NodeContent::Literal(left_literal) = self.left.content()
            && let Some(right) = &self.right && let NodeContent::Literal(right_literal) = right.content() {
            let result = match self.operator {
                TokenKind::Plus => left_literal.value().add(right_literal.value()),
                TokenKind::Minus => left_literal.value().subtract(right_literal.value()),
                TokenKind::Star => left_literal.value().times(right_literal.value()),
                TokenKind::Less => left_literal.value().less_than(right_literal.value()),
                TokenKind::LessEquals => left_literal.value().less_or_equal(right_literal.value()),
                TokenKind::Greater => left_literal.value().greater_than(right_literal.value()),
                TokenKind::GreaterEquals => left_literal.value().greater_or_equal(right_literal.value()),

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
                            position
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

impl NodeTrait for NodeBinaryOperation {
    fn show(&self, indent: &mut String, end: char) {
        print!("{}NodeBinaryOp<op: {:?}>{}", indent, self.operator, end);
        indent.push_str("  ");
        self.left.show(indent, end);
        if let Some(right) = &self.right {
            right.show(indent, end);
        }

        indent.pop();
        indent.pop();
    }

    fn emit(&self, emitter: &mut Emitter, position: &Position) {
        match self.operator {
            TokenKind::PlusPlus => {
                emitter.write_u64(ApicaBytecode::Increment as u64);
                emitter.write_u64(self.id);
                return;
            },
            TokenKind::MinusMinus => {
                emitter.write_u64(ApicaBytecode::Decrement as u64);
                emitter.write_u64(self.id);
                return;
            }
            
            TokenKind::Plus => emitter.write_u64(ApicaBytecode::Add as u64),
            TokenKind::Minus => emitter.write_u64(ApicaBytecode::Subtract as u64),

            TokenKind::Star => emitter.write_u64(ApicaBytecode::Multiply as u64),

            TokenKind::Equals => emitter.write_u64(ApicaBytecode::Assign as u64),

            TokenKind::EqualsEquals => emitter.write_u64(ApicaBytecode::Equals as u64),
            TokenKind::Less => emitter.write_u64(ApicaBytecode::LessThan as u64),
            TokenKind::LessEquals => emitter.write_u64(ApicaBytecode::LessOrEquals as u64),
            TokenKind::Greater => emitter.write_u64(ApicaBytecode::GreaterThan as u64),
            TokenKind::GreaterEquals => emitter.write_u64(ApicaBytecode::GreaterOrEquals as u64),

            TokenKind::As => emitter.write_u64(ApicaBytecode::As as u64),

            _ => {
                emitter.diagnostic_bag().add(Diagnostic::with_position(
                    DiagnosticKind::Error,
                    errors::EMT_ERROR_INCORRECT_BINARY_OPERATOR.into(),
                    Position::copy(position),
                ));
            }
        }

        self.left.emit(emitter, self.left.position());
        if let Some(right) = &self.right {
            right.emit(emitter, right.position());
        }
    }

    fn set_id(&mut self, id_gen: &mut IdGenerator, _position: Position) {
        self.left.set_id(id_gen, Position::copy(self.left.position()));
        if let Some(right) = &mut self.right {
            right.set_id(id_gen, Position::copy(right.position()));
        }
    }

    fn optimize(&mut self, optimizer: &mut Optimizer, position: Position) -> OptimizedResult {
        let optimized_left = self.left.optimize(optimizer, Position::copy(self.left.position()));
        let mut id: Option<u64> = None;
        
        if optimized_left.modifier.contains(OptimizedResultModifier::ALWAYS_NULL) {
            optimizer.diagnostic_bag().add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::OPM_ERROR_UNEXPECTED_OPERAND.into(),
                Position::copy(self.left.position()),
            ));
        } else if optimized_left.modifier.contains(OptimizedResultModifier::OPTIMIZED) {
            self.left = Box::new(optimized_left.optimized.unwrap());
        } else if optimized_left.modifier.contains(OptimizedResultModifier::VAR_CONST_ACCESS) {
            if let NodeContent::Literal(literal) = optimized_left.optimized.unwrap().content()
                && let Value::U64(value) = literal.value() && let Some(id_val) = value.value() {
                id = Some(id_val);
                self.id = id_val;
            }
        }

        if let Some(right) = &mut self.right {
            let optimized_right = right.optimize(optimizer, Position::copy(right.position()));
            if optimized_right.modifier.contains(OptimizedResultModifier::ALWAYS_NULL) {
                optimizer.diagnostic_bag().add(Diagnostic::with_position(
                    DiagnosticKind::Error,
                    errors::OPM_ERROR_UNEXPECTED_OPERAND.into(),
                    Position::copy(right.position()),
                ));
            } else if optimized_right.modifier.contains(OptimizedResultModifier::OPTIMIZED) {
                *right = Box::new(optimized_right.optimized.unwrap());
            }
        }

        match self.operator {
            TokenKind::PlusPlus | TokenKind::MinusMinus => {
                let result = optimized_left.modifier.check_var_const_access(optimizer, Position::copy(&position));
                if id.is_none() {
                    optimizer.diagnostic_bag().add(Diagnostic::with_position(
                        DiagnosticKind::Error,
                        errors::OPM_ERROR_OPERATOR_EXPECTED_VAR_CONST.into(),
                        position,
                    ));
                }
                
                result
            },

            _ => self.optimize_operation(optimizer, position),
        }
    }
}