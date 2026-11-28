use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeInfo};
use crate::utils::indent::calculate_indent;
use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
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
                item.analyze(analyzer)?;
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

        info.associated_type = TypeValue {
            kind: TypeBytecode::List,
            is_nullable: false,
            contained: vec![self.element_type.clone()],
        };
        Ok(())
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        for item in &self.items {
            item.emit(emitter)?;
        }
        emitter.write_op(ApicaBytecode::BuildList)?;
        emitter.write_u32(self.items.len() as u32)?;
        emitter.write_type_value(&self.element_type)
    }
}