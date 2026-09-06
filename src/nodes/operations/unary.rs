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

pub struct NodeUnaryOperation {
    operator: TokenKind,
    operand: Box<Node>,
    id: u32,
}

impl NodeUnaryOperation {
    pub fn new(operator: TokenKind, operand: Box<Node>) -> NodeUnaryOperation {
        NodeUnaryOperation { operator, operand, id: 0 }
    }

    fn optimize_operation(&mut self, context: &mut CompilerContext, position: Position, operand_type: &ApicaTypeBytecode) -> AnalyzeInfo {
        let no_optimization = AnalyzeInfo::new(OptimizedResultModifier::LITERAL);

        if let NodeContent::Literal(literal) = self.operand.content() {
            let (result, operator) = match self.operator {
                TokenKind::Bang => (literal.value().unary_not(), "!"),
                TokenKind::Tilde => (literal.value().bitwise_not(), "~"),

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
                    let error = Value::unary_operation_error(operator, literal.value().value_type().repr());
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
                TokenKind::PlusPlus => (operand_type.resolve_type_operators(ApicaTypeBytecode::Any, ApicaBytecode::LeftIncrement), "left ++"),
                TokenKind::MinusMinus => (operand_type.resolve_type_operators(ApicaTypeBytecode::Any, ApicaBytecode::LeftDecrement), "left --"),

                TokenKind::Bang => (operand_type.resolve_type_operators(ApicaTypeBytecode::Any, ApicaBytecode::Not), "!"),
                TokenKind::Tilde => (operand_type.resolve_type_operators(ApicaTypeBytecode::Any, ApicaBytecode::BitwiseNot), "~"),

                _ => return no_optimization,
            };

            if let Some(associated_type) = associated_type {
                AnalyzeInfo::with_type(OptimizedResultModifier::LITERAL, associated_type)
            } else {
                let error = Value::unary_operation_error(operator, operand_type.repr());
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

impl NodeTrait for NodeUnaryOperation {
    fn show(&self, indent: &mut String, end: char) {
        print!("{}NodeUnaryOperation<op: {:?}>{}", indent, self.operator, end);
        indent.push_str("  ");
        self.operand.show(indent, end);
        
        indent.pop();
        indent.pop();
    }

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, position: Position) -> AnalyzeInfo {
        let mut operand_info = self.operand.analyze(analyzer, context, Position::copy(self.operand.position()));
        if operand_info.optimized_modifier().contains(OptimizedResultModifier::ALWAYS_NULL) {
            context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::ANL_ERROR_UNEXPECTED_OPERAND.into(),
                Position::copy(self.operand.position()),
            ));
        } else if let Some(optimized) = operand_info.take_optimized_result() {
            self.operand = Box::new(optimized);
        }

        if let NodeContent::VarConstCall(call) = self.operand.content() {
            self.id = call.id();
            if call.is_const() {
                match self.operator { 
                    TokenKind::PlusPlus | TokenKind::MinusMinus => context.diagnostic_bag.add(Diagnostic::with_position(
                        DiagnosticKind::Error,
                        errors::IDG_ERROR_CONSTANT_OPERATION.into(),
                        Position::copy(&position),
                    )),
                    
                    _ => {},
                }
            }
        } else if self.operator == TokenKind::PlusPlus || self.operator == TokenKind::MinusMinus {
            context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::IDG_ERROR_OPERATOR_EXPECTED_VAR_CONST.into(),
                Position::copy(&position),
            ));
        }
        
        let associated_type = if operand_info.optimized_modifier().contains(OptimizedResultModifier::TYPE) {
            &ApicaTypeBytecode::Type
        } else {
            operand_info.associated_type()
        };

        self.optimize_operation(context, position, associated_type)
    }

    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, position: &Position) {
        let mut is_id_operation = false;
        match self.operator {
            TokenKind::PlusPlus => {
                emitter.write_bytecode(context, ApicaBytecode::LeftIncrement);
                is_id_operation = true;
            },
            TokenKind::MinusMinus => {
                emitter.write_bytecode(context, ApicaBytecode::LeftDecrement);
                is_id_operation = true;
            },

            TokenKind::Bang => emitter.write_bytecode(context, ApicaBytecode::Not),

            _ => {
                context.diagnostic_bag.add(Diagnostic::with_position(
                    DiagnosticKind::Error,
                    errors::EMT_ERROR_INCORRECT_UNARY_OPERATOR.into(),
                    Position::copy(position),
                ))
            },
        }

        if is_id_operation {
            emitter.write_u32(context, self.id);
        } else {
            self.operand.emit(emitter, context, self.operand.position());   
        }
    }
}