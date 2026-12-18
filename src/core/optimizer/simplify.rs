//! Simplifications made once the whole program is analyzed, so that the warnings are about the
//! code as it is written, not about what these simplifications make of it:
//!
//! - a local `var` given a constant that nothing changes is replaced with the constant, and its
//!   declaration is left out once every use is;
//! - an assignment to a local `var` that nothing reads is left out (its value is still
//!   computed if that does something), and so is the declaration once every assignment is;
//! - the statements that both branches of an `if` end with are written once, after it;
//! - a `foreach` on a short range of constants, or a `repeat` of a constant count, whose body is
//!   small is written once per turn, its variable replaced with the value of the turn;
//! - an operation whose operands have become constants is computed;
//! - a call of a plain function whose arguments are known is replaced with its result, when the
//!   function only computes, quickly and without failing (see [`const_eval`]).

use std::collections::HashMap;
use apica_common::operations as ops;
use apica_common::results::Element;
use apica_common::values::Value;
use crate::core::analyzer::{Analyzer, effects};
use crate::core::optimizer::{const_eval, folding};
use crate::core::optimizer::const_eval::{ConstFunction, MAX_IMPLICIT_STEPS};
use crate::core::walk::{children_mut, contains, effective_mut, is_same};
use crate::nodes::calls::func_call::CompiledArg;
use crate::nodes::compound::NodeCompound;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::token::TokenKind;

pub struct Simplifier<'a> {
    pub functions: &'a HashMap<u16, ConstFunction>,
    /// Values of the local `var`s that nothing changes.
    pub unchanged: &'a HashMap<(usize, u32), Value>,
    /// Number of uses of each local `var` given a constant, found by the analyzer.
    pub uses: &'a HashMap<(usize, u32), usize>,
    /// Number of uses replaced so far, by the same key.
    replaced: HashMap<(usize, u32), usize>,
    /// Number of reads and of assignments (`x = value`) of each local `var`, by the same key.
    reads: HashMap<(usize, u32), usize>,
    writes: HashMap<(usize, u32), usize>,
    /// Number of assignments left out, by the same key.
    removed: HashMap<(usize, u32), usize>,
}

/// The key of the local `var` that `node` assigns, `x = value`, and the value.
fn assignment(node: &Node) -> Option<((usize, u32), &Node)> {
    let NodeContent::BinaryOp(op) = &node.effective().content else { return None };
    if op.operator != TokenKind::Equals {
        return None;
    }
    let NodeContent::VarConstCall(var) = &op.left.effective().content else { return None };
    Some((var.local_key?, op.right.as_deref()?))
}

impl<'a> Simplifier<'a> {
    pub fn new(
        functions: &'a HashMap<u16, ConstFunction>,
        unchanged: &'a HashMap<(usize, u32), Value>,
        uses: &'a HashMap<(usize, u32), usize>,
    ) -> Self {
        Self {
            functions,
            unchanged,
            uses,
            replaced: HashMap::new(),
            reads: HashMap::new(),
            writes: HashMap::new(),
            removed: HashMap::new(),
        }
    }

    /// Counts the reads and the assignments of the local `var`s in `node`.
    pub fn count_accesses(&mut self, node: &mut Node) {
        if let Some((key, _)) = assignment(node) {
            *self.writes.entry(key).or_default() += 1;
            if let NodeContent::BinaryOp(op) = &mut effective_mut(node).content
                && let Some(right) = op.right.as_deref_mut()
            {
                self.count_accesses(right);
            }
            return;
        }
        if let NodeContent::VarConstCall(var) = &node.effective().content
            && let Some(key) = var.local_key
        {
            *self.reads.entry(key).or_default() += 1;
        }
        children_mut(node, &mut |child| self.count_accesses(child));
    }

    fn is_never_read(&self, key: (usize, u32)) -> bool {
        self.reads.get(&key).copied().unwrap_or(0) == 0
    }

