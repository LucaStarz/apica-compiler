//! References to constants: they can be read, not used to modify the constant.
//!
//! Like the methods that modify their instance, the functions that modify what a parameter
//! refers to are found from their bodies, then from the functions they give it to.

use std::collections::{HashMap, HashSet};
use apica_common::bytecodes::TypeBytecode;
use crate::core::walk::{live_children, modified_place, place_root};
use crate::nodes::calls::func_call::{CompiledArg, NodeFunctionCall};
use crate::nodes::declarations::func_decl::NodeFunctionDeclaration;
use crate::nodes::declarations::structure::display_name;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::position::Position;
use crate::utils::token::TokenKind;

/// `&constant` in the source.
#[derive(Debug, Clone)]
pub struct ConstantReference {
    pub module: usize,
    pub position: Position,
    pub name: String,
}

/// An error to report in a file.
pub struct ReferenceError {
    pub module: usize,
    pub position: Position,
    pub message: String,
}

/// Parameter of a function: the number of the function, then the index of the parameter.
type Parameter = (u16, usize);

#[derive(Default)]
struct Parameters {
    /// Those whose target can be modified, or whose reference is kept somewhere.
    modified: HashSet<Parameter>,
    /// Those given as they are to other functions.
    given_to: HashMap<Parameter, Vec<Parameter>>,
}

/// Checks every `&constant` of the program, made of the `roots` of its files.
pub fn check(
    roots: &[&[Node]],
    references: &[ConstantReference],
    mutating_methods: &HashSet<String>,
) -> Vec<ReferenceError> {
    if references.is_empty() {
        return Vec::new();
    }
    let functions: Vec<&NodeFunctionDeclaration> = roots
        .iter()
        .flat_map(|nodes| nodes.iter())
        .filter_map(|node| match &node.content {
            NodeContent::FunctionDecl(decl) => Some(decl),
            _ => None,
        })
        .collect();
    let modified = modified_parameters(&functions, mutating_methods);

    let mut errors = Vec::new();
    for (module, nodes) in roots.iter().enumerate() {
        let names: HashMap<Position, &str> =
            references.iter().filter(|r| r.module == module).map(|r| (r.position, r.name.as_str())).collect();
        if names.is_empty() {
            continue;
        }
        let mut check = ReferenceCheck { module, names, functions: &functions, modified: &modified, errors: &mut errors };
        nodes.iter().for_each(|node| check.visit(node));
    }
    errors
}

struct ReferenceCheck<'c> {
    module: usize,
    names: HashMap<Position, &'c str>,
    functions: &'c [&'c NodeFunctionDeclaration],
    modified: &'c HashSet<Parameter>,
    errors: &'c mut Vec<ReferenceError>,
}

impl ReferenceCheck<'_> {
    fn constant(&self, node: &Node) -> Option<String> {
        let is_reference = matches!(&node.content, NodeContent::UnaryOp(op) if op.operator == TokenKind::Ampersand);
        self.names.get(&node.position).filter(|_| is_reference).map(|name| name.to_string())
    }

    fn report(&mut self, position: Position, message: String) {
        self.errors.push(ReferenceError { module: self.module, position, message });
    }

    fn visit(&mut self, node: &Node) {
        if let Some(name) = self.constant(node) {
            self.report(
                node.position,
                format!(
                    "The reference to the constant `{name}` could be used to modify it: it can only be given to a \
                     function that does not"
                ),
            );
            return;
        }
        let target = node.effective();
        match &target.content {
            // The values of the default parameters belong to the file of the function.
            NodeContent::FunctionCall(call) if call.func_index.is_some() && call.callee.is_none() => {
                for (function, index, arg) in arguments(call) {
                    let Some(name) = self.constant(arg) else {
                        self.visit(arg);
                        continue;
                    };
                    if self.modified.contains(&(function, index)) {
                        let parameter = self
                            .functions
                            .iter()
                            .find(|decl| decl.func_index == function)
                            .and_then(|decl| decl.params.get(index))
                            .map_or("", |param| &param.name);
                        self.report(
                            arg.position,
                            format!(
                                "`{}` can modify its parameter `{parameter}`: it cannot be given a reference to the \
                                 constant `{name}`",
                                display_name(&call.name)
                            ),
                        );
                    }
                }
                return;
            }
            // Reading `*&constant`, or giving it to a builtin function.
            NodeContent::UnaryOp(op) if op.operator == TokenKind::Star && self.constant(&op.operand).is_some() => return,
            NodeContent::Parameter(parameter) if self.constant(&parameter.expression).is_some() => return,
            // Reported by the loop itself.
            NodeContent::Foreach(foreach) if self.constant(&foreach.collection).is_some() => {
                self.visit(&foreach.body);
                return;
            }
            _ => {}
        }
        let mut children = Vec::new();
        live_children(target, &mut |child| children.push(child));
        children.into_iter().for_each(|child| self.visit(child));
    }
}

/// The arguments written in a call to a function of the program, and the parameters that
/// receive them.
fn arguments(call: &NodeFunctionCall) -> impl Iterator<Item = (u16, usize, &Node)> {
    let function = call.func_index.unwrap_or_default();
    // The parameter of each argument: a spread one gives several.
    let firsts = call.compiled_args.iter().flatten().scan(0, |next, arg| {
        let first = *next;
        *next += arg.count();
        Some(first)
    });
    call.compiled_args.iter().flatten().zip(firsts).flat_map(move |(arg, first)| {
        let values: Vec<(usize, &Node)> = match arg {
            CompiledArg::Single(value) => vec![(first, &**value)],
            CompiledArg::Default(_) => Vec::new(),
            CompiledArg::Variadic { items, .. } => items.iter().map(|item| (first, item)).collect(),
            CompiledArg::Spread { list, types } => (first..first + types.len()).map(|index| (index, &**list)).collect(),
        };
        values.into_iter().map(move |(index, value)| (function, index, value))
    })
}

