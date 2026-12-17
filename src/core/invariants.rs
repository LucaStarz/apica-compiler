//! What each turn of a loop computes again although it never changes: the constant lists and
//! dicts, and the expressions whose variables the loop does not modify. Also what a statement
//! computes several times, once is enough.

use std::collections::{HashMap, HashSet};
use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use crate::core::analyzer::Analyzer;
use crate::core::effects;
use crate::core::emitter::{Emitter, HoistedValue};
use crate::core::walk::{live_children, modified_place, place_root};
use crate::nodes::declarations::structure::THIS_NAME;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::constants::lookup_builtin_method;
use crate::utils::token::TokenKind;

/// What the code of a loop can change.
#[derive(Default)]
pub struct LoopWrites<'n> {
    /// Variables assigned, or modified through one of their elements or attributes.
    modified: HashSet<&'n str>,
    /// Variables declared inside the loop: new ones at each turn.
    declared: HashSet<&'n str>,
    /// Whether the loop runs code of the program that is written elsewhere.
    calls: bool,
    /// Whether the loop modifies what a reference designates.
    through_reference: bool,
}

impl<'n> LoopWrites<'n> {
    pub fn of(parts: &[&'n Node]) -> Self {
        let mut writes = Self::default();
        parts.iter().for_each(|part| writes.add(part));
        writes
    }

    fn add(&mut self, node: &'n Node) {
        let target = node.effective();
        if let Some(place) = modified_place(target) {
            match place_root(place) {
                Some((name, through_reference)) => {
                    self.modified.insert(name);
                    self.through_reference |= through_reference;
                }
                None => self.through_reference = true,
            }
        }
        match &target.content {
            NodeContent::VarConstDecl(decl) => {
                self.declared.insert(&decl.name);
            }
            NodeContent::Foreach(node) => {
                self.declared.extend(node.variables.iter().map(|variable| variable.name.as_str()));
            }
            NodeContent::TryCatch(node) => {
                self.declared.extend(node.catches.iter().filter_map(|clause| clause.catch_var.as_deref()));
            }
            // It only sees the globals, which it modifies when something calls it.
            NodeContent::Lambda(_) => return,
            NodeContent::FunctionCall(call) if !call.is_error_constructor => self.calls = true,
            NodeContent::BinaryOp(op) if matches!(op.operator, TokenKind::Dot | TokenKind::QuestionDot) => {
                if let Some(NodeContent::FunctionCall(call)) = op.right.as_deref().map(|right| &right.content)
                    && call.callee.is_none()
                    && !call.is_method
                    && let Some(method) = lookup_builtin_method(&call.name)
                {
                    self.calls |= method.bytecode.takes_function();
                    self.add(&op.left);
                    call.parameters.iter().for_each(|parameter| self.add(parameter));
                    return;
                }
            }
            _ => {}
        }
        live_children(target, &mut |child| self.add(child));
    }
}

/// Number of operations of an expression worth keeping is at least one: a variable or a constant
/// alone is already as cheap to read as the hidden variable that would replace it.
fn is_operation(node: &Node) -> bool {
    match &node.content {
        NodeContent::BinaryOp(_) | NodeContent::UnaryOp(_) | NodeContent::TernaryOp(_) => true,
        NodeContent::PackageCall(call) => call.builtin_id.is_some(),
        _ => false,
    }
}

/// Whether a value of `node` is copied for nothing more than a number is.
fn is_scalar(node: &Node) -> bool {
    matches!(
        node.info.associated_type.kind,
        TypeBytecode::Int
            | TypeBytecode::UnsignedInt
            | TypeBytecode::Float
            | TypeBytecode::Bool
            | TypeBytecode::Char
            | TypeBytecode::String
    )
}

impl<'a> Emitter<'a> {
    /// Computes, before a loop made of `parts`, what each of its turns would compute again: see
    /// the module. Loading a list copies it, so the loop can modify what it gets. Returns what
    /// [`Self::end_hoisting`] needs.
    pub fn hoist_constants(&mut self, parts: &[&Node]) -> Result<usize, InternalError> {
        let outer = self.hoisted.len();
        // The variables of the globals are never given back.
        if self.is_global_scope {
            return Ok(outer);
        }
        let writes = LoopWrites::of(parts);
        let mut values = Vec::new();
        parts.iter().for_each(|part| self.collect_invariants(part, &writes, &mut values));
        for value in values {
            let Some(key) = self.value_key(value).filter(|key| !self.hoisted.iter().any(|h| h.key == *key)) else {
                continue;
            };
            value.emit_value(self)?;
            let entry = self.store_temporary()?;
            self.hoisted.push(HoistedValue { key, entry });
        }
        Ok(outer)
    }

