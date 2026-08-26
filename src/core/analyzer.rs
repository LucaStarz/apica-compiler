use apica_common::bytecodes::entrypoint::ApicaEntrypointBytecode;
use apica_common::bytecodes::specification::ApicaSpecificationBytecode;
use crate::core::compiler_context::CompilerContext;
use crate::core::id_gen::IdGenerator;
use crate::nodes::compound::NodeCompound;
use crate::nodes::data::{NodeData, NodeDataContent};
use crate::nodes::global::NodeGlobalScope;
use crate::nodes::node::{Node, NodeContent, NodeTrait};
use crate::utils::diag::{Diagnostic, DiagnosticBag, DiagnosticKind};
use crate::utils::errors;
use crate::utils::position::Position;

pub fn analyze_node_tree(root: &mut NodeCompound, context: &mut CompilerContext) {
    let mut result = check_entrypoints(root, &mut context.diagnostic_bag);
    result |= check_specifications(root, &mut context.diagnostic_bag);

    let id_count = set_ids(root, context);
    if !result { return; }

    extract_specifications(root, id_count);
    extract_globals(root, &mut context.diagnostic_bag);
}

fn check_entrypoints(root: &mut NodeCompound, diagnostic_bag: &mut DiagnosticBag) -> bool {
    let mut entry_init: u8 = 0;
    let mut entry_update: u8 = 0;
    let mut entry_quit: u8 = 0;
    let mut success: bool = true;

    for node in root.nodes().iter() {
        if let NodeContent::Entrypoint(entry) = node.content() {
            match entry.bytecode() {
                ApicaEntrypointBytecode::Init => entry_init = if entry_init == 0 { 1 } else { 2 },
                ApicaEntrypointBytecode::Update => entry_update = if entry_update == 0 { 1 } else { 2 },
                ApicaEntrypointBytecode::Quit => entry_quit = if entry_quit == 0 { 1 } else { 2 },
                _ => {},
            }
        }
    }

    if entry_init != 1 {
        success = false;
        diagnostic_bag.add(Diagnostic::simple_message(
            DiagnosticKind::Error,
            errors::ANL_ERROR_NO_UNIQUE_INIT.into(),
        ));
    }

    if entry_update != 1 {
        success = false;
        diagnostic_bag.add(Diagnostic::simple_message(
            DiagnosticKind::Error,
            errors::ANL_ERROR_NO_UNIQUE_UPDATE.into(),
        ));
    }

    if entry_quit != 1 {
        success = false;
        diagnostic_bag.add(Diagnostic::simple_message(
            DiagnosticKind::Error,
            errors::ANL_ERROR_NO_UNIQUE_QUIT.into(),
        ));
    }

    success
}

fn check_specifications(root: &mut NodeCompound, diagnostic_bag: &mut DiagnosticBag) -> bool {
    let mut spec_title: bool = false;
    let mut spec_id: bool = false;
    let mut spec_version: bool = false;
    let mut success: bool = true;

    let node_specs = root.nodes().iter()
        .filter_map(|node| {
            if let NodeContent::Specs(specs) = node.content() {
                Some(specs)
            } else {
                None
            }
        }).collect::<Vec<_>>();

    if node_specs.len() != 1 {
        diagnostic_bag.add(Diagnostic::simple_message(
            DiagnosticKind::Error,
            errors::ANL_ERROR_NO_SPECIFICATIONS.into(),
        ));
        return false;
    }

    for spec in node_specs[0].data_nodes().iter() {
        if let NodeContent::Data(data) = spec.content() {
            match data.bytecode() {
                ApicaSpecificationBytecode::Title => spec_title = true,
                ApicaSpecificationBytecode::Id => spec_id = true,
                ApicaSpecificationBytecode::Version => spec_version = true,
                _ => {},
            }
        }
    }

    if !spec_title {
        diagnostic_bag.add(Diagnostic::simple_message(
            DiagnosticKind::Error,
            errors::ANL_ERROR_NO_TITLE_SPECIFICATION.into(),
        ));
        success = false;
    }

    if !spec_id {
        diagnostic_bag.add(Diagnostic::simple_message(
            DiagnosticKind::Error,
            errors::ANL_ERROR_NO_ID_SPECIFICATION.into(),
        ));
        success = false;
    }

    if !spec_version {
        diagnostic_bag.add(Diagnostic::simple_message(
            DiagnosticKind::Error,
            errors::ANL_ERROR_NO_VERSION_SPECIFICATION.into(),
        ));
        success = false;
    }

    success
}

fn extract_specifications(root: &mut NodeCompound, id_count: u64) {
    let mutable_nodes = root.mut_nodes();

    if let Some(index) = mutable_nodes
        .iter()
        .position(|node| matches!(node.content(), NodeContent::Specs(_)))
    {
        let mut data_specs = mutable_nodes.remove(index);
        if let NodeContent::Specs(specs) = data_specs.mut_content() {
            specs.add_data_node(Node::new(
                NodeContent::Data(NodeData::new(
                    NodeDataContent::U64(id_count),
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

fn set_ids(root: &mut NodeCompound, context: &mut CompilerContext) -> u64 {
    let mut id_gen = IdGenerator::new(context);
    root.set_id(&mut id_gen, Position::new());
    id_gen.id_count()
}