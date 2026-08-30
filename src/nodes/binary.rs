use crate::core::emitter::Emitter;
use crate::core::optimizer::Optimizer;
use crate::nodes::literal::NodeLiteral;
use crate::nodes::node::{Node, NodeContent, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::constants::errors;
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;
use crate::utils::token::TokenKind;
use apica_common::bytecodes::apica::ApicaBytecode;
use apica_common::values::value::{Value, ValueTrait};
use crate::core::analyzer::analyzer::Analyzer;
use crate::core::compiler_context::CompilerContext;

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

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, position: Position) {
        self.left.analyze(analyzer, context, Position::copy(self.left.position()));
        if let NodeContent::VarConstCall(call) = self.left.content() {
            self.id = call.id();
            if call.is_const() {
                match self.operator {
                    TokenKind::Equals | TokenKind::PlusPlus | TokenKind::MinusMinus 
                        => context.diagnostic_bag.add(Diagnostic::with_position(
                        DiagnosticKind::Error,
                        errors::IDG_ERROR_CONSTANT_OPERATION.into(), 
                        position,
                    )),

                    _ => {},
                }
            }
        } else {
            context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::IDG_ERROR_OPERATOR_EXPECTED_VAR_CONST.into(),
                position,
            ));
        }
        
        if let Some(right) = &mut self.right {
            right.analyze(analyzer, context, Position::copy(right.position()));
        }
    }

    fn optimize(&mut self, optimizer: &mut Optimizer, position: Position) -> OptimizedResult {
        let optimized_left = self.left.optimize(optimizer, Position::copy(self.left.position()));
        if optimized_left.modifier.contains(OptimizedResultModifier::ALWAYS_NULL) {
            optimizer.diagnostic_bag().add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::OPM_ERROR_UNEXPECTED_OPERAND.into(),
                Position::copy(self.left.position()),
            ));
        } else if optimized_left.modifier.contains(OptimizedResultModifier::OPTIMIZED) {
            self.left = Box::new(optimized_left.optimized.unwrap());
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
            TokenKind::PlusPlus | TokenKind::MinusMinus | TokenKind::Equals => OptimizedResult::new(
                OptimizedResultModifier::NONE, 
                None
            ),

            _ => self.optimize_operation(optimizer, position),
        }
    }

    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, position: &Position) {
        let mut is_id_operation = false;
        match self.operator {
            TokenKind::PlusPlus => {
                emitter.write_bytecode(context, ApicaBytecode::Increment);
                is_id_operation = true;
            },
            TokenKind::MinusMinus => {
                emitter.write_bytecode(context, ApicaBytecode::Decrement);
                is_id_operation = true;
            },
            TokenKind::Equals => {
                emitter.write_bytecode(context, ApicaBytecode::Assign);
                is_id_operation = true;
            },
            
            TokenKind::Plus => emitter.write_bytecode(context, ApicaBytecode::Add),
            TokenKind::Minus => emitter.write_bytecode(context, ApicaBytecode::Subtract),

            TokenKind::Star => emitter.write_bytecode(context, ApicaBytecode::Multiply),

            TokenKind::Less => emitter.write_bytecode(context, ApicaBytecode::LessThan),
            TokenKind::LessEquals => emitter.write_bytecode(context, ApicaBytecode::LessOrEquals),
            TokenKind::Greater => emitter.write_bytecode(context, ApicaBytecode::GreaterThan),
            TokenKind::GreaterEquals => emitter.write_bytecode(context, ApicaBytecode::GreaterOrEquals),

            TokenKind::As => emitter.write_bytecode(context, ApicaBytecode::As),

            _ => {
                context.diagnostic_bag.add(Diagnostic::with_position(
                    DiagnosticKind::Error,
                    errors::EMT_ERROR_INCORRECT_BINARY_OPERATOR.into(),
                    Position::copy(position),
                ));
            }
        }

        if is_id_operation {
            emitter.write_u32(context, self.id);
        } else {
            self.left.emit(emitter, context, self.left.position());   
        }
        
        if let Some(right) = &self.right {
            right.emit(emitter, context, right.position());
        }
    }
}