    /// Computes once, before `statement`, the expressions that it computes several times, when
    /// that costs less: they cannot fail, the statement always computes them and changes nothing
    /// they read. Returns what [`Self::end_hoisting`] needs.
    pub fn hoist_common(&mut self, statement: &Node) -> Result<usize, InternalError> {
        let outer = self.hoisted.len();
        let target = statement.effective();
        // The loops compute theirs before them; the globals are never given back.
        if self.is_global_scope
            || matches!(
                target.content,
                NodeContent::While(_)
                    | NodeContent::For(_)
                    | NodeContent::Foreach(_)
                    | NodeContent::Compound(_)
                    | NodeContent::FunctionDecl(_)
                    | NodeContent::Entrypoint(_)
                    | NodeContent::TryCatch(_)
            )
        {
            return Ok(outer);
        }
        let writes = LoopWrites::of(&[target]);
        let mut always = Vec::new();
        self.collect_invariants(target, &writes, &mut always);
        if always.is_empty() {
            return Ok(outer);
        }
        let mut counts: HashMap<String, usize> = HashMap::new();
        self.count_operations(target, &mut counts);
        for value in always {
            let Some(key) = self.value_key(value).filter(|key| !self.hoisted.iter().any(|h| h.key == *key)) else {
                continue;
            };
            let (uses, cost) = (counts.get(&key).copied().unwrap_or(0), operation_cost(value));
            // Computed `uses` times, or once, stored, then loaded `uses` times.
            if uses * cost <= cost + 1 + uses {
                continue;
            }
            value.emit_value(self)?;
            let entry = self.store_temporary()?;
            self.hoisted.push(HoistedValue { key, entry });
        }
        Ok(outer)
    }

    /// Counts the operations of `node`, by what they compute.
    fn count_operations(&self, node: &Node, counts: &mut HashMap<String, usize>) {
        let target = node.effective();
        if is_operation(target)
            && let Some(key) = self.value_key(target)
        {
            *counts.entry(key).or_default() += 1;
        }
        live_children(target, &mut |child| self.count_operations(child, counts));
    }

    pub fn end_hoisting(&mut self, outer: usize) {
        self.hoisted.truncate(outer);
    }

    /// The hidden variable that holds the value of `node`, computed before a loop.
    pub fn hoisted_entry(&self, node: &Node) -> Option<crate::core::emitter::VariableEntry> {
        if self.hoisted.is_empty() || !(is_operation(node) || is_constant_collection(node)) {
            return None;
        }
        let key = self.value_key(node)?;
        self.hoisted.iter().find(|h| h.key == key).map(|h| h.entry)
    }

    /// Loads the value of `node` if it is computed before a loop. `false` otherwise.
    pub fn load_hoisted(&mut self, node: &Node) -> Result<bool, InternalError> {
        let Some(entry) = self.hoisted_entry(node) else {
            return Ok(false);
        };
        self.write_op(ApicaBytecode::LoadVar)?;
        self.write_u16(entry.slot)?;
        Ok(true)
    }

