use crate::core::emitter::Emitter;
use crate::core::optimizer::Optimizer;
use crate::nodes::node::{Node, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::constants::errors;
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;
use apica_common::bytecodes::apica::ApicaBytecode;
use apica_common::bytecodes::types::ApicaTypeBytecode;
use crate::core::analyzer::analyzer::Analyzer;
use crate::core::compiler_context::CompilerContext;

pub struct NodeVarConstDeclaration {
    name: String,
    id: u32,
    is_const: bool,
    value_type: Option<String>,
    expression: Option<Box<Node>>,
    
    declared_type: ApicaTypeBytecode,
}

impl NodeVarConstDeclaration {
    pub fn new(name: String, is_const: bool, value_type: Option<String>, expression: Option<Box<Node>>) -> NodeVarConstDeclaration {
        NodeVarConstDeclaration { 
            name, id: 0, is_const, value_type, expression,
            
            declared_type: ApicaTypeBytecode::Null,
        }
    }
}

impl NodeTrait for NodeVarConstDeclaration {
    fn show(&self, indent: &mut String, end: char) {
        print!("{}NodeVarConstDeclaration<name: {}, const: {}", indent, self.name, self.is_const);
        if let Some(value_type ) = &self.value_type {
            print!(", type: {}>{}", value_type, end);
        } else {
            print!(">{}", end);
        }
        
        if let Some(expression) = &self.expression {
            indent.push_str("  ");
            expression.show(indent, end);
            
            indent.pop();
            indent.pop();
        }
    }

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, position: Position) {
        if let Some(value_type) = &self.value_type {
            match context.types.get(value_type) { 
                Some(ty) => self.declared_type = ty.clone(),
                None => {
                    context.diagnostic_bag.add(Diagnostic::with_position(
                        DiagnosticKind::Error,
                        errors::TYC_ERROR_VAR_CONST_INCORRECT_TYPE.into(),
                        Position::copy(&position),
                    ));
                }
            }
        } else {
            self.declared_type = ApicaTypeBytecode::Any;
        }
        
        self.id = analyzer.id_check().set_new_id(context, &self.name, &position, self.is_const);
        if let Some(expression) = &mut self.expression {
            expression.analyze(analyzer, context, Position::copy(expression.position()));
        }
    }

    fn optimize(&mut self, optimizer: &mut Optimizer, position: Position) -> OptimizedResult {
        if let Some(expression) = &mut self.expression {
            let optimized = expression.optimize(optimizer, Position::copy(expression.position()));
            if optimized.modifier.contains(OptimizedResultModifier::ALWAYS_NULL) {
                optimizer.diagnostic_bag().add(Diagnostic::with_position(
                    DiagnosticKind::Error,
                    errors::OPM_ERROR_UNEXPECTED_VAR_CONST_EXPRESSION.into(),
                    position,
                ));
            } else if optimized.modifier.contains(OptimizedResultModifier::OPTIMIZED) {
                *expression = Box::new(optimized.optimized.unwrap());
            }
        }

        OptimizedResult::new(
            OptimizedResultModifier::ALWAYS_NULL,
            None
        )
    }

    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, _position: &Position) {
        if self.is_const {
            emitter.write_bytecode(context, ApicaBytecode::ConstDecl);
        } else {
            emitter.write_bytecode(context, ApicaBytecode::VarDecl);
        }
        
        emitter.write_u32(context, self.id);
        emitter.write_type_bytecode(context, self.declared_type);
        
        if let Some(expression) = &self.expression {
            expression.emit(emitter, context, expression.position());
        } else {
            emitter.write_bytecode(context, ApicaBytecode::Literal);
            emitter.write_type_bytecode(context, ApicaTypeBytecode::Null);
        }
    }
}