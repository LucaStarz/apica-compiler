use crate::core::analyzer::analyzer::Analyzer;
use crate::core::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
use crate::core::optimizer::Optimizer;
use crate::nodes::node::NodeTrait;
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::constants::errors;
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;
use apica_common::bytecodes::apica::ApicaBytecode;
use apica_common::bytecodes::types::ApicaTypeBytecode;

pub struct NodeTypeof {
    value_type: String,
    declared: ApicaTypeBytecode,
}

impl NodeTypeof {
    pub fn new(value_type: String) -> NodeTypeof {
        NodeTypeof { 
            value_type,
            declared: ApicaTypeBytecode::Null,
        }
    }
}

impl NodeTrait for NodeTypeof {
    fn show(&self, indent: &mut String, end: char) {
        print!("{}NodeTypeof<type: {}>{}", indent, self.value_type, end);
    }

    fn analyze(&mut self, _analyzer: &mut Analyzer, context: &mut CompilerContext, position: Position) {
        self.declared = match context.types.get(&self.value_type) { 
            Some(ty) => ty.clone(),
            None => {
                context.diagnostic_bag.add(Diagnostic::with_position(
                    DiagnosticKind::Error,
                    errors::TYC_ERROR_INCORRECT_TYPEOF.into(),
                    position,
                ));
                return;
            }
        }
    }

    fn optimize(&mut self, _optimizer: &mut Optimizer, _position: Position) -> OptimizedResult {
        OptimizedResult::new(
            OptimizedResultModifier::NONE,
            None
        )
    }

    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, _position: &Position) {
        emitter.write_bytecode(context, ApicaBytecode::Literal);
        emitter.write_type_bytecode(context, ApicaTypeBytecode::Type);
        emitter.write_type_bytecode(context, self.declared);
    }
}