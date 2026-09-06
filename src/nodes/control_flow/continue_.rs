use apica_common::bytecodes::apica::ApicaBytecode;
use crate::core::analyzer::analyzer::Analyzer;
use crate::core::context::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
use crate::nodes::node::NodeTrait;
use crate::utils::info::analyze_info::AnalyzeInfo;
use crate::utils::modifiers::optimization::OptimizedResultModifier;
use crate::utils::position::Position;

pub struct NodeContinue {
    
}

impl NodeContinue {
    pub fn new() -> NodeContinue {
        NodeContinue {}
    }
}

impl NodeTrait for NodeContinue {
    fn show(&self, indent: &mut String, end: char) {
        print!("{}NodeContinue<>{}", indent, end);
    }

    fn analyze(&mut self, _analyzer: &mut Analyzer, _context: &mut CompilerContext, _position: Position) -> AnalyzeInfo {
        AnalyzeInfo::new(OptimizedResultModifier::ALWAYS_NULL)
    }

    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, _position: &Position) {
        emitter.write_bytecode(context, ApicaBytecode::Continue);
    }
}