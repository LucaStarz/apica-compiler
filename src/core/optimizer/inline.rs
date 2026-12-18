//! Functions small enough to be copied where they are called, and the functions left to emit.

use std::collections::{HashMap, HashSet};
use apica_common::bytecodes::TypeBytecode;
use crate::core::analyzer::effects;
use crate::core::walk::{contains, live_children, single_statement};
use crate::nodes::compound::NodeCompound;
use crate::nodes::declarations::func_decl::NodeFunctionDeclaration;
use crate::nodes::declarations::structure::MemberKind;
use crate::nodes::node::{Node, NodeContent};

/// Number of nodes of the largest expression copied.
const MAX_INLINED_NODES: usize = 12;

/// The expression that a call to `decl` can be replaced with: the function is only
/// `return expression`, and the expression can neither throw, which the stack trace would show
/// without the function, nor call another function.
pub fn inlined_expression(decl: &NodeFunctionDeclaration) -> Option<&Node> {
    if decl.member.as_ref().is_some_and(|member| member.kind == MemberKind::Constructor)
        || decl.params.iter().any(|param| param.is_variadic)
    {
        return None;
    }
    let NodeContent::Compound(_) = &decl.body.content else {
        return None;
    };
    let NodeContent::Return(statement) = &single_statement(&decl.body)?.content else {
        return None;
    };
    let value = statement.expression.as_deref()?;
    let kind = value.effective().info.associated_type.kind;
    // A function value or a list would be built again at each call.
    let is_simple = !matches!(
        kind,
        TypeBytecode::Function | TypeBytecode::List | TypeBytecode::Dict | TypeBytecode::Reference | TypeBytecode::Any
    );
    let names_function = |node: &Node| matches!(&node.content, NodeContent::VarConstCall(call) if call.function.is_some());
    (is_simple
        && effects::is_inert(value)
        && count_nodes(value) <= MAX_INLINED_NODES
        && !contains(value, &mut |node| names_function(node) || matches!(node.content, NodeContent::Lambda(_))))
    .then_some(value)
}

pub fn count_nodes(node: &Node) -> usize {
    let mut count = 1;
    live_children(node, &mut |child| count += count_nodes(child));
    count
}

/// Numbers of the functions to emit: those that the entrypoints and the globals of the program
/// reach, without the code that never runs nor the calls replaced by their expression.
pub fn reachable_functions(roots: &[&NodeCompound]) -> HashSet<u16> {
    let mut functions: HashMap<u16, &NodeFunctionDeclaration> = HashMap::new();
    let mut inlined = HashSet::new();
    let nodes = || roots.iter().flat_map(|root| &root.nodes);
    for node in nodes() {
        if let NodeContent::FunctionDecl(decl) = &node.content {
            functions.insert(decl.func_index, decl);
            if inlined_expression(decl).is_some() {
                inlined.insert(decl.func_index);
            }
        }
    }

    let mut queue = Vec::new();
    for node in nodes() {
        match &node.content {
            NodeContent::FunctionDecl(_) => {}
            NodeContent::Entrypoint(entry) => collect(&entry.body, &inlined, &mut queue),
            _ => collect(node, &HashSet::new(), &mut queue),
        }
    }
    let mut reached = HashSet::new();
    while let Some(index) = queue.pop() {
        if reached.insert(index)
            && let Some(decl) = functions.get(&index)
        {
            let node = decl.member.as_ref().and_then(|member| member.instance.as_ref());
            let defaults = node.iter().flat_map(|layout| &layout.fields).filter_map(|(_, value)| value.as_ref());
            defaults.for_each(|value| collect(value, &inlined, &mut queue));
            collect(&decl.body, &inlined, &mut queue);
        }
    }
    reached
}

/// Adds the functions that `node` uses to `found`, except the calls to those of `inlined`.
fn collect(node: &Node, inlined: &HashSet<u16>, found: &mut Vec<u16>) {
    let target = node.effective();
    match &target.content {
        NodeContent::FunctionCall(call) if call.callee.is_none() => {
            found.extend(call.func_index.filter(|index| !inlined.contains(index)));
        }
        NodeContent::VarConstCall(call) => found.extend(call.function.as_ref().map(|(index, _)| *index)),
        // The initial value of a global is not emitted like the code around it.
        NodeContent::GlobalScope(global) => {
            collect(&global.contained, &HashSet::new(), found);
            return;
        }
        _ => {}
    }
    live_children(target, &mut |child| collect(child, inlined, found));
}