    /// Leaves out the assignments, written as statements, to the variables that nothing reads.
    pub fn remove_dead_stores(&mut self, node: &mut Node) {
        visit_statements(node, true, &mut |node, is_statement| {
            if is_statement
                && let Some((key, value)) = assignment(node)
                && self.is_never_read(key)
            {
                let value = Box::new(value.clone());
                node.info.optimized_result = Some(value);
                *self.removed.entry(key).or_default() += 1;
            }
        });
    }

    /// Simplifies `node` and what it contains.
    pub fn simplify(&mut self, node: &mut Node) {
        children_mut(node, &mut |child| self.simplify(child));
        if let Some(mut unrolled) = unrolled(node) {
            // The turns compute what depends on their variable.
            self.simplify(&mut unrolled);
            node.info.optimized_result = Some(Box::new(unrolled));
            return;
        }
        if let Some(value) = self.value_of(node)
            && folding::is_writable(&value)
        {
            let mut info = node.effective().info.clone();
            info.optimized_result = None;
            let position = node.position;
            folding::replace(&mut info, value, position);
            node.info.optimized_result = info.optimized_result;
        }
    }

    /// Leaves out the declarations of the variables whose every use was replaced, and of those
    /// that nothing reads once every assignment is left out.
    pub fn drop_declarations(&self, node: &mut Node) {
        children_mut(node, &mut |child| self.drop_declarations(child));
        let count = |map: &HashMap<(usize, u32), usize>, key| map.get(&key).copied().unwrap_or(0);
        if let NodeContent::VarConstDecl(decl) = &mut node.content
            && let Some(key) = decl.local_key
        {
            let is_replaced = self.unchanged.contains_key(&key) && count(&self.replaced, key) == count(self.uses, key);
            let is_dead = self.is_never_read(key)
                && count(&self.removed, key) == count(&self.writes, key)
                && decl.expression.as_deref().is_none_or(effects::is_inert);
            if is_replaced || is_dead {
                decl.is_used = false;
            }
        }
    }

    /// The constant that the code emitted for `node` gives, if it is now known.
    fn value_of(&mut self, node: &Node) -> Option<Value> {
        let target = node.effective();
        let literal = |node: &Node| match &node.effective().content {
            NodeContent::Literal(literal) if node.info.coerce_to.is_none() => Some(literal.value.clone()),
            _ => None,
        };
        match &target.content {
            NodeContent::VarConstCall(var) => {
                let key = var.local_key?;
                let value = self.unchanged.get(&key)?.clone();
                *self.replaced.entry(key).or_default() += 1;
                Some(value)
            }
            NodeContent::UnaryOp(unary) => {
                let operand = Element::init(literal(&unary.operand)?);
                let result = match unary.operator {
                    TokenKind::Bang => ops::logical_not(&operand),
                    TokenKind::Tilde => ops::bitwise_not(&operand),
                    TokenKind::Minus => ops::subtract(&Element::init(Value::Integer(Some(0))), &operand),
                    _ => return None,
                };
                result.ok().map(|element| element.value)
            }
            NodeContent::BinaryOp(binary) => {
                if Analyzer::is_assignment_operator(binary.operator) {
                    return None;
                }
                let left = literal(&binary.left)?;
                let right = literal(binary.right.as_deref()?)?;
                Analyzer::evaluate_binary(binary.operator, &left, &right)?.ok()
            }
            NodeContent::FunctionCall(call) => {
                if call.callee.is_some() || call.is_method || call.is_error_constructor {
                    return None;
                }
                let index = call.func_index.filter(|index| self.functions.contains_key(index))?;
                let arguments = call.compiled_args.as_deref().and_then(const_eval::known_arguments)?;
                const_eval::call(self.functions, index, arguments, MAX_IMPLICIT_STEPS).ok()
            }
            _ => None,
        }
    }
}

/// Statements of a branch, when it is a block whose every statement can run.
fn branch_statements(body: &Node) -> Option<&[Node]> {
    match &body.content {
        NodeContent::Compound(compound) if compound.unreachable_from.is_none() && body.info.optimized_result.is_none() => {
            Some(&compound.nodes)
        }
        _ => None,
    }
}