    /// What `node` computes; inside a loop, the same key means the same value. `None` for what
    /// is not only made of constants, variables and operations that cannot fail. The conversion
    /// of `node` itself is not part of it.
    fn value_key(&self, node: &Node) -> Option<String> {
        let target = node.effective();
        let converted = |child: &Node| Some((self.value_key(child)?, format!("{:?}", child.info.coerce_to)));
        Some(match &target.content {
            NodeContent::Literal(literal) => format!("{:?}", literal.value),
            NodeContent::ListLiteral(_) | NodeContent::DictLiteral(_) => constant_key(target)?,
            NodeContent::VarConstCall(call) if call.function.is_none() => {
                let entry = self.find_variable(&call.name)?;
                format!("{}{}", if entry.is_global { 'g' } else { 'l' }, entry.slot)
            }
            NodeContent::UnaryOp(op) => format!("{:?}{:?}", op.operator, converted(&op.operand)?),
            NodeContent::TernaryOp(op) => format!(
                "?{:?}{:?}{:?}",
                converted(&op.condition)?,
                converted(&op.true_expression)?,
                converted(&op.false_expression)?
            ),
            NodeContent::BinaryOp(op) => {
                let left = converted(&op.left)?;
                if let Some(field) = op.field_index {
                    return Some(format!("field{field}{left:?}"));
                }
                let right = op.right.as_deref()?;
                if op.operator == TokenKind::Dot {
                    let name = match &right.content {
                        NodeContent::VarConstCall(property) => &property.name,
                        NodeContent::FunctionCall(call) if call.parameters.is_empty() && !call.is_method => &call.name,
                        _ => return None,
                    };
                    return Some(format!(".{name}{left:?}"));
                }
                format!("{:?}{left:?}{:?}", op.operator, converted(right)?)
            }
            NodeContent::PackageCall(call) => {
                let NodeContent::FunctionCall(function) = &call.next.content else {
                    return None;
                };
                let arguments: Option<Vec<_>> = function.parameters.iter().map(converted).collect();
                format!("{:?}{:?}", call.builtin_id?, arguments?)
            }
            NodeContent::Parameter(parameter) => format!("{:?}", converted(&parameter.expression)?),
            _ => return None,
        })
    }

    /// Adds to `found` what each turn of a loop computes again: the parts of the branches that a
    /// turn may not take are left out.
    fn collect_invariants<'n>(&self, node: &'n Node, writes: &LoopWrites, found: &mut Vec<&'n Node>) {
        let target = node.effective();
        let mut visit = |child: &'n Node| self.collect_invariants(child, writes, found);
        match &target.content {
            NodeContent::ListLiteral(list) if list.items.is_empty() => {}
            NodeContent::DictLiteral(dict) if dict.entries.is_empty() => {}
            NodeContent::ListLiteral(_) | NodeContent::DictLiteral(_) if constant_key(target).is_some() => {
                found.push(target);
            }
            _ if is_operation(target) && is_scalar(target) && self.is_invariant(target, writes) => found.push(target),
            NodeContent::IfElse(n) if n.condition.known_truth().is_none() => visit(&n.condition),
            NodeContent::Switch(n) => visit(&n.value),
            NodeContent::TernaryOp(n) => visit(&n.condition),
            NodeContent::BinaryOp(n)
                if matches!(
                    n.operator,
                    TokenKind::AmpersandAmpersand
                        | TokenKind::PipePipe
                        | TokenKind::QuestionQuestion
                        | TokenKind::QuestionDot
                ) =>
            {
                visit(&n.left);
            }
            NodeContent::TryCatch(n) => visit(&n.try_body),
            NodeContent::Lambda(_) => {}
            NodeContent::VarConstDecl(decl) if !decl.is_used => {}
            _ if effects::is_useless_statement(target) => {}
            _ => live_children(target, &mut visit),
        }
    }

    /// Whether `node` gives the same value at each turn of a loop that does `writes`, and can be
    /// computed before it.
    fn is_invariant(&self, node: &Node, writes: &LoopWrites) -> bool {
        effects::is_inert(node) && self.reads_only_invariants(node, writes)
    }

    fn reads_only_invariants(&self, node: &Node, writes: &LoopWrites) -> bool {
        // Only this conversion never fails.
        if node.info.coerce_to.as_ref().is_some_and(|target| target.kind != TypeBytecode::Float) {
            return false;
        }
        let target = node.effective();
        match &target.content {
            NodeContent::Literal(_) => true,
            NodeContent::VarConstCall(call) if call.function.is_none() => {
                target.info.associated_type.kind != TypeBytecode::Reference && self.is_unchanged(&call.name, writes)
            }
            NodeContent::UnaryOp(op) => {
                !matches!(op.operator, TokenKind::Ampersand | TokenKind::Star)
                    && self.reads_only_invariants(&op.operand, writes)
            }
            NodeContent::TernaryOp(op) => [&op.condition, &op.true_expression, &op.false_expression]
                .iter()
                .all(|child| self.reads_only_invariants(child, writes)),
            NodeContent::BinaryOp(op) if op.field_index.is_some() => self.is_attribute_unchanged(target, writes),
            NodeContent::BinaryOp(op) => {
                !Analyzer::is_assignment_operator(op.operator)
                    && self.reads_only_invariants(&op.left, writes)
                    && op.right.as_deref().is_some_and(|right| {
                        op.operator == TokenKind::Dot || self.reads_only_invariants(right, writes)
                    })
            }
            NodeContent::PackageCall(call) => match &call.next.content {
                NodeContent::FunctionCall(function) => {
                    function.parameters.iter().all(|parameter| self.reads_only_invariants(parameter, writes))
                }
                _ => false,
            },
            NodeContent::Parameter(parameter) => self.reads_only_invariants(&parameter.expression, writes),
            _ => false,
        }
    }

