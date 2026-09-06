use crate::core::analyzer::analyzer::Analyzer;
use crate::core::context::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::constants::errors;
use crate::utils::position::Position;
use apica_common::bytecodes::apica::ApicaBytecode;
use apica_common::bytecodes::entrypoint::ApicaEntrypointBytecode;
use crate::utils::info::analyze_info::AnalyzeInfo;
use crate::utils::modifiers::analyze::AnalyzerModifier;
use crate::utils::modifiers::optimization::OptimizedResultModifier;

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

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, position: Position) -> AnalyzeInfo {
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
        
        analyzer.analyzer_modifier().insert(AnalyzerModifier::IGNORE_COMPOUND);
        let mut body_info = self.body.analyze(analyzer, context, Position::copy(self.body.position()));
        analyzer.analyzer_modifier().remove(AnalyzerModifier::IGNORE_COMPOUND);
        
        if let Some(optimized) = body_info.take_optimized_result() {
            self.body = Box::new(optimized);
        }
        
        AnalyzeInfo::new(OptimizedResultModifier::NONE)
    }

    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, _position: &Position) {
        emitter.write_bytecode(context, ApicaBytecode::Entrypoint);
        emitter.write_entrypoint_bytecode(context, self.bytecode);

        self.body.emit(emitter, context, self.body.position());
    }
}