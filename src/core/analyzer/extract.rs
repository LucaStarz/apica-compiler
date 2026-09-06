use crate::core::analyzer::analyzer::Analyzer;
use crate::core::context::compiler_context::CompilerContext;
use crate::nodes::compound::NodeCompound;
use crate::nodes::data::{NodeData, NodeDataContent};
use crate::nodes::global::NodeGlobalScope;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::diag::{Diagnostic, DiagnosticBag, DiagnosticKind};
use crate::utils::constants::errors;
use crate::utils::position::Position;
use apica_common::bytecodes::entrypoint::ApicaEntrypointBytecode;
use apica_common::bytecodes::specification::ApicaSpecificationBytecode;

pub fn analyze_and_extract(root: &mut NodeCompound, context: &mut CompilerContext) {
    let mut analyzer = Analyzer::new();
    
    root.analyze_root(&mut analyzer, context);
    analyzer.check_is_ok(context);

    extract_specifications(root, analyzer.id_check().id_count());
    extract_globals(root, &mut context.diagnostic_bag);
}

fn extract_specifications(root: &mut NodeCompound, id_count: u32) {
    let mutable_nodes = root.mut_nodes();

    if let Some(index) = mutable_nodes
        .iter()
        .position(|node| matches!(node.content(), NodeContent::Specs(_)))
    {
        let mut data_specs = mutable_nodes.remove(index);
        if let NodeContent::Specs(specs) = data_specs.mut_content() {
            specs.add_data_node(Node::new(
                NodeContent::Data(NodeData::new(
                    NodeDataContent::U32(id_count),
                    ApicaSpecificationBytecode::IdCount
                )),
                Position::new()
            ));
        }

        mutable_nodes.insert(0, data_specs);
    }
}

fn extract_globals(root: &mut NodeCompound, diagnostic_bag: &mut DiagnosticBag) {
    let mutable_nodes = root.mut_nodes();
    let mut extracted = Vec::new();

    let mut i = 0;
    while i < mutable_nodes.len() {
        match mutable_nodes[i].content() {
            NodeContent::Entrypoint(_) | NodeContent::Specs(_) | NodeContent::EndOfFile(_) => i += 1,
            _ => extracted.push(mutable_nodes.remove(i)),
        }
    }

    if extracted.is_empty() { return; }
    let entry_index = mutable_nodes.iter().position(|node| {
        matches!(node.content(), NodeContent::Entrypoint(entry) if *entry.bytecode() == ApicaEntrypointBytecode::Init)
    });

    if let Some(index) = entry_index && let Some(entry_node) = mutable_nodes.get_mut(index)
        && let NodeContent::Entrypoint(entry) = entry_node.mut_content()
        && let NodeContent::Compound(entry_compound) = entry.mut_body().mut_content() {
        entry_compound.mut_nodes().insert(
            0,
            Node::new(
                NodeContent::GlobalScope(NodeGlobalScope::new(Box::new(Node::new(
                    NodeContent::Compound(NodeCompound::new(extracted)),
                    Position::new(),
                )))),
                Position::new(),
            )
        );
    } else {
        diagnostic_bag.add(Diagnostic::simple_message(
            DiagnosticKind::Error,
            errors::ANL_ERROR_EXTRACT_GLOBALS.into(),
        ));
    }
}