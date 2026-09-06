use crate::core::emitter::Emitter;
use crate::nodes::literal::NodeLiteral;
use crate::nodes::node::{Node, NodeContent, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::constants::errors;
use crate::utils::position::Position;
use crate::utils::token::TokenKind;
use apica_common::bytecodes::apica::ApicaBytecode;
use apica_common::bytecodes::types::ApicaTypeBytecode;
use apica_common::values::value::{Value, ValueTrait};
use crate::core::analyzer::analyzer::Analyzer;
use crate::core::context::compiler_context::CompilerContext;
use crate::utils::info::analyze_info::AnalyzeInfo;
use crate::utils::modifiers::optimization::OptimizedResultModifier;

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

    fn optimize_operation(&mut self, context: &mut CompilerContext, position: Position, left_type: &ApicaTypeBytecode, right_type: &ApicaTypeBytecode) -> AnalyzeInfo {
        let no_optimization = AnalyzeInfo::new(OptimizedResultModifier::LITERAL);

        if let NodeContent::Literal(left_literal) = self.left.content()
            && let Some(right) = &self.right && let NodeContent::Literal(right_literal) = right.content() {
            let (result, operator) = match self.operator {
                TokenKind::Plus => (left_literal.value().add(right_literal.value()), "+"),
                TokenKind::Minus => (left_literal.value().subtract(right_literal.value()), "-"),
                TokenKind::Star => (left_literal.value().times(right_literal.value()), "*"),

                TokenKind::Pipe => (left_literal.value().bitwise_or(right_literal.value()), "|"),
                TokenKind::Hat => (left_literal.value().bitwise_xor(right_literal.value()), "^"),
                TokenKind::Ampersand => (left_literal.value().bitwise_and(right_literal.value()), "&"),

                TokenKind::Less => (left_literal.value().less_than(right_literal.value()), "<"),
                TokenKind::LessEquals => (left_literal.value().less_or_equal(right_literal.value()), "<="),
                TokenKind::Greater => (left_literal.value().greater_than(right_literal.value()), ">"),
                TokenKind::GreaterEquals => (left_literal.value().greater_or_equal(right_literal.value()), ">="),
                TokenKind::EqualsEquals => (left_literal.value().equals(right_literal.value()), "=="),
                TokenKind::BangEquals => (left_literal.value().not_equals(right_literal.value()), "!="),

                _ => return no_optimization,
            };

            match result {
                Some(result) => {
                    let associated_type = result.value_type();
                    AnalyzeInfo::with_data(
                        OptimizedResultModifier::LITERAL,
                        Node::new(NodeContent::Literal(NodeLiteral::new(result)), position),
                        associated_type
                    )
                },

                None => {
                    let error = Value::binary_operation_error(operator, left_literal.value().value_type().repr(), right_literal.value().value_type().repr());
                    if let Value::StackTrace(error) = error {
                        context.diagnostic_bag.add(Diagnostic::from_error(
                            error.name(),
                            error.details(),
                            position,
                        ));
                    }

                    no_optimization
                },
            }
        } else {
            let (associated_type, operator) = match self.operator {
                TokenKind::PlusPlus => (left_type.resolve_type_operators(ApicaTypeBytecode::Any, ApicaBytecode::Increment), "right ++"),
                TokenKind::MinusMinus => (left_type.resolve_type_operators(ApicaTypeBytecode::Any, ApicaBytecode::Decrement), "right --"),
                
                TokenKind::Plus => (left_type.resolve_type_operators(*right_type, ApicaBytecode::Add), "+"),
                TokenKind::Minus => (left_type.resolve_type_operators(*right_type, ApicaBytecode::Subtract), "-"),
                TokenKind::Star => (left_type.resolve_type_operators(*right_type, ApicaBytecode::Multiply), "*"),

                TokenKind::Pipe => (left_type.resolve_type_operators(*right_type, ApicaBytecode::BitwiseOr), "|"),
                TokenKind::Hat => (left_type.resolve_type_operators(*right_type, ApicaBytecode::BitwiseXor), "^"),
                TokenKind::Ampersand => (left_type.resolve_type_operators(*right_type, ApicaBytecode::BitwiseAnd), "&"),

                TokenKind::Less => (left_type.resolve_type_operators(*right_type, ApicaBytecode::LessThan), "<"),
                TokenKind::LessEquals => (left_type.resolve_type_operators(*right_type, ApicaBytecode::LessOrEquals), "<="),
                TokenKind::Greater => (left_type.resolve_type_operators(*right_type, ApicaBytecode::GreaterThan), ">"),
                TokenKind::GreaterEquals => (left_type.resolve_type_operators(*right_type, ApicaBytecode::GreaterOrEquals), ">="),
                TokenKind::EqualsEquals => (left_type.resolve_type_operators(*right_type, ApicaBytecode::Equals), "=="),
                TokenKind::BangEquals => (left_type.resolve_type_operators(*right_type, ApicaBytecode::NotEquals), "!="),

                TokenKind::Equals => (left_type.resolve_type_operators(*right_type, ApicaBytecode::Assign), "="),
                TokenKind::As => (left_type.resolve_type_operators(*right_type, ApicaBytecode::As), "as"),

                _ => return no_optimization,
            };

            if let Some(associated_type) = associated_type {
                AnalyzeInfo::with_type(OptimizedResultModifier::LITERAL, associated_type)
            } else {
                let error = if self.right.is_some() {
                    Value::binary_operation_error(operator, left_type.repr(), right_type.repr())
                } else {
                    Value::unary_operation_error(operator, left_type.repr())
                };

                if let Value::StackTrace(error) = error {
                    context.diagnostic_bag.add(Diagnostic::from_error(
                        error.name(),
                        error.details(),
                        position,
                    ));
                }

                no_optimization
            }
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

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, position: Position) -> AnalyzeInfo {
        let mut left_info = self.left.analyze(analyzer, context, Position::copy(self.left.position()));
        if left_info.optimized_modifier().contains(OptimizedResultModifier::ALWAYS_NULL) {
            context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::ANL_ERROR_UNEXPECTED_OPERAND.into(),
                Position::copy(self.left.position()),
            ));
        } else if let Some(optimized) = left_info.take_optimized_result() {
            self.left = Box::new(optimized);
        }
        
        if let NodeContent::VarConstCall(call) = self.left.content() {
            self.id = call.id();
            if call.is_const() {
                match self.operator {
                    TokenKind::Equals | TokenKind::PlusPlus | TokenKind::MinusMinus 
                        => context.diagnostic_bag.add(Diagnostic::with_position(
                        DiagnosticKind::Error,
                        errors::IDG_ERROR_CONSTANT_OPERATION.into(), 
                        Position::copy(&position),
                    )),

                    _ => {},
                }
            }
        } else if self.operator == TokenKind::PlusPlus || self.operator == TokenKind::MinusMinus || self.operator == TokenKind::Equals {
            context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::IDG_ERROR_OPERATOR_EXPECTED_VAR_CONST.into(),
                Position::copy(&position),
            ));
        }

        let mut right_type = ApicaTypeBytecode::Any;
        if let Some(right) = &mut self.right {
            let mut right_info = right.analyze(analyzer, context, Position::copy(right.position()));
            right_type = *right_info.associated_type();

            if right_info.optimized_modifier().contains(OptimizedResultModifier::ALWAYS_NULL) {
                context.diagnostic_bag.add(Diagnostic::with_position(
                    DiagnosticKind::Error,
                    errors::ANL_ERROR_UNEXPECTED_OPERAND.into(),
                    Position::copy(right.position()),
                ));
            } else if let Some(optimized) = right_info.take_optimized_result() {
                self.right = Some(Box::new(optimized));
            }

            if right_info.optimized_modifier().contains(OptimizedResultModifier::TYPE) {
                if self.operator != TokenKind::As {
                    right_type = ApicaTypeBytecode::Type;
                }
            } else if self.operator == TokenKind::As {
                context.diagnostic_bag.add(Diagnostic::with_position(
                    DiagnosticKind::Error,
                    errors::TYC_ERROR_INCORRECT_AS_RIGHT_OPERAND.into(),
                    Position::copy(&position),
                ))
            }
        }

        self.optimize_operation(context, position, left_info.associated_type(), &right_type)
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

            TokenKind::Pipe => emitter.write_bytecode(context, ApicaBytecode::BitwiseOr),
            TokenKind::Hat => emitter.write_bytecode(context, ApicaBytecode::BitwiseXor),
            TokenKind::Ampersand => emitter.write_bytecode(context, ApicaBytecode::BitwiseAnd),

            TokenKind::Less => emitter.write_bytecode(context, ApicaBytecode::LessThan),
            TokenKind::LessEquals => emitter.write_bytecode(context, ApicaBytecode::LessOrEquals),
            TokenKind::Greater => emitter.write_bytecode(context, ApicaBytecode::GreaterThan),
            TokenKind::GreaterEquals => emitter.write_bytecode(context, ApicaBytecode::GreaterOrEquals),
            TokenKind::EqualsEquals => emitter.write_bytecode(context, ApicaBytecode::Equals),
            TokenKind::BangEquals => emitter.write_bytecode(context, ApicaBytecode::NotEquals),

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