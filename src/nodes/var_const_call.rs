use crate::core::emitter::Emitter;
use crate::nodes::literal::NodeLiteral;
use crate::nodes::node::{Node, NodeContent, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::constants::errors;
use crate::utils::position::Position;
use apica_common::bytecodes::apica::ApicaBytecode;
use apica_common::values::value::ValueTrait;
use crate::core::analyzer::analyzer::Analyzer;
use crate::core::context::compiler_context::CompilerContext;
use crate::utils::info::analyze_info::AnalyzeInfo;
use crate::utils::modifiers::analyze::AnalyzerModifier;
use crate::utils::modifiers::optimization::OptimizedResultModifier;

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

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, position: Position) -> AnalyzeInfo {
        let analyzer_modifier = analyzer.analyzer_modifier().clone();
        if analyzer_modifier.contains(AnalyzerModifier::BUILTIN) {
            match context.constants.get(self.name.as_str()) { 
                Some(builtin) => AnalyzeInfo::with_data(
                    OptimizedResultModifier::VAR_CONST_CALL,
                    Node::new(NodeContent::Literal(NodeLiteral::new(builtin.copy())), position),
                    builtin.value_type(),
                ),
                
                None => {
                    context.diagnostic_bag.add(Diagnostic::with_position(
                        DiagnosticKind::Error,
                        errors::ANL_ERROR_INCORRECT_VAR_CONST_BUILTIN.into(),
                        position,
                    ));
                    AnalyzeInfo::new(OptimizedResultModifier::NONE)
                }
            }
        } else {
            match analyzer.id_check().get_id_info(&self.name, analyzer_modifier) {
                Some(id_info) => {
                    self.id = id_info.0;
                    self.is_const = id_info.1;
                    AnalyzeInfo::with_type(OptimizedResultModifier::VAR_CONST_CALL, id_info.2)
                },

                None => {
                    context.diagnostic_bag.add(Diagnostic::with_position(
                        DiagnosticKind::Error,
                        errors::IDG_ERROR_UNDEFINED_VAR_CONST.into(),
                        position,
                    ));
                    AnalyzeInfo::new(OptimizedResultModifier::NONE)
                }
            }
        }
    }

    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, _position: &Position) {
        emitter.write_bytecode(context, ApicaBytecode::VarConstCall);
        emitter.write_u32(context, self.id);
    }
}