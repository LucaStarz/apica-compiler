use crate::core::emitter::Emitter;
use crate::core::optimizer::{Optimizer, OptimizerModifier};
use crate::nodes::literal::NodeLiteral;
use crate::nodes::node::{Node, NodeContent, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::constants::errors;
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;
use apica_common::bytecodes::apica::ApicaBytecode;
use apica_common::values::value::ValueTrait;
use crate::core::analyzer::analyzer::Analyzer;
use crate::core::compiler_context::CompilerContext;
use crate::utils::modifiers::id::IdCheckerModifier;

pub struct NodeVarConstCall {
    name: String,
    id: u32,
    is_const: bool,
}

impl NodeVarConstCall {
    pub fn new(name: String) -> NodeVarConstCall {
        NodeVarConstCall { name, id: 0, is_const: false }
    }

    pub fn id(&self) -> u32 {
        self.id
    }
    
    pub fn is_const(&self) -> bool {
        self.is_const
    }
}

impl NodeTrait for NodeVarConstCall {
    fn show(&self, indent: &mut String, end: char) {
        print!("{}NodeVarConstCall<name: {}>{}", indent, self.name, end);
    }

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, position: Position) {
        if !analyzer.id_check().modifier().contains(IdCheckerModifier::BUILTIN) {
            match analyzer.id_check().get_id_info(&self.name) { 
                Some(id_info) => {
                    self.id = id_info.0;
                    self.is_const = id_info.1;
                },
                
                None => context.diagnostic_bag.add(Diagnostic::with_position(
                    DiagnosticKind::Error,
                    errors::IDG_ERROR_UNDEFINED_VAR_CONST.into(),
                    position,
                )),
            }
        }
    }

    fn optimize(&mut self, optimizer: &mut Optimizer, position: Position) -> OptimizedResult {
        let is_builtin = optimizer.has_modifier(OptimizerModifier::BUILTIN);
        optimizer.remove_modifier(OptimizerModifier::BUILTIN);

        if is_builtin {
            if let Some(builtin) = optimizer.constants().get(&self.name) {
                OptimizedResult::new(
                    OptimizedResultModifier::LITERAL | OptimizedResultModifier::OPTIMIZED,
                    Some(Node::new(
                        NodeContent::Literal(NodeLiteral::new(builtin.copy())),
                        position,
                    ))
                )
            } else {
                optimizer.diagnostic_bag().add(Diagnostic::with_position(
                    DiagnosticKind::Error,
                    errors::OPM_ERROR_INCORRECT_VAR_CONST_BUILTIN.into(),
                    position,
                ));
                
                OptimizedResult::new(
                    OptimizedResultModifier::NONE,
                    None
                )
            }
        } else {
            OptimizedResult::new(
                OptimizedResultModifier::NONE,
                None
            )
        }
    }

    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, _position: &Position) {
        emitter.write_bytecode(context, ApicaBytecode::VarConstCall);
        emitter.write_u32(context, self.id);
    }
}