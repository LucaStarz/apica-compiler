//! `instance.attribute` and `instance.method(…)` on structures.

use apica_common::bytecodes::TypeBytecode;
use apica_common::utils::InternalError;
use crate::core::analyzer::Analyzer;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::nodes::operations::binary_op::NodeBinaryOperation;
use crate::utils::position::Position;
use crate::utils::token::TokenKind;

impl NodeBinaryOperation {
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
        if self.operator == TokenKind::QuestionDot {
            analyzer.report_error(
                pos,
                "`?.` cannot be used on a structure instance: compare it with `null` first",
            );
            return Ok(());
        }

        match &mut right.content {
            NodeContent::VarConstCall(vc) => {
                let Some((index, field)) = symbol.field(&vc.name) else {
                    let message = if symbol.method(&vc.name).is_some() {
                        format!("`{}` is a method of `{struct_name}`: call it with `{}(…)`", vc.name, vc.name)
                    } else {
                        format!("`{struct_name}` has no attribute `{}`", vc.name)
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
                self.field_index = Some(index as u16);
                info.associated_type = field.field_type.clone();
            }
            NodeContent::FunctionCall(call) if call.callee.is_none() => {
                let Some(method) = symbol.method(&call.name).cloned() else {
                    let message = if symbol.field(&call.name).is_some() {
                        format!("`{}` is an attribute of `{struct_name}`, not a method", call.name)
                    } else {
                        format!("`{struct_name}` has no method `{}`", call.name)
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
                info.is_void = right.effective().info.is_void;
            }
            _ => analyzer.report_error(
                right.position,
                format!("Expected an attribute or a method of `{struct_name}` after `.`"),
            ),
        }
        Ok(())
    }
}
