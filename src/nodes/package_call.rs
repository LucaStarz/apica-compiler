use crate::core::analyzer::analyzer::Analyzer;
use crate::core::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
use crate::core::optimizer::{Optimizer, OptimizerModifier};
use crate::nodes::node::{Node, NodeTrait};
use crate::utils::optimized::OptimizedResult;
use crate::utils::position::Position;
use crate::utils::constants::constants;
use crate::utils::modifiers::id::IdCheckerModifier;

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

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, _position: Position) {
        if self.name == constants::BUILTIN_PACKAGE {
            analyzer.id_check().add_modifier(IdCheckerModifier::BUILTIN);
            self.contained.analyze(analyzer, context, Position::copy(self.contained.position()));
            analyzer.id_check().remove_modifier(IdCheckerModifier::BUILTIN);
        } else {
            self.contained.analyze(analyzer, context, Position::copy(self.contained.position()));
        }
    }

    fn optimize(&mut self, optimizer: &mut Optimizer, _position: Position) -> OptimizedResult {
        optimizer.add_modifier(OptimizerModifier::BUILTIN);
        self.contained.optimize(optimizer, Position::copy(self.contained.position()))
    }

    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, position: &Position) {
        self.contained.emit(emitter, context, position);
    }
}