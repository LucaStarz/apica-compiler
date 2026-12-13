use std::io::Write;
use apica_common::bytecodes::ApicaBytecode;
use apica_common::constants::errors::CAST_ERROR;
use apica_common::utils::InternalError;
use apica_common::values::Value;
use crate::core::emitter::{Emitter, VariableEntry};
use crate::nodes::literals::literal::NodeLiteral;
use crate::nodes::node::{Node, NodeContent};
use crate::utils::indent::calculate_indent;
use crate::utils::position::Position;

#[derive(Debug, Clone)]
pub struct EnumMember {
    pub name: String,
    /// Position of the member name in the source.
    pub position: Position,
    /// Explicit value (`Red = 0x23`); otherwise the previous value plus one (0 first).
    pub value: Option<Box<Node>>,
}

/// `enum Name { A, B = value, C }`. Enumerations only exist at compile time: their
/// values are `uint` literals, so the declaration emits nothing.
#[derive(Debug, Clone)]
pub struct NodeEnumDeclaration {
    pub name: String,
    pub members: Vec<EnumMember>,
    /// `export enum`: usable from the files importing this one.
    pub is_exported: bool,
}

impl NodeEnumDeclaration {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodeEnumDeclaration<name: \"{}\">", self.name)
            .map_err(|_| InternalError::WriteFailed)?;
        let mut indent_buf = [0u8; 512];
        let child_indent = calculate_indent(indent, &mut indent_buf);
        for member in &self.members {
            writeln!(io, "{child_indent}EnumMember<name: \"{}\">", member.name)
                .map_err(|_| InternalError::WriteFailed)?;
            if let Some(value) = &member.value {
                let mut value_buf = [0u8; 512];
                value.show(calculate_indent(child_indent, &mut value_buf), io)?;
            }
        }
        Ok(())
    }
}

/// Function generated for `value as enum<Name>` when `value` is only known at runtime:
/// it returns its argument when it is one of the values of the enumeration (or `null`),
/// and throws a `CastError` otherwise. Emitted before every other function.
#[derive(Debug, Clone)]
pub struct NodeEnumChecker {
    pub enum_name: String,
    /// Distinct values of the enumeration, sorted.
    pub values: Vec<u64>,
}

impl NodeEnumChecker {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodeEnumChecker<enum: {}, values: {:?}>", self.enum_name, self.values)
            .map_err(|_| InternalError::WriteFailed)
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        emitter.write_op(ApicaBytecode::Jump)?;
        let skip_patch = emitter.emit_jump_placeholder()?;

        // The argument is local slot 0 of the new frame.
        emitter.write_op(ApicaBytecode::DeclareVar)?;
        emitter.write_u16(0)?;
        emitter.write_bool(false)?;

        let value = VariableEntry { slot: 0, is_global: false };
        let mut found_patches = Vec::with_capacity(self.values.len() + 1);
        let candidates = std::iter::once(Value::Null)
            .chain(self.values.iter().map(|&v| Value::UnsignedInteger(Some(v))));
        for candidate in candidates {
            let candidate = Node::create(NodeContent::Literal(NodeLiteral { value: candidate }), Position::empty());
            found_patches.push(emitter.emit_jump_on_equality(value, &candidate, true)?);
        }

        emitter.write_value(&Value::string(CAST_ERROR))?;
        emitter.write_value(&Value::string(format!(
            "No member of enum<{}> has the value ",
            self.enum_name
        )))?;
        emitter.write_op(ApicaBytecode::LoadVar)?;
        emitter.write_u16(0)?;
        emitter.write_op(ApicaBytecode::Add)?;
        emitter.write_op(ApicaBytecode::BuildError)?;
        emitter.write_op(ApicaBytecode::Throw)?;

        for patch in found_patches {
            emitter.patch_jump(patch)?;
        }
        emitter.write_op(ApicaBytecode::LoadVar)?;
        emitter.write_u16(0)?;
        emitter.write_op(ApicaBytecode::FilledReturn)?;

        emitter.patch_jump(skip_patch)
    }
}

