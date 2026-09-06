use crate::core::analyzer::analyzer::Analyzer;
use crate::core::context::compiler_context::CompilerContext;
use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticKind};
use crate::utils::constants::errors;
use crate::utils::position::Position;
use apica_common::bytecodes::specification::ApicaSpecificationBytecode;
use crate::utils::info::analyze_info::AnalyzeInfo;
use crate::utils::modifiers::optimization::OptimizedResultModifier;

pub struct NodeDataSpecifications {
    data_nodes: Vec<Node>,
}

impl NodeDataSpecifications {
    pub fn new(data_nodes: Vec<Node>) -> NodeDataSpecifications {
        NodeDataSpecifications { data_nodes }
    }

    pub fn data_nodes(&self) -> &Vec<Node> {
        &self.data_nodes
    }

    pub fn add_data_node(&mut self, data: Node) {
        self.data_nodes.push(data);
    }
}

impl NodeTrait for NodeDataSpecifications {
    fn show(&self, indent: &mut String, end: char) {
        print!("{}NodeDataSpecifications<>{}", indent, end);
        indent.push_str("  ");
        for node in self.data_nodes.iter() {
            node.show(indent, end);
        }

        indent.pop();
        indent.pop();
    }

    fn analyze(&mut self, analyzer: &mut Analyzer, context: &mut CompilerContext, position: Position) -> AnalyzeInfo {
        if !analyzer.is_main_scope {
            context.diagnostic_bag.add(Diagnostic::with_position(
                DiagnosticKind::Error,
                errors::SPC_ERROR_OUT_OF_MAIN_SCOPE.into(),
                position,
            ));
        }
        
        analyzer.spec_check().detect_specs();
        for data in self.data_nodes.iter_mut() {
            data.analyze(analyzer, context, Position::copy(data.position()));
        }
        
        AnalyzeInfo::new(OptimizedResultModifier::NONE)
    }

    fn emit(&self, emitter: &mut Emitter, context: &mut CompilerContext, _position: &Position) {
        for data in self.data_nodes.iter() {
            data.emit(emitter, context, data.position());
        }

        emitter.write_spec_bytecode(context, ApicaSpecificationBytecode::EndOfSpecification);
    }
}