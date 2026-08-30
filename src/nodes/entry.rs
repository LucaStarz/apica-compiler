use crate::core::analyzer::analyzer::Analyzer;
use crate::core::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
use crate::core::optimizer::{Optimizer, OptimizerModifier};
use crate::nodes::node::{Node, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::constants::errors;
use crate::utils::optimized::{OptimizedResult, OptimizedResultModifier};
use crate::utils::position::Position;
use apica_common::bytecodes::apica::ApicaBytecode;
use apica_common::bytecodes::entrypoint::ApicaEntrypointBytecode;

pub struct NodeEntrypoint {
    body: Box<Node>,
    bytecode: ApicaEntrypointBytecode,
}

impl NodeEntrypoint {
    pub fn new(body: Box<Node>, bytecode: ApicaEntrypointBytecode) -> NodeEntrypoint {
        NodeEntrypoint { body, bytecode }
    }

    pub fn bytecode(&self) -> &ApicaEntrypointBytecode {
        &self.bytecode
    }

    pub fn mut_body(&mut self) -> &mut Node {
        &mut self.body
    }
}

impl NodeTrait for NodeEntrypoint {
    fn show(&self, indent: &mut String, end: char) {
        print!("{}NodeEntrypoint<entry: {:?}>{}", indent, self.bytecode, end);
        indent.push_str("  ");
        self.body.show(indent, end);
        
        indent.pop();
        indent.pop();
    }

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, position: Position) {
        if !analyzer.is_main_scope {
            context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::EPC_ERROR_OUT_OF_MAIN_SCOPE.into(),
                position,
            ));
        }
        
        match self.bytecode { 
            ApicaEntrypointBytecode::Init => analyzer.entry_check().detect_init(),
            ApicaEntrypointBytecode::Update => analyzer.entry_check().detect_update(),
            ApicaEntrypointBytecode::Quit => analyzer.entry_check().detect_quit(),
        }
        
        self.body.analyze(analyzer, context, Position::copy(self.body.position()));
    }

    fn optimize(&mut self, optimizer: &mut Optimizer, _position: Position) -> OptimizedResult {
        optimizer.add_modifier(OptimizerModifier::IGNORE_COMPOUND);
        let optimized_body = self.body.optimize(optimizer, Position::copy(self.body.position()));
        if optimized_body.modifier.contains(OptimizedResultModifier::OPTIMIZED) {
            self.body = Box::new(optimized_body.optimized.unwrap());
        }

        OptimizedResult::new(
            OptimizedResultModifier::NONE,
            None
        )
    }

    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, _position: &Position) {
        emitter.write_bytecode(context, ApicaBytecode::Entrypoint);
        emitter.write_entrypoint_bytecode(context, self.bytecode);

        self.body.emit(emitter, context, self.body.position());
    }
}