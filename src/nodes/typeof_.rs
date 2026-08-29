use apica_common::bytecodes::apica::ApicaBytecode;
use apica_common::bytecodes::types::ApicaTypeBytecode;
use crate::core::emitter::Emitter;
use crate::core::id_gen::IdGenerator;
use crate::core::optimizer::Optimizer;
use crate::nodes::node::NodeTrait;
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::errors;
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;

pub struct NodeTypeof {
    value_type: String,
}

impl NodeTypeof {
    pub fn new(value_type: String) -> NodeTypeof {
        NodeTypeof { value_type }
    }
}

impl NodeTrait for NodeTypeof {
    fn show(&self, indent: &mut String, end: char) {
        print!("{}NodeTypeof<type: {}>{}", indent, self.value_type, end);
    }

    fn emit(&self, emitter: &mut Emitter, position: &Position) {
        let declared_type = match emitter.types().get(&self.value_type) {
            Some(ty) => ty.clone(),
            None => {
                emitter.diagnostic_bag().add(Diagnostic::with_position(
                    DiagnosticKind::Error,
                    errors::EMT_ERROR_INCORRECT_TYPEOF.into(),
                    Position::copy(position),
                ));
                return;
            }
        };

        emitter.write_bytecode(ApicaBytecode::Literal);
        emitter.write_type_bytecode(ApicaTypeBytecode::Type);
        emitter.write_type_bytecode(declared_type);
    }

    fn set_id(&mut self, _id_gen: &mut IdGenerator, _position: Position) {

    }

    fn optimize(&mut self, _optimizer: &mut Optimizer, _position: Position) -> OptimizedResult {
        OptimizedResult::new(
            OptimizedResultModifier::NONE,
            None
        )
    }
}