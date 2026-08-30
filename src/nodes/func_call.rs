use crate::core::emitter::Emitter;
use crate::core::optimizer::{Optimizer, OptimizerModifier};
use crate::nodes::node::{Node, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::constants::errors;
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;
use apica_common::bytecodes::apica::ApicaBytecode;
use apica_common::bytecodes::builtin_function::ApicaBuiltinFunctionBytecode;
use crate::core::analyzer::analyzer::Analyzer;
use crate::core::compiler_context::CompilerContext;
use crate::utils::modifiers::id::IdCheckerModifier;

pub struct NodeFunctionCall {
    name: String,
    parameters: Vec<Node>,
    bytecode: Option<ApicaBuiltinFunctionBytecode>
}

impl NodeFunctionCall {
    pub fn new(name: String, parameters: Vec<Node>) -> NodeFunctionCall {
        NodeFunctionCall { name, parameters, bytecode: None }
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

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, position: Position) {
        if analyzer.id_check().modifier().contains(IdCheckerModifier::BUILTIN) {
            let builtin_function = match context.functions.get(&self.name) {
                Some(builtin) => builtin.clone(),
                None => {
                    context.diagnostic_bag.add(Diagnostic::with_position(
                        DiagnosticKind::Error,
                        errors::ANL_ERROR_UNKNOWN_BUILTIN_FUNCTION_CALL.into(),
                        Position::copy(&position),
                    ));
                    return;
                }
            };
            self.bytecode = Some(builtin_function.bytecode().clone());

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
        }
        
        analyzer.id_check().remove_modifier(IdCheckerModifier::BUILTIN);
        for param in self.parameters.iter_mut() {
            param.analyze(analyzer, context, Position::copy(param.position()));
        }
    }

    fn optimize(&mut self, optimizer: &mut Optimizer, _position: Position) -> OptimizedResult {
        optimizer.remove_modifier(OptimizerModifier::BUILTIN);
        for param in self.parameters.iter_mut() {
            param.optimize(optimizer, Position::copy(param.position()));
        }

        OptimizedResult::new(
            OptimizedResultModifier::NONE,
            None
        )
    }

    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, position: &Position) {
        if let Some(bytecode) = &self.bytecode {
            emitter.write_bytecode(context, ApicaBytecode::BuiltinFuncCall);
            emitter.write_builtin_func_bytecode(context, *bytecode);

            emitter.write_u32(context, self.parameters.len() as u32);
            for param in self.parameters.iter() {
                param.emit(emitter, context, param.position());
            }

            emitter.write_bytecode(context, ApicaBytecode::EndOfBlock);
        } else {
            context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::EMT_ERROR_UNKNOWN_FUNCTION_CALL.into(),
                Position::copy(position),
            ));
        }
    }
}