use crate::core::analyzer::analyzer::Analyzer;
use crate::core::context::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
use crate::nodes::node::NodeTrait;
use crate::utils::info::analyze_info::AnalyzeInfo;
use crate::utils::modifiers::optimization::OptimizedResultModifier;
use crate::utils::position::Position;

pub struct NodeEndOfFile {
    
}

impl NodeEndOfFile {
    pub fn new() -> NodeEndOfFile {
        NodeEndOfFile {}
    }
}

impl NodeTrait for NodeEndOfFile {
    fn show(&self, indent: &mut String, end: char) {
        print!("{}NodeEndOfFile<>{}", indent, end);
    }

    fn analyze(&mut self, _analyzer: &mut Analyzer, _context: &mut CompilerContext, _position: Position) -> AnalyzeInfo {
        AnalyzeInfo::new(OptimizedResultModifier::NONE)
    }

    fn emit(&self, _emitter: &mut Emitter, _context: &mut CompilerContext, _position: &Position) {

    }
}