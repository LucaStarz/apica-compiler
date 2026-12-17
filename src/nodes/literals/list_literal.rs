use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::utils::token::TokenKind;
use crate::utils::indent::calculate_indent;
use apica_common::bytecodes::{ApicaBytecode, BuiltinMethodBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use apica_common::values::TypeValue;
use std::io::Write;

#[derive(Debug, Clone)]
pub struct NodeListLiteral {
    pub items: Vec<Node>,
    pub element_type: TypeValue,
}

impl NodeListLiteral {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(
            io,
            "{indent}NodeListLiteral<count: {}, element_type: {}>",
            self.items.len(),
            self.element_type
        )
            .map_err(|_| InternalError::WriteFailed)?;
        let mut indent_buf = [0u8; 512];
        let child_indent = calculate_indent(indent, &mut indent_buf);
        for item in &self.items {
            item.show(child_indent, io)?;
        }
        Ok(())
    }

    pub fn analyze(
        &mut self,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        if self.items.is_empty() {
            self.element_type = TypeValue::new(TypeBytecode::Any, true);
        } else {
            for item in &mut self.items {
                match spread_operand(item) {
                    Some(operand) => {
                        operand.analyze(analyzer)?;
                        let list_type = operand.effective().info.associated_type.clone();
                        let element_type = match (list_type.kind, list_type.contained.first()) {
                            (TypeBytecode::List, Some(element)) => element.clone(),
                            (TypeBytecode::Any, _) => TypeValue::new(TypeBytecode::Any, true),
                            _ => {
                                analyzer.report_error(
                                    operand.position,
                                    format!("`...` spreads a list, not a value of type {}", apica_common::operations::repr_type(&list_type)),
                                );
                                TypeValue::new(TypeBytecode::Any, true)
                            }
                        };
                        if list_type.is_nullable && list_type.kind == TypeBytecode::List {
                            analyzer.report_error(
                                operand.position,
                                format!("`...` needs a list that cannot be null, not {}", apica_common::operations::repr_type(&list_type)),
                            );
                        }
                        // The spread stands for its elements: it has their type.
                        item.info.associated_type = element_type;
                    }
                    None => item.analyze(analyzer)?,
                }
            }
            let mut common = self.items[0].effective().info.associated_type.clone();
            if common.kind == TypeBytecode::Null {
                common = TypeValue::new(TypeBytecode::Any, true);
            }
            for item in &self.items[1..] {
                let t = &item.effective().info.associated_type;
                if t.kind == TypeBytecode::Null {
                    common.is_nullable = true;
                } else if t.kind != common.kind || t.contained != common.contained {
                    common = TypeValue::new(TypeBytecode::Any, true);
                    break;
                } else if t.is_nullable {
                    common.is_nullable = true;
                }
            }
            self.element_type = common;
        }

        info.associated_type =
            TypeValue::with_contained(TypeBytecode::List, false, vec![self.element_type.clone()]);
        Ok(())
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        let first_spread = self.items.iter().position(|item| spread_operand_ref(item).is_some());
        let Some(first_spread) = first_spread else {
            return self.emit_items(&self.items, emitter);
        };
        // `[a, ...b, c, d]`: `[a]` in a hidden variable, extended with `b`, then with `[c, d]`.
        self.emit_items(&self.items[..first_spread], emitter)?;
        let built = emitter.store_temporary()?;
        let mut rest = &self.items[first_spread..];
        while !rest.is_empty() {
            emitter.write_op(ApicaBytecode::ReferenceOf)?;
            emitter.write_bool(built.is_global)?;
            emitter.write_u16(built.slot)?;
            let taken = match spread_operand_ref(&rest[0]) {
                Some(operand) => {
                    operand.emit(emitter)?;
                    1
                }
                None => {
                    let run = rest.iter().take_while(|item| spread_operand_ref(item).is_none()).count();
                    self.emit_items(&rest[..run], emitter)?;
                    run
                }
            };
            emitter.write_op(ApicaBytecode::BuiltinMethodCallOnPlace)?;
            emitter.write_u32(BuiltinMethodBytecode::Extend as u32)?;
            emitter.write_u8(1)?;
            emitter.write_op(ApicaBytecode::Pop)?;
            rest = &rest[taken..];
        }
        emitter.write_op(if built.is_global { ApicaBytecode::LoadGlobal } else { ApicaBytecode::LoadVar })?;
        emitter.write_u16(built.slot)
    }

    /// Builds a list of `items`, none of them spread.
    fn emit_items(&self, items: &[Node], emitter: &mut Emitter) -> Result<(), InternalError> {
        for item in items {
            item.emit(emitter)?;
        }
        emitter.write_op(ApicaBytecode::BuildList)?;
        emitter.write_u32(items.len() as u32)?;
        emitter.write_type_value(&self.element_type)
    }
}

/// The list of `...list`, if `item` spreads one.
fn spread_operand(item: &mut Node) -> Option<&mut Node> {
    match &mut item.content {
        NodeContent::UnaryOp(op) if op.operator == TokenKind::Ellipsis => Some(&mut op.operand),
        _ => None,
    }
}

/// The list of `...list`, if `item` spreads one.
pub fn spread_operand_ref(item: &Node) -> Option<&Node> {
    match &item.content {
        NodeContent::UnaryOp(op) if op.operator == TokenKind::Ellipsis => Some(&op.operand),
        _ => None,
    }
}