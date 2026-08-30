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

pub struct NodeUnaryOperation {
    operator: TokenKind,
    operand: Box<Node>,
    id: u32,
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

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, position: Position) {
        self.operand.analyze(analyzer, context, Position::copy(self.operand.position()));
        if let NodeContent::VarConstCall(call) = self.operand.content() {
            self.id = call.id();
            if call.is_const() {
                match self.operator { 
                    TokenKind::PlusPlus | TokenKind::MinusMinus => context.diagnostic_bag.add(Diagnostic::with_position(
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
    }

    fn optimize(&mut self, optimizer: &mut Optimizer, position: Position) -> OptimizedResult {
        let optimized_operand = self.operand.optimize(optimizer, Position::copy(self.operand.position()));
        if optimized_operand.modifier.contains(OptimizedResultModifier::ALWAYS_NULL) {
            optimizer.diagnostic_bag().add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::OPM_ERROR_UNEXPECTED_OPERAND.into(),
                Position::copy(self.operand.position()),
            ))
        } else if optimized_operand.modifier.contains(OptimizedResultModifier::OPTIMIZED) {
            self.operand = Box::new(optimized_operand.optimized.unwrap());
        }
        
        match self.operator {
            TokenKind::PlusPlus | TokenKind::MinusMinus => OptimizedResult::new(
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