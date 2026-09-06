use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::constants::errors;
use crate::utils::position::Position;
use apica_common::bytecodes::apica::ApicaBytecode;
use apica_common::bytecodes::builtin_function::ApicaBuiltinFunctionBytecode;
use crate::core::analyzer::analyzer::Analyzer;
use crate::core::context::compiler_context::CompilerContext;
use crate::utils::info::analyze_info::AnalyzeInfo;
use crate::utils::modifiers::analyze::AnalyzerModifier;
use crate::utils::modifiers::optimization::OptimizedResultModifier;

pub struct NodeFunctionCall {
    name: String,
    parameters: Vec<Node>,
    bytecode: ApicaBuiltinFunctionBytecode
}

impl NodeFunctionCall {
    pub fn new(name: String, parameters: Vec<Node>) -> NodeFunctionCall {
        NodeFunctionCall { name, parameters, bytecode: ApicaBuiltinFunctionBytecode::QuitApp }
    }
}

impl NodeTrait for NodeFunctionCall {
    fn show(&self, indent: &mut String, end: char) {
        print!("{}NodeFunctionCall<name: {}>{}", indent, self.name, end);
        indent.push_str("  ");
        for p in self.parameters.iter() {
            p.show(indent, end);
        }

        indent.pop();
        indent.pop();
    }

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, position: Position) -> AnalyzeInfo {
        if analyzer.analyzer_modifier().contains(AnalyzerModifier::BUILTIN) {
            let builtin_function = match context.functions.get(self.name.as_str()) {
                Some(builtin) => builtin.clone(),
                None => {
                    context.diagnostic_bag.add(Diagnostic::with_position(
                        DiagnosticKind::Error,
                        errors::ANL_ERROR_UNKNOWN_BUILTIN_FUNCTION_CALL.into(),
                        Position::copy(&position),
                    ));
                    return AnalyzeInfo::new(OptimizedResultModifier::NONE);
                }
            };
            self.bytecode = builtin_function.bytecode().clone();

            let parameters_size = builtin_function.expected_parameters();
            if self.parameters.len() < parameters_size {
                context.diagnostic_bag.add(Diagnostic::with_position(
                    DiagnosticKind::Error,
                    format!("{}. Expected {}, but got {}", errors::ANL_ERROR_TOO_FEW_ARGUMENTS, parameters_size, self.parameters.len()),
                    position,
                ));
            } else if self.parameters.len() > parameters_size {
                let last_is_args = if let Some(last_param) = builtin_function.parameters().last() {
                    last_param.name().is_none()
                } else { false };

                if !last_is_args {
                    context.diagnostic_bag.add(Diagnostic::with_position(
                        DiagnosticKind::Error,
                        format!("{}. Expected {}, but got {}", errors::ANL_ERROR_TOO_MANY_ARGUMENTS, parameters_size, self.parameters.len()),
                        position,
                    ));
                }
            }

            analyzer.analyzer_modifier().remove(AnalyzerModifier::BUILTIN);
            for index in 0..self.parameters.len() {
                let param = self.parameters.get_mut(index).unwrap();
                let param_info = param.analyze(analyzer, context, Position::copy(param.position()));
                if let Some(expected_param) = builtin_function.parameters().get(index) {
                    if !param_info.associated_type().can_be_converted_to(*expected_param.param_type(), true) {
                        context.diagnostic_bag.add(Diagnostic::with_position(
                            DiagnosticKind::Error,
                            format!("{}. Expected {}, but got {}", errors::TYC_ERROR_INCORRECT_EXPRESSION_TYPE, expected_param.param_type().repr(), param_info.associated_type().repr()),
                            Position::copy(param.position()),
                        ));
                    }
                }
            }

            AnalyzeInfo::with_type(OptimizedResultModifier::NONE, builtin_function.return_type().clone())
        } else {
            context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::ANL_ERROR_USER_DEFINED_FUNCTION_CALL.into(),
                position,
            ));
            AnalyzeInfo::new(OptimizedResultModifier::NONE)
        }
    }

    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, _position: &Position) {
        emitter.write_bytecode(context, ApicaBytecode::BuiltinFuncCall);
        emitter.write_builtin_func_bytecode(context, self.bytecode);

        emitter.write_u32(context, self.parameters.len() as u32);
        for param in self.parameters.iter() {
            param.emit(emitter, context, param.position());
        }

        emitter.write_bytecode(context, ApicaBytecode::EndOfBlock);
    }
}