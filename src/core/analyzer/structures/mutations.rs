//! What the methods modify, and what can be modified.

use std::collections::HashSet;
use apica_common::bytecodes::TypeBytecode;
use crate::core::analyzer::Analyzer;
use crate::nodes::declarations::structure::{MemberKind, THIS_NAME, display_name};
use crate::nodes::node::{Node, NodeContent};
use crate::utils::position::Position;
use crate::utils::token::TokenKind;
use super::symbols::StructFieldSymbol;

/// What a method does to its instance, found while its body is analyzed.
#[derive(Debug, Clone, Default)]
pub struct MethodEffects {
    /// Assigns an attribute of `this`, or lets `this` escape.
    pub mutates: bool,
    /// Methods called on `this` (or on one of its attributes): the method mutates its
    /// instance when one of them does.
    pub calls: HashSet<String>,
}

/// A call to a method whose receiver must not change: an error when the method turns
/// out to modify its instance (known once every method is analyzed).
#[derive(Debug, Clone)]
pub struct ReceiverCheck {
    pub module: usize,
    pub position: Position,
    pub method_key: String,
    pub reason: String,
}

/// Where the receiver of a method or the owner of an attribute lives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaceRoot {
    /// `this` inside a constructor or a method.
    This,
    /// A variable holding the instance.
    Variable { name: String, is_const: bool },
    /// The instance designated by a reference (`r.x`, `(*r).x`).
    Reference,
    /// A value with no variable behind it (`make().x`).
    Temporary,
}

#[derive(Debug, Clone)]
pub struct PlaceInfo {
    pub root: PlaceRoot,
    /// First constant attribute on the path from the root (`v.constant.x`).
    pub const_field: Option<String>,
}

