//! `instance.attribute` and `instance.method(…)` on structures.

use apica_common::bytecodes::TypeBytecode;
use apica_common::utils::InternalError;
use crate::core::analyzer::Analyzer;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::nodes::operations::binary_op::NodeBinaryOperation;
use crate::utils::position::Position;
use crate::utils::suggest;
use crate::utils::token::TokenKind;

impl NodeBinaryOperation {
    /// What `Name.member` stands for when `Name` is a structure that has the static member
    /// `member`: the call of its function, or its variable. The caller replaces the access with
    /// it, so that the rest of the compiler only sees functions and globals.
    pub(crate) fn static_member(&self, analyzer: &mut Analyzer) -> Option<(NodeContent, Position)> {
        if self.operator != TokenKind::Dot {
            return None;
        }
        let right = self.right.as_deref()?;
        let name = match &right.content {
            NodeContent::VarConstCall(call) => &call.name,
            NodeContent::FunctionCall(call) if call.callee.is_none() => &call.name,
            _ => return None,
        };
        let struct_key = analyzer.struct_access_target(&self.left)?;
        let symbol = analyzer.structs.get(&struct_key)?;
        let member = symbol.static_member(name)?.clone();
        let is_accessible = analyzer.can_access_member(symbol, member.is_public);
        let (struct_name, declaration) = (symbol.plain_name().to_string(), symbol.position);
        if !is_accessible {
            let kind = if member.is_function { "method" } else { "attribute" };
            analyzer.report_error(
                right.position,
                format!("The static {kind} `{name}` of `{struct_name}` is private"),
            );
        }
        let key = analyzer.name_here(&member.key);
        // Positions of another file mean nothing in this one.
        let is_local = !key.contains("::");
        if is_local && matches!(self.left.content, NodeContent::VarConstCall(_)) {
            analyzer.add_reference(self.left.position, declaration, false);
        }
        let mut content = right.content.clone();
        match &mut content {
            NodeContent::FunctionCall(call) => {
                if member.is_function && is_local {
                    let start = right.position.start;
                    let name = Position::init(start, start + member.name.len() as u32);
                    analyzer.add_reference(name, member.position, true);
                }
                call.name = key;
            }
            NodeContent::VarConstCall(call) => call.name = key,
            _ => {}
        }
        Some((content, right.position))
    }

    /// Reports `Name.member` where the structure `struct_key` has no such static member.
    pub(crate) fn report_missing_static(
        &mut self,
        struct_key: &str,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
        let (Some(right), Some(symbol)) = (&mut self.right, analyzer.structs.get(struct_key)) else {
            return Ok(());
        };
        let struct_name = symbol.plain_name();
        let name = match &right.content {
            NodeContent::VarConstCall(call) => Some(&call.name),
            NodeContent::FunctionCall(call) if call.callee.is_none() => Some(&call.name),
            _ => None,
        };
        let message = match name {
            Some(name) if symbol.static_member(name).is_some() => {
                format!("`?.` cannot be used on a structure: write `{struct_name}.{name}`")
            }
            Some(name) if symbol.field(name).is_some() || symbol.method(name).is_some() => {
                format!("`{name}` belongs to the instances of `{struct_name}`: only a `static` member is read on the structure")
            }
            Some(name) => {
                let names = symbol.statics.iter().map(|member| member.name.as_str());
                format!("`{struct_name}` has no static member `{name}`{}", suggest::hint(name, names))
            }
            None => format!("Expected a static member of `{struct_name}` after `.`"),
        };
        analyzer.report_error(right.position, message);
        if let NodeContent::FunctionCall(call) = &mut right.content {
            for param in &mut call.parameters {
                param.analyze(analyzer)?;
            }
        }
        Ok(())
    }

    /// Checks the attribute modified through `node` (`instance.attribute`, or an element
    /// of it: `instance.list[i]`), if any.
    pub(crate) fn check_attribute_mutation(node: &Node, pos: Position, analyzer: &mut Analyzer) {
        let mut current = node;
        while let NodeContent::BinaryOp(op) = &current.content {
            if op.field_index.is_some() {
                analyzer.check_field_mutation(current, pos);
                return;
            }
            if op.operator != TokenKind::LeftBracket {
                return;
            }
            current = &op.left;
        }
    }

