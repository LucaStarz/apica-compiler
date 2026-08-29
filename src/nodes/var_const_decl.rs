use apica_common::bytecodes::apica::ApicaBytecode;
use apica_common::bytecodes::types::ApicaTypeBytecode;
use crate::core::emitter::Emitter;
use crate::core::id_gen::IdGenerator;
use crate::core::optimizer::Optimizer;
use crate::nodes::node::{Node, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::errors;
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;

pub struct NodeVarConstDeclaration {
    name: String,
    id: u32,
    is_const: bool,
    value_type: Option<String>,
    expression: Option<Box<Node>>,
}

impl NodeVarConstDeclaration {
    pub fn new(name: String, is_const: bool, value_type: Option<String>, expression: Option<Box<Node>>) -> NodeVarConstDeclaration {
        NodeVarConstDeclaration { name, id: 0, is_const, value_type, expression }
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

    fn emit(&self, emitter: &mut Emitter, position: &Position) {
        if self.is_const {
            emitter.write_bytecode(ApicaBytecode::ConstDecl);
        } else {
            emitter.write_bytecode(ApicaBytecode::VarDecl);
        }
        emitter.write_u32(self.id);

        if let Some(value_type) = &self.value_type {
            match emitter.types().get(value_type) {
                Some(ty) => emitter.write_type_bytecode(*ty),
                None => {
                    emitter.diagnostic_bag().add(Diagnostic::with_position(
                        DiagnosticKind::Error,
                        errors::EMT_ERROR_VAR_CONST_INCORRECT_TYPE.into(),
                        Position::copy(position),
                    ));
                }
            }
        } else {
            emitter.write_type_bytecode(ApicaTypeBytecode::Any);
        }

        if let Some(expression) = &self.expression {
            expression.emit(emitter, expression.position());
        } else {
            emitter.write_bytecode(ApicaBytecode::Literal);
            emitter.write_type_bytecode(ApicaTypeBytecode::Null);
        }
    }

    fn set_id(&mut self, id_gen: &mut IdGenerator, position: Position) {
        self.id = id_gen.set_new_id(&self.name, &position);
        if let Some(expression) = &mut self.expression {
            expression.set_id(id_gen, Position::copy(expression.position()));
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
}