impl Analyzer<'_> {
    /// Records a use of `this` outside a `this.member` access: the method may then
    /// modify its instance through it.
    pub fn note_this_use(&mut self) {
        if std::mem::take(&mut self.this_as_receiver) {
            return;
        }
        self.mark_current_method_mutating();
    }

    pub fn mark_current_method_mutating(&mut self) {
        if let Some(current) = &self.current_member
            && current.kind == MemberKind::Method
        {
            self.method_effects.entry(current.function_key.clone()).or_default().mutates = true;
        }
    }

    /// Where the instance `node` designates lives.
    pub fn place_info(&self, node: &Node) -> PlaceInfo {
        let target = node.effective();
        match &target.content {
            NodeContent::VarConstCall(vc) if vc.name == THIS_NAME && self.current_member.is_some() => {
                PlaceInfo { root: PlaceRoot::This, const_field: None }
            }
            _ if target.info.associated_type.kind == TypeBytecode::Reference => {
                PlaceInfo { root: PlaceRoot::Reference, const_field: None }
            }
            NodeContent::VarConstCall(vc) if vc.function.is_none() => {
                match self.lookup_symbol(&vc.name) {
                    Some(sym) => PlaceInfo {
                        root: PlaceRoot::Variable { name: vc.name.clone(), is_const: sym.is_const },
                        const_field: None,
                    },
                    None => PlaceInfo { root: PlaceRoot::Temporary, const_field: None },
                }
            }
            NodeContent::UnaryOp(op) if op.operator == TokenKind::Star => {
                PlaceInfo { root: PlaceRoot::Reference, const_field: None }
            }
            NodeContent::BinaryOp(op) if op.field_index.is_some() => {
                let mut info = self.place_info(&op.left);
                if info.const_field.is_none()
                    && let Some(field) = self.field_of_access(op)
                    && field.is_const
                {
                    info.const_field = Some(field.name.clone());
                }
                info
            }
            // An element lives where its collection does.
            NodeContent::BinaryOp(op) if op.operator == TokenKind::LeftBracket && op.right.is_some() => {
                self.place_info(&op.left)
            }
            _ => PlaceInfo { root: PlaceRoot::Temporary, const_field: None },
        }
    }

    /// Attribute read by the access `op` (`left.field`).
    pub fn field_of_access(&self, op: &crate::nodes::operations::binary_op::NodeBinaryOperation) -> Option<&StructFieldSymbol> {
        let key = Self::struct_of_type(&op.left.effective().info.associated_type)?;
        self.structs.get(key)?.fields.get(op.field_index? as usize)
    }

    /// Checks that the attribute accessed by `node` (`place.field`) may be modified at
    /// `pos` (assignment, `++`, `--`, element assignment).
    pub fn check_field_mutation(&mut self, node: &Node, pos: Position) {
        let NodeContent::BinaryOp(op) = &node.content else {
            return;
        };
        let Some(field) = self.field_of_access(op).cloned() else {
            return;
        };
        let place = self.place_info(&op.left);
        match &place.root {
            PlaceRoot::Temporary => {
                self.report_error(
                    pos,
                    "Cannot modify an attribute of a temporary value: store the instance in a \
                     variable first",
                );
                return;
            }
            PlaceRoot::Variable { name, is_const } => {
                if *is_const {
                    self.report_error(pos, format!("Cannot modify an attribute of the constant `{}`", display_name(name)));
                    return;
                }
                self.mark_symbol_mutated(name);
            }
            PlaceRoot::This => self.mark_current_method_mutating(),
            PlaceRoot::Reference => {}
        }
        if let Some(const_field) = &place.const_field {
            self.report_error(pos, format!("Cannot modify the constant attribute `{const_field}`"));
            return;
        }
        if !field.is_const {
            return;
        }

        // A constant attribute: only `this.field = …` in a constructor, once.
        let direct_this = place.root == PlaceRoot::This
            && matches!(&op.left.content, NodeContent::VarConstCall(vc) if vc.name == THIS_NAME);
        let owner = Self::struct_of_type(&op.left.effective().info.associated_type).map(str::to_string);
        let in_own_constructor = self.current_member.as_ref().is_some_and(|m| {
            m.kind == MemberKind::Constructor && Some(&m.struct_key) == owner.as_ref()
        });
        if !(direct_this && in_own_constructor) {
            self.report_error(
                pos,
                format!(
                    "Cannot modify the constant attribute `{}`: it is only assigned by a constructor",
                    field.name
                ),
            );
            return;
        }
        let count = self
            .current_member
            .as_mut()
            .map(|m| {
                let c = m.const_assignments.entry(field.name.clone()).or_default();
                *c += 1;
                *c
            })
            .unwrap_or_default();
        if count > 1 || field.has_default {
            self.report_error(
                pos,
                format!(
                    "The constant attribute `{}` can only be assigned once{}",
                    field.name,
                    if field.has_default { ": it already has a default value" } else { "" }
                ),
            );
        }
    }

    /// Records a call of the method `method_key` on the instance `receiver`.
    pub fn note_method_call(&mut self, receiver: &Node, method_key: &str, pos: Position) {
        let place = self.place_info(receiver);
        let reason = match &place.root {
            PlaceRoot::This => {
                if let Some(current) = &self.current_member
                    && current.kind == MemberKind::Method
                {
                    let caller = current.function_key.clone();
                    self.method_effects
                        .entry(caller)
                        .or_default()
                        .calls
                        .insert(method_key.to_string());
                }
                place
                    .const_field
                    .as_ref()
                    .map(|f| format!("the constant attribute `{f}`"))
            }
            PlaceRoot::Variable { name, is_const } => {
                if *is_const {
                    Some(format!("the constant `{}`", display_name(name)))
                } else {
                    let name = name.clone();
                    self.mark_symbol_mutated(&name);
                    place.const_field.as_ref().map(|f| format!("the constant attribute `{f}`"))
                }
            }
            PlaceRoot::Reference => place.const_field.as_ref().map(|f| format!("the constant attribute `{f}`")),
            PlaceRoot::Temporary => Some("a temporary value".to_string()),
        };
        if let Some(reason) = reason {
            self.receiver_checks.push(ReceiverCheck {
                module: self.current_module,
                position: pos,
                method_key: method_key.to_string(),
                reason,
            });
        }
    }

    /// Methods that modify their instance: directly, or by calling such a method on it.
    pub(crate) fn mutating_methods(&self) -> HashSet<String> {
        let mut mutating: HashSet<String> = self
            .method_effects
            .iter()
            .filter(|(_, e)| e.mutates)
            .map(|(k, _)| k.clone())
            .collect();
        loop {
            let before = mutating.len();
            for (key, effects) in &self.method_effects {
                if !mutating.contains(key) && effects.calls.iter().any(|c| mutating.contains(c)) {
                    mutating.insert(key.clone());
                }
            }
            if mutating.len() == before {
                return mutating;
            }
        }
    }

    /// Reports the calls of a modifying method on a receiver that must not change, in the
    /// current module.
    pub(crate) fn report_receiver_checks(&mut self, mutating: &HashSet<String>) {
        let module = self.current_module;
        let checks: Vec<ReceiverCheck> = self
            .receiver_checks
            .iter()
            .filter(|c| c.module == module && mutating.contains(&c.method_key))
            .cloned()
            .collect();
        for check in checks {
            self.report_error(
                check.position,
                format!(
                    "`{}` modifies its instance and cannot be called on {}",
                    display_name(&check.method_key),
                    check.reason
                ),
            );
        }
    }
}

/// Whether running `node` always assigns `this.field` (a sequence that assigns it, or
/// an `if` / `else`, or a `switch` that always runs a branch, whose every branch does).
pub(super) fn assigns_field(node: &Node, field: &str) -> bool {
    match &node.content {
        NodeContent::Compound(compound) => compound.nodes.iter().any(|n| assigns_field(n, field)),
        NodeContent::IfElse(if_else) => {
            assigns_field(&if_else.if_body, field)
                && if_else.else_body.as_deref().is_some_and(|e| assigns_field(e, field))
        }
        NodeContent::Switch(switch) => {
            switch.cases.iter().all(|case| assigns_field(&case.body, field))
                && switch.default_body.as_deref().map_or(switch.is_exhaustive, |d| assigns_field(d, field))
        }
        NodeContent::BinaryOp(op) if op.operator == TokenKind::Equals => {
            let NodeContent::BinaryOp(access) = &op.left.content else {
                return false;
            };
            access.operator == TokenKind::Dot
                && matches!(&access.left.content, NodeContent::VarConstCall(vc) if vc.name == THIS_NAME)
                && matches!(access.right.as_deref().map(|r| &r.content),
                    Some(NodeContent::VarConstCall(vc)) if vc.name == field)
        }
        _ => false,
    }
}
