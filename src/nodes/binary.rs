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
    id: u32,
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
                emitter.write_bytecode(ApicaBytecode::Increment);
                emitter.write_u32(self.id);
                return;
            },
            TokenKind::MinusMinus => {
                emitter.write_bytecode(ApicaBytecode::Decrement);
                emitter.write_u32(self.id);
                return;
            }
            
            TokenKind::Plus => emitter.write_bytecode(ApicaBytecode::Add),
            TokenKind::Minus => emitter.write_bytecode(ApicaBytecode::Subtract),

            TokenKind::Star => emitter.write_bytecode(ApicaBytecode::Multiply),

            TokenKind::Less => emitter.write_bytecode(ApicaBytecode::LessThan),
            TokenKind::LessEquals => emitter.write_bytecode(ApicaBytecode::LessOrEquals),
            TokenKind::Greater => emitter.write_bytecode(ApicaBytecode::GreaterThan),
            TokenKind::GreaterEquals => emitter.write_bytecode(ApicaBytecode::GreaterOrEquals),

            TokenKind::As => emitter.write_bytecode(ApicaBytecode::As),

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
        let mut has_id: bool = false;
        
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
                && let Value::U32(value) = literal.value() && let Some(id_val) = value.value() {
                self.id = id_val;
                has_id = true;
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
                if !has_id {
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