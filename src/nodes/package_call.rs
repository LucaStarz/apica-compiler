use crate::core::emitter::{Emitter, EmitterModifier};
use crate::core::id_gen::{IdGenerator, IdGeneratorModifier};
use crate::core::optimizer::{Optimizer, OptimizerModifier};
use crate::nodes::node::{Node, NodeTrait};
use crate::utils::{constants, errors};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::optimized::OptimizedResult;
use crate::utils::position::Position;

pub struct NodePackageCall {
    name: String,
    contained: Box<Node>,
}

impl NodePackageCall {
    pub fn new(name: String, contained: Box<Node>) -> NodePackageCall {
        NodePackageCall { name, contained }
    }
}

impl NodeTrait for NodePackageCall {
    fn show(&self, indent: &mut String, end: char) {
        print!("{}NodePackageCall<name: {}>{}", indent, self.name, end);
        indent.push_str("  ");
        self.contained.show(indent, end);

        indent.pop();
        indent.pop();
    }

    fn emit(&self, emitter: &mut Emitter, position: &Position) {
        if self.name == constants::BUILTIN_PACKAGE {
            emitter.add_modifier(EmitterModifier::BUILTIN);
            self.contained.emit(emitter, self.contained.position());
            emitter.remove_modifier(EmitterModifier::BUILTIN);
        } else {
            emitter.diagnostic_bag().add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::EMT_ERROR_USER_DEFINED_PACKAGE.into(),
                Position::copy(position),
            ));
        }
    }

    fn set_id(&mut self, id_gen: &mut IdGenerator, _position: Position) {
        if self.name == constants::BUILTIN_PACKAGE {
            id_gen.add_modifier(IdGeneratorModifier::BUILTIN);
            self.contained.set_id(id_gen, Position::copy(self.contained.position()));
            id_gen.remove_modifier(IdGeneratorModifier::BUILTIN);
        } else {
            self.contained.set_id(id_gen, Position::copy(self.contained.position()));
        }
    }

    fn optimize(&mut self, optimizer: &mut Optimizer, _position: Position) -> OptimizedResult {
        optimizer.add_modifier(OptimizerModifier::BUILTIN);
        self.contained.optimize(optimizer, Position::copy(self.contained.position()))
    }
}