/// Number of statements that both branches of `node`, an `if` with an `else`, end with and that
/// can be written after it: they declare nothing and use nothing the branches declare.
fn common_tail(node: &Node) -> usize {
    let NodeContent::IfElse(if_else) = &node.content else { return 0 };
    if node.info.optimized_result.is_some() || if_else.condition.known_truth().is_some() {
        return 0;
    }
    let Some(else_body) = if_else.else_body.as_deref() else { return 0 };
    let (Some(first), Some(second)) = (branch_statements(&if_else.if_body), branch_statements(else_body)) else {
        return 0;
    };
    let declared = |statements: &[Node]| -> Vec<String> {
        statements
            .iter()
            .filter_map(|statement| match &statement.content {
                NodeContent::VarConstDecl(decl) => Some(decl.name.clone()),
                _ => None,
            })
            .collect()
    };
    let names: Vec<String> = declared(first).into_iter().chain(declared(second)).collect();
    let uses_declared = |statement: &Node| {
        contains(statement, &mut |node| {
            matches!(&node.content, NodeContent::VarConstCall(var) if names.contains(&var.name))
        })
    };
    let mut count = 0;
    // Each branch keeps at least one statement: a branch emptied would be an `if` to rewrite.
    while count + 1 < first.len().min(second.len()) {
        let (a, b) = (&first[first.len() - 1 - count], &second[second.len() - 1 - count]);
        if matches!(a.content, NodeContent::VarConstDecl(_)) || !is_same(a, b) || uses_declared(a) {
            break;
        }
        count += 1;
    }
    count
}

/// Writes once, after each `if` of `compound`, the statements that both its branches end with.
pub fn merge_branch_tails(compound: &mut NodeCompound) {
    let mut index = 0;
    while index < compound.nodes.len() {
        let count = common_tail(&compound.nodes[index]);
        if count > 0
            && let NodeContent::IfElse(if_else) = &mut compound.nodes[index].content
            && let NodeContent::Compound(first) = &mut if_else.if_body.content
        {
            let tail = first.nodes.split_off(first.nodes.len() - count);
            if let Some(NodeContent::Compound(second)) = if_else.else_body.as_deref_mut().map(|body| &mut body.content) {
                second.nodes.truncate(second.nodes.len() - count);
            }
            compound.nodes.splice(index + 1..index + 1, tail);
            if let Some(unreachable) = compound.unreachable_from.as_mut()
                && *unreachable > index
            {
                *unreachable += count;
            }
        }
        index += 1;
    }
}

/// Applies [`merge_branch_tails`] to every block of `node`.
pub fn merge_all_branch_tails(node: &mut Node) {
    children_mut(node, &mut merge_all_branch_tails);
    if let NodeContent::Compound(compound) = &mut effective_mut(node).content {
        merge_branch_tails(compound);
    }
}

/// Most turns of a loop written once per turn.
const MAX_UNROLLED_TURNS: u64 = 8;
/// Most nodes of the code a loop written once per turn gives.
const MAX_UNROLLED_NODES: usize = 64;

/// The constant value of a bound of a range, as an `i128`, and whether it is an `int`.
fn bound(node: &Node) -> Option<(i128, bool)> {
    if node.info.coerce_to.is_some() {
        return None;
    }
    match &node.effective().content {
        NodeContent::Literal(literal) => match literal.value {
            Value::Integer(Some(value)) => Some((i128::from(value), true)),
            Value::UnsignedInteger(Some(value)) => Some((i128::from(value), false)),
            _ => None,
        },
        _ => None,
    }
}

