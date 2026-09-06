use crate::core::analyzer::analyzer::Analyzer;
use crate::core::context::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
use crate::nodes::node::NodeTrait;
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::constants::errors;
use crate::utils::position::Position;
use apica_common::bytecodes::apica::ApicaBytecode;
use apica_common::bytecodes::types::ApicaTypeBytecode;
use crate::utils::info::analyze_info::AnalyzeInfo;
use crate::utils::modifiers::optimization::OptimizedResultModifier;

pub struct NodeTypeof {
    value_type: String,
    declared_type: ApicaTypeBytecode,
}

impl NodeTypeof {
    pub fn new(value_type: String) -> NodeTypeof {
        NodeTypeof { 
            value_type,
            declared_type: ApicaTypeBytecode::Null,
        }
    }
}

impl NodeTrait for NodeTypeof {
    fn show(&self, indent: &mut String, end: char) {
        print!("{}NodeTypeof<type: {}>{}", indent, self.value_type, end);
    }

    fn analyze(&mut self, _analyzer: &mut Analyzer, context: &mut CompilerContext, position: Position) -> AnalyzeInfo {
        match context.types.get(self.value_type.as_str()) { 
            Some(ty) => self.declared_type = ty.clone(),
            None => context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::TYC_ERROR_INCORRECT_TYPEOF.into(),
                position,
            )),
        }
        
        AnalyzeInfo::with_type(OptimizedResultModifier::TYPE | OptimizedResultModifier::LITERAL, self.declared_type.clone())
    }

    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, _position: &Position) {
        emitter.write_bytecode(context, ApicaBytecode::Literal);
        emitter.write_type_bytecode(context, ApicaTypeBytecode::Type);
        emitter.write_type_bytecode(context, self.declared_type);
    }
}