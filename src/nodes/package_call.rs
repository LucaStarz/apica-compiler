use crate::core::analyzer::analyzer::Analyzer;
use crate::core::context::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeTrait};
use crate::utils::position::Position;
use crate::utils::constants::constants;
use crate::utils::info::analyze_info::AnalyzeInfo;
use crate::utils::modifiers::analyze::AnalyzerModifier;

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

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, _position: Position) -> AnalyzeInfo {
        if self.name == constants::BUILTIN_PACKAGE {
            analyzer.analyzer_modifier().insert(AnalyzerModifier::BUILTIN);
            let contained_info = self.contained.analyze(analyzer, context, Position::copy(self.contained.position()));
            analyzer.analyzer_modifier().remove(AnalyzerModifier::BUILTIN);
            
            contained_info
        } else {
            self.contained.analyze(analyzer, context, Position::copy(self.contained.position()))
        }
    }

    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, position: &Position) {
        self.contained.emit(emitter, context, position);
    }
}