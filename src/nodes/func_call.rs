use apica_common::bytecodes::apica::ApicaBytecode;
use crate::core::emitter::{Emitter, EmitterModifier};
use crate::core::id_gen::{IdGenerator, IdGeneratorModifier};
use crate::core::optimizer::{Optimizer, OptimizerModifier};
use crate::nodes::node::{Node, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::errors;
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;

pub struct NodeFunctionCall {
    name: String,
    parameters: Vec<Node>,
}

impl NodeFunctionCall {
    pub fn new(name: String, parameters: Vec<Node>) -> NodeFunctionCall {
        NodeFunctionCall { name, parameters }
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

    fn emit(&self, emitter: &mut Emitter, position: &Position) {
        if emitter.modifier().contains(EmitterModifier::BUILTIN) {
            let builtin_function = match emitter.builtin_functions().get(&self.name) {
                Some(builtin) => builtin.clone(),
                None => {
                    emitter.diagnostic_bag().add(Diagnostic::with_position(
                        DiagnosticKind::Error,
                        errors::EMT_ERROR_UNKNOWN_BUILTIN_FUNCTION_CALL.into(),
                        Position::copy(position),
                    ));
                    return;
                }
            };

            emitter.write_u64(ApicaBytecode::BuiltinFuncCall as u64);
            emitter.write_u64(builtin_function as u64);

            emitter.write_u64(self.parameters.len() as u64);
            emitter.remove_modifier(EmitterModifier::BUILTIN);
            for param in self.parameters.iter() {
                param.emit(emitter, param.position());
            }

            emitter.add_modifier(EmitterModifier::BUILTIN);
            emitter.write_u64(ApicaBytecode::EndOfBlock as u64);
        } else {
            emitter.diagnostic_bag().add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::EMT_ERROR_UNKNOWN_FUNCTION_CALL.into(),
                Position::copy(position),
            ));
        }
    }

    fn set_id(&mut self, id_gen: &mut IdGenerator, _position: Position) {
        let is_builtin = id_gen.modifier().contains(IdGeneratorModifier::BUILTIN);
        id_gen.remove_modifier(IdGeneratorModifier::BUILTIN);

        for param in self.parameters.iter_mut() {
            param.set_id(id_gen, Position::copy(param.position()));
        }

        if is_builtin {
            id_gen.add_modifier(IdGeneratorModifier::BUILTIN);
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
}