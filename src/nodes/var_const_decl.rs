use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::constants::errors;
use crate::utils::position::Position;
use apica_common::bytecodes::apica::ApicaBytecode;
use apica_common::bytecodes::types::ApicaTypeBytecode;
use crate::core::analyzer::analyzer::Analyzer;
use crate::core::context::compiler_context::CompilerContext;
use crate::utils::info::analyze_info::AnalyzeInfo;
use crate::utils::info::id_info::IdInfo;
use crate::utils::modifiers::optimization::OptimizedResultModifier;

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

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, position: Position) -> AnalyzeInfo {
        if let Some(value_type) = &self.value_type {
            match context.types.get(value_type.as_str()) { 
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
        
        let analyzer_modifier = analyzer.analyzer_modifier().clone();
        let id_info = IdInfo::new(Position::copy(&position), self.is_const, self.declared_type.clone());
        self.id = analyzer.id_check().set_new_id(context, analyzer_modifier, &self.name, id_info);
        
        if let Some(expression) = &mut self.expression {
            let expression_position = Position::copy(expression.position());
            let mut expression_info = expression.analyze(analyzer, context, Position::copy(expression.position()));

            if expression_info.optimized_modifier().contains(OptimizedResultModifier::ALWAYS_NULL) {
                context.diagnostic_bag.add(Diagnostic::with_position(
                    DiagnosticKind::Error,
                    errors::ANL_ERROR_UNEXPECTED_VAR_CONST_EXPRESSION.into(),
                    position,
                ));
            } else if let Some(optimized) = expression_info.take_optimized_result() {
                self.expression = Some(Box::new(optimized));
            }

            if !expression_info.associated_type().can_be_converted_to(self.declared_type, true) {
                context.diagnostic_bag.add(Diagnostic::with_position(
                    DiagnosticKind::Error,
                    format!("{}. Expected {}, but got {}", errors::TYC_ERROR_INCORRECT_EXPRESSION_TYPE, self.declared_type.repr(), expression_info.associated_type().repr()),
                    expression_position,
                ))
            }
        }
        
        AnalyzeInfo::new(OptimizedResultModifier::ALWAYS_NULL)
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