/// The turns of `node`, a `foreach` on a short range of constants whose body is small, each one
/// written with the value of its variable; the body is copied as it is, so the variables it
/// declares keep their block.
fn unrolled(node: &Node) -> Option<Node> {
    let target = node.effective();
    let NodeContent::Foreach(lp) = &target.content else { return None };
    let [variable] = lp.variables.as_slice() else { return None };
    let (start, start_signed) = bound(&lp.collection)?;
    let (end, end_signed) = bound(lp.range_end.as_deref()?)?;
    let turns = u64::try_from(end - start).ok().filter(|turns| (1..=MAX_UNROLLED_TURNS).contains(turns))?;
    if crate::core::optimizer::inline::count_nodes(&lp.body) * turns as usize > MAX_UNROLLED_NODES {
        return None;
    }
    // `break` and `continue` need the loop; a lambda or a declaration could name another
    // variable with the same name.
    let is_unsure = contains(&lp.body, &mut |node| match &node.content {
        NodeContent::Break | NodeContent::Continue | NodeContent::Lambda(_) => true,
        // `&i` needs a variable.
        NodeContent::UnaryOp(op) => op.operator == TokenKind::Ampersand,
        NodeContent::VarConstDecl(decl) => decl.name == variable.name,
        NodeContent::Foreach(inner) => inner.variables.iter().any(|v| v.name == variable.name),
        NodeContent::TryCatch(t) => t.catches.iter().any(|c| c.catch_var.as_deref() == Some(variable.name.as_str())),
        _ => false,
    });
    if is_unsure {
        return None;
    }
    let is_signed = start_signed || end_signed;
    // A block that declares nothing needs no block of its own.
    let is_flat = match &lp.body.content {
        NodeContent::Compound(block) => {
            block.unreachable_from.is_none()
                && lp.body.info.optimized_result.is_none()
                && !block.nodes.iter().any(|statement| matches!(statement.content, NodeContent::VarConstDecl(_)))
        }
        _ => false,
    };
    let mut turns = Vec::new();
    for counter in start..end {
        let value = if is_signed { Value::Integer(Some(counter as i64)) } else { Value::UnsignedInteger(Some(counter as u64)) };
        let mut body = (*lp.body).clone();
        replace_variable(&mut body, &variable.name, &value);
        match body.content {
            NodeContent::Compound(block) if is_flat => turns.extend(block.nodes),
            _ => turns.push(body),
        }
    }
    let compound = NodeCompound { nodes: turns, unreachable_from: None };
    Some(Node::create(NodeContent::Compound(compound), target.position))
}

/// Replaces in `node` the uses of the variable `name` with `value`.
fn replace_variable(node: &mut Node, name: &str, value: &Value) {
    children_mut(node, &mut |child| replace_variable(child, name, value));
    if let NodeContent::VarConstCall(var) = &node.effective().content
        && var.name == name
        && var.function.is_none()
    {
        let mut info = node.effective().info.clone();
        info.optimized_result = None;
        let position = node.position;
        folding::replace(&mut info, value.clone(), position);
        node.info.optimized_result = info.optimized_result;
    }
}

/// Calls `visit` on `node` and every node in it, children first, telling whether each one is
/// written as a statement (its value, if it has one, is not used).
pub fn visit_statements(node: &mut Node, is_statement: bool, visit: &mut dyn FnMut(&mut Node, bool)) {
    match &mut effective_mut(node).content {
        NodeContent::Compound(compound) => {
            compound.nodes.iter_mut().for_each(|statement| visit_statements(statement, true, visit));
        }
        NodeContent::IfElse(n) => {
            visit_statements(&mut n.condition, false, visit);
            visit_statements(&mut n.if_body, true, visit);
            n.else_body.iter_mut().for_each(|body| visit_statements(body, true, visit));
        }
        NodeContent::While(n) => {
            visit_statements(&mut n.condition, false, visit);
            visit_statements(&mut n.body, true, visit);
        }
        NodeContent::For(n) => {
            n.init.iter_mut().for_each(|init| visit_statements(init, true, visit));
            visit_statements(&mut n.condition, false, visit);
            visit_statements(&mut n.body, true, visit);
            n.end.iter_mut().for_each(|end| visit_statements(end, true, visit));
        }
        NodeContent::Foreach(n) => {
            visit_statements(&mut n.collection, false, visit);
            n.range_end.iter_mut().for_each(|end| visit_statements(end, false, visit));
            visit_statements(&mut n.body, true, visit);
        }
        NodeContent::Switch(n) => {
            visit_statements(&mut n.value, false, visit);
            for case in &mut n.cases {
                case.values.iter_mut().for_each(|value| visit_statements(value, false, visit));
                visit_statements(&mut case.body, true, visit);
            }
            n.default_body.iter_mut().for_each(|body| visit_statements(body, true, visit));
        }
        _ => children_mut(node, &mut |child| visit_statements(child, false, visit)),
    }
    visit(node, is_statement);
}