    /// `left.name` or `left.name(…)` where `left` is an instance of `struct_key` (or a
    /// reference to one).
    pub(crate) fn analyze_struct_member(
        &mut self,
        struct_key: &str,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
        let Some(symbol) = analyzer.structs.get(struct_key).cloned() else {
            return Ok(());
        };
        let struct_name = symbol.plain_name().to_string();
        // Positions of another file mean nothing in this one.
        let is_local = !struct_key.contains("::");
        let Some(right) = &mut self.right else {
            return Ok(());
        };
        // `enemy?.life` and `enemy?.hit()`: null when the instance is null.
        let conditional = self.operator == TokenKind::QuestionDot;

        match &mut right.content {
            NodeContent::VarConstCall(vc) => {
                let Some((index, field)) = symbol.field(&vc.name) else {
                    let message = if symbol.static_member(&vc.name).is_some() {
                        format!("`{0}` is static: write `{struct_name}.{0}`", vc.name)
                    } else if symbol.method(&vc.name).is_some() {
                        format!("`{}` is a method of `{struct_name}`: call it with `{}(…)`", vc.name, vc.name)
                    } else {
                        let names = symbol.fields.iter().map(|field| field.name.as_str());
                        format!("`{struct_name}` has no attribute `{}`{}", vc.name, suggest::hint(&vc.name, names))
                    };
                    analyzer.report_error(right.position, message);
                    return Ok(());
                };
                if !analyzer.can_access_member(&symbol, field.is_public) {
                    analyzer.report_error(
                        right.position,
                        format!("Attribute `{}` of `{struct_name}` is private", field.name),
                    );
                }
                if is_local {
                    analyzer.add_reference(right.position, field.position, false);
                }
                analyzer.used_attributes.insert(format!("{struct_key}.{}", field.name));
                self.field_index = Some(index as u16);
                info.associated_type = field.field_type.clone();
                info.associated_type.is_nullable |= conditional;
            }
            NodeContent::FunctionCall(call) if call.callee.is_none() => {
                let Some(method) = symbol.method(&call.name).cloned() else {
                    let message = if symbol.static_member(&call.name).is_some() {
                        format!("`{0}` is static: call it with `{struct_name}.{0}(…)`", call.name)
                    } else if symbol.field(&call.name).is_some() {
                        format!("`{}` is an attribute of `{struct_name}`, not a method", call.name)
                    } else {
                        let names = symbol.methods.iter().map(|method| method.name.as_str());
                        format!("`{struct_name}` has no method `{}`{}", call.name, suggest::hint(&call.name, names))
                    };
                    analyzer.report_error(right.position, message);
                    for param in &mut call.parameters {
                        param.analyze(analyzer)?;
                    }
                    return Ok(());
                };
                if !analyzer.can_access_member(&symbol, method.is_public) {
                    analyzer.report_error(
                        right.position,
                        format!("Method `{}` of `{struct_name}` is private", method.name),
                    );
                }
                if is_local {
                    let name_pos = Position::init(
                        right.position.start,
                        right.position.start + method.name.len() as u32,
                    );
                    analyzer.add_reference(name_pos, method.position, true);
                }
                call.name = method.function_key.clone();
                call.is_method = true;
                right.analyze(analyzer)?;
                analyzer.note_method_call(&self.left, &method.function_key, pos);
                info.associated_type = right.effective().info.associated_type.clone();
                info.associated_type.is_nullable |= conditional;
                info.is_void = right.effective().info.is_void;
                // `instance?.method()` gives null for a method that returns nothing.
                if conditional && info.is_void {
                    info.is_void = false;
                    info.associated_type = Analyzer::make_simple_type(TypeBytecode::Null, true);
                }
            }
            _ => analyzer.report_error(
                right.position,
                format!("Expected an attribute or a method of `{struct_name}` after `.`"),
            ),
        }
        Ok(())
    }
}