fn modified_parameters(
    functions: &[&NodeFunctionDeclaration],
    mutating_methods: &HashSet<String>,
) -> HashSet<Parameter> {
    let mut parameters = Parameters::default();
    for decl in functions {
        let names = decl.params.iter().enumerate().map(|(index, p)| (p.name.clone(), index)).collect();
        let mut scan = ParameterScan { function: decl.func_index, names, mutating_methods, parameters: &mut parameters };
        scan.visit(&decl.body);
    }
    let Parameters { mut modified, given_to } = parameters;
    loop {
        let before = modified.len();
        for (parameter, receivers) in &given_to {
            if receivers.iter().any(|receiver| modified.contains(receiver)) {
                modified.insert(*parameter);
            }
        }
        if modified.len() == before {
            return modified;
        }
    }
}

struct ParameterScan<'s> {
    function: u16,
    /// Names that refer to (a part of) the target of a parameter, and its index.
    names: HashMap<String, usize>,
    mutating_methods: &'s HashSet<String>,
    parameters: &'s mut Parameters,
}

impl ParameterScan<'_> {
    /// The parameter that holds the place `node`.
    fn parameter(&self, node: &Node) -> Option<usize> {
        place_root(node).and_then(|(name, _)| self.names.get(name).copied())
    }

    /// The parameter that the value of `node` gives a way to modify: `r`, `&r.x`, `r.reference`.
    fn given(&self, node: &Node) -> Option<usize> {
        match &node.content {
            NodeContent::UnaryOp(op) if op.operator == TokenKind::Ampersand => self.parameter(&op.operand),
            _ => {
                let kind = node.effective().info.associated_type.kind;
                self.parameter(node).filter(|_| matches!(kind, TypeBytecode::Reference | TypeBytecode::Any))
            }
        }
    }

    fn modify(&mut self, index: Option<usize>) {
        if let Some(index) = index {
            self.parameters.modified.insert((self.function, index));
        }
    }

    fn visit(&mut self, node: &Node) {
        let target = node.effective();
        if let Some(place) = modified_place(target) {
            self.modify(self.parameter(place));
        }
        match &target.content {
            NodeContent::FunctionCall(call) if call.func_index.is_some() && call.callee.is_none() => {
                for (function, index, arg) in arguments(call) {
                    match self.given(arg) {
                        Some(parameter) => self
                            .parameters
                            .given_to
                            .entry((self.function, parameter))
                            .or_default()
                            .push((function, index)),
                        None => self.visit(arg),
                    }
                }
                return;
            }
            // Kept, returned, or given to unknown code.
            NodeContent::VarConstDecl(decl) => {
                self.modify(decl.expression.as_deref().and_then(|value| self.given(value)));
            }
            NodeContent::Return(n) => self.modify(n.expression.as_deref().and_then(|value| self.given(value))),
            NodeContent::ListLiteral(list) => list.items.iter().for_each(|item| self.modify(self.given(item))),
            NodeContent::DictLiteral(dict) => {
                dict.entries.iter().for_each(|(_, value)| self.modify(self.given(value)));
            }
            NodeContent::TernaryOp(op) => {
                self.modify(self.given(&op.true_expression));
                self.modify(self.given(&op.false_expression));
            }
            NodeContent::FunctionCall(call) => {
                // A function value.
                for arg in call.compiled_args.iter().flatten() {
                    if let CompiledArg::Single(value) | CompiledArg::Spread { list: value, .. } = arg {
                        self.modify(self.given(value));
                    }
                }
            }
            NodeContent::BinaryOp(op) => {
                if let Some(call) = op.method_call()
                    && let NodeContent::FunctionCall(call) = &call.content
                    && self.mutating_methods.contains(&call.name)
                {
                    self.modify(self.parameter(&op.left));
                }
                let keeps_right = op.operator == TokenKind::Equals || op.operator == TokenKind::QuestionQuestion;
                if let Some(right) = op.right.as_deref().filter(|_| keeps_right) {
                    self.modify(self.given(right));
                }
                if op.operator == TokenKind::QuestionQuestion || op.operator == TokenKind::As {
                    let is_reference = matches!(
                        target.info.associated_type.kind,
                        TypeBytecode::Reference | TypeBytecode::Any
                    );
                    self.modify(self.given(&op.left).filter(|_| is_reference));
                }
                // `list.push(r)`, `list.map(…)`
                if let (Some(_), Some(NodeContent::FunctionCall(call))) =
                    (op.place_method(), op.right.as_deref().map(|right| &right.content))
                {
                    for parameter in &call.parameters {
                        if let NodeContent::Parameter(parameter) = &parameter.content {
                            self.modify(self.given(&parameter.expression));
                        }
                    }
                }
            }
            // Over a reference, the items are references to the elements.
            NodeContent::Foreach(foreach) => {
                if let (Some(parameter), Some(item)) = (self.given(&foreach.collection), foreach.variables.last()) {
                    self.names.insert(item.name.clone(), parameter);
                }
            }
            _ => {}
        }
        let mut children = Vec::new();
        live_children(target, &mut |child| children.push(child));
        children.into_iter().for_each(|child| self.visit(child));
    }
}