/// A function whose only call can be replaced with its body.
struct SingleCallFunction {
    module: usize,
    params: Vec<String>,
    body: Node,
}

/// Replaces the only call of a function, written as a statement in the file that declares it,
/// with the body of the function: its parameters become variables given the arguments. The
/// function must not `return` (the body then simply ends), nor be a method or take a variadic
/// parameter. The function, called nowhere else, is then not emitted.
pub fn inline_single_calls(roots: &mut [&mut NodeCompound]) {
    let mut candidates: HashMap<u16, SingleCallFunction> = HashMap::new();
    for (module, root) in roots.iter().enumerate() {
        for node in &root.nodes {
            let NodeContent::FunctionDecl(decl) = &node.content else { continue };
            let returns = contains(&decl.body, &mut |node| matches!(node.content, NodeContent::Return(_)));
            if decl.member.is_none() && !decl.params.iter().any(|param| param.is_variadic) && !returns {
                let params = decl.params.iter().map(|param| param.name.clone()).collect();
                candidates.insert(decl.func_index, SingleCallFunction { module, params, body: (*decl.body).clone() });
            }
        }
    }
    // Calls of each function; one used as a value can be called from anywhere.
    let mut calls: HashMap<u16, usize> = HashMap::new();
    for root in roots.iter_mut() {
        for node in &mut root.nodes {
            count_calls(node, &mut calls);
        }
    }
    candidates.retain(|index, _| calls.get(index) == Some(&1));
    for (module, root) in roots.iter_mut().enumerate() {
        for node in &mut root.nodes {
            visit_statements(node, true, &mut |node, is_statement| {
                if is_statement && let Some(body) = inlined_body(node, module, &candidates) {
                    node.info.optimized_result = Some(Box::new(body));
                }
            });
        }
    }
}

fn count_calls(node: &mut Node, calls: &mut HashMap<u16, usize>) {
    children_mut(node, &mut |child| count_calls(child, calls));
    match &node.effective().content {
        NodeContent::FunctionCall(call) if call.callee.is_none() => {
            if let Some(index) = call.func_index {
                let count = calls.entry(index).or_default();
                *count = count.saturating_add(1);
            }
        }
        NodeContent::VarConstCall(var) => {
            if let Some((index, _)) = var.function {
                calls.insert(index, usize::MAX);
            }
        }
        _ => {}
    }
}

/// The block that replaces `node`, the statement calling a function of `candidates`.
fn inlined_body(node: &Node, module: usize, candidates: &HashMap<u16, SingleCallFunction>) -> Option<Node> {
    use crate::nodes::declarations::var_const_decl::NodeVarConstDeclaration;
    let target = node.effective();
    let NodeContent::FunctionCall(call) = &target.content else { return None };
    if call.callee.is_some() || call.is_method || call.is_error_constructor || node.info.coerce_to.is_some() {
        return None;
    }
    let function = candidates.get(&call.func_index?).filter(|function| function.module == module)?;
    let args = call.compiled_args.as_deref()?;
    let mut statements = Vec::with_capacity(args.len() + 1);
    for (position, (name, arg)) in function.params.iter().zip(args).enumerate() {
        let (CompiledArg::Single(value) | CompiledArg::Default(value)) = arg else { return None };
        // A parameter declared before would hide what the argument names.
        let declared = &function.params[..position];
        let names_param = contains(value, &mut |node| {
            matches!(&node.content, NodeContent::VarConstCall(var) if declared.contains(&var.name))
        });
        if names_param {
            return None;
        }
        let decl = NodeVarConstDeclaration {
            is_const: false,
            name: name.clone(),
            value_type: None,
            expression: Some(value.clone()),
            is_used: true,
            local_key: None,
            is_exported: false,
            member: None,
        };
        statements.push(Node::create(NodeContent::VarConstDecl(decl), value.position));
    }
    statements.push(function.body.clone());
    Some(Node::create(NodeContent::Compound(NodeCompound { nodes: statements, unreachable_from: None }), target.position))
}
