use apica_common::bytecodes::apica::ApicaBytecode;
use apica_common::values::u64::ValueU64;
use apica_common::values::value::{Value, ValueTrait};
use crate::core::emitter::{Emitter, EmitterModifier};
use crate::core::id_gen::{IdGenerator, IdGeneratorModifier};
use crate::core::optimizer::{Optimizer, OptimizerModifier};
use crate::nodes::literal::NodeLiteral;
use crate::nodes::node::{Node, NodeContent, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::errors;
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;

pub struct NodeVarConstCall {
    name: String,
    id: u64,
}

impl NodeVarConstCall {
    pub fn new(name: String) -> NodeVarConstCall {
        NodeVarConstCall { name, id: 0 }
    }
}

impl NodeTrait for NodeVarConstCall {
    fn show(&self, indent: &mut String, end: char) {
        print!("{}NodeVarConstCall<name: {}>{}", indent, self.name, end);
    }

    fn emit(&self, emitter: &mut Emitter, position: &Position) {
        if emitter.modifier().contains(EmitterModifier::BUILTIN) {
            match emitter.constants().get(&self.name) {
                Some(elt) => NodeLiteral::new(elt.copy()).emit(emitter, position),
                None => {
                    emitter.diagnostic_bag().add(Diagnostic::with_position(
                        DiagnosticKind::Error,
                        errors::EMT_ERROR_INCORRECT_VAR_CONST_BUILTIN.into(),
                        Position::copy(position),
                    ));
                    return;
                }
            };
        } else {
            emitter.write_u64(ApicaBytecode::VarConstCall as u64);
            emitter.write_u64(self.id);
        }
    }

    fn set_id(&mut self, id_gen: &mut IdGenerator, position: Position) {
        if id_gen.modifier().contains(IdGeneratorModifier::BUILTIN) { return; }

        match id_gen.get_id(&self.name) {
            Some(id) => {
                self.id = id;
            },

            None => {
                id_gen.diagnostic_bag().add(Diagnostic::with_position(
                    DiagnosticKind::Error,
                    errors::ANL_ERROR_UNDEFINED_VAR_CONST.into(),
                    position,
                ));
            }
        }
    }

    fn optimize(&mut self, optimizer: &mut Optimizer, position: Position) -> OptimizedResult {
        let is_builtin = optimizer.has_modifier(OptimizerModifier::BUILTIN);
        optimizer.remove_modifier(OptimizerModifier::BUILTIN);

        if is_builtin && let Some(builtin) = optimizer.constants().get(&self.name) {
            OptimizedResult::new(
                OptimizedResultModifier::LITERAL | OptimizedResultModifier::OPTIMIZED,
                Some(Node::new(
                    NodeContent::Literal(NodeLiteral::new(builtin.copy())),
                    position,
                ))
            )
        } else {
            OptimizedResult::new(
                OptimizedResultModifier::VAR_CONST_ACCESS,
                Some(Node::new(
                    NodeContent::Literal(NodeLiteral::new(Value::U64(ValueU64::with_value(self.id)))),
                    position,
                ))
            )
        }
    }
}