    /// Whether the loop leaves the variable `name` as it is.
    fn is_unchanged(&self, name: &str, writes: &LoopWrites) -> bool {
        let Some(entry) = self.find_variable(name) else {
            return false;
        };
        if writes.modified.contains(name) || writes.declared.contains(name) {
            return false;
        }
        // A reference can change it from anywhere, a function can change a global.
        !self.is_referenced(name) && (!entry.is_global || !writes.calls || self.is_constant_global(name))
    }

    /// Whether the loop leaves the attribute `node` as it is: one of `this`, or of a variable.
    fn is_attribute_unchanged(&self, node: &Node, writes: &LoopWrites) -> bool {
        if writes.calls || writes.through_reference {
            return false;
        }
        let Some((name, through_reference)) = place_root(node) else {
            return false;
        };
        if !through_reference {
            return is_attribute_of_variable(node) && self.is_unchanged(name, writes);
        }
        // `this` designates a variable of the code that calls the method: never a local of it.
        let is_global = |name: &&str| {
            !writes.declared.contains(name) && self.find_variable(name).is_none_or(|entry| entry.is_global)
        };
        name == THIS_NAME && is_attribute_of_variable(node) && !writes.modified.iter().any(is_global)
    }
}

/// Whether `node` is `variable.a.b`, without any index nor reference after the variable.
fn is_attribute_of_variable(node: &Node) -> bool {
    match &node.content {
        NodeContent::BinaryOp(op) => {
            op.field_index.is_some()
                && node.info.associated_type.kind != TypeBytecode::Reference
                && is_attribute_of_variable(&op.left)
        }
        NodeContent::VarConstCall(_) => true,
        _ => false,
    }
}

fn is_constant_collection(node: &Node) -> bool {
    matches!(node.content, NodeContent::ListLiteral(_) | NodeContent::DictLiteral(_))
}

/// Contents of a list or dict literal made of constants only; the same key means the same
/// value. `None` for anything else. The conversion of `node` itself is not part of it.
fn constant_key(node: &Node) -> Option<String> {
    let converted = |item: &Node| Some((constant_key(item)?, format!("{:?}", item.info.coerce_to)));
    Some(match &node.effective().content {
        NodeContent::Literal(literal) => format!("{:?}", literal.value),
        NodeContent::ListLiteral(list) => {
            let items: Option<Vec<_>> = list.items.iter().map(converted).collect();
            format!("{:?}{:?}", list.element_type, items?)
        }
        NodeContent::DictLiteral(dict) => {
            let entries: Option<Vec<_>> =
                dict.entries.iter().map(|(key, value)| Some((converted(key)?, converted(value)?))).collect();
            format!("{:?}{:?}{:?}", dict.key_type, dict.value_type, entries?)
        }
        _ => return None,
    })
}

/// Rough number of instructions that computing `node` runs: the variables and the constants are
/// read by the instructions that use them, a call costs more.
fn operation_cost(node: &Node) -> usize {
    let target = node.effective();
    let own = match &target.content {
        NodeContent::Literal(_) | NodeContent::VarConstCall(_) | NodeContent::Parameter(_) => 0,
        NodeContent::PackageCall(_) => 4,
        NodeContent::BinaryOp(op)
            if op.field_index.is_none()
                && op.operator == TokenKind::Dot
                && matches!(op.right.as_deref().map(|right| &right.content), Some(NodeContent::FunctionCall(_))) =>
        {
            4
        }
        _ => 1,
    };
    let mut total = own;
    live_children(target, &mut |child| total += operation_cost(child));
    total
}
