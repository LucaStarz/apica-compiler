use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use apica_common::values::TypeValue;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::core::effects;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::nodes::operations::certain_errors::are_same_key;
use crate::utils::indent::calculate_indent;

#[derive(Debug, Clone)]
pub struct NodeDictLiteral {
    pub entries: Vec<(Node, Node)>,
    pub key_type: TypeValue,
    pub value_type: TypeValue,
}

impl NodeDictLiteral {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodeDictLiteral<len: {}>", self.entries.len())
            .map_err(|_| InternalError::WriteFailed)?;
        let mut indent_buf = [0u8; 512];
        let child_indent = calculate_indent(indent, &mut indent_buf);
        for (k, v) in &self.entries {
            k.show(child_indent, io)?;
            v.show(child_indent, io)?;
        }
        Ok(())
    }

    pub fn analyze(
        &mut self,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        let mut inferred_key: Option<TypeValue> = None;
        let mut inferred_val: Option<TypeValue> = None;

        for (k, v) in &mut self.entries {
            k.analyze(analyzer)?;
            v.analyze(analyzer)?;

            let k_ty = k.effective().info.associated_type.clone();
            let v_ty = v.effective().info.associated_type.clone();

            if !matches!(
                k_ty.kind,
                TypeBytecode::Int
                    | TypeBytecode::UnsignedInt
                    | TypeBytecode::Bool
                    | TypeBytecode::Char
                    | TypeBytecode::String
                    | TypeBytecode::Any
            ) || k_ty.is_nullable
            {
                analyzer.report_error(
                    k.position,
                    format!("Dictionary key must be a non-nullable scalar type, got {}", apica_common::operations::repr_type(&k_ty)),
                );
            }

            if let Some(ref ek) = inferred_key {
                if !Analyzer::is_type_compatible(ek, &k_ty) {
                    analyzer.report_error(
                        k.position,
                        format!("Dictionary key type mismatch: expected {}, got {}", apica_common::operations::repr_type(ek), apica_common::operations::repr_type(&k_ty)),
                    );
                }
            } else {
                inferred_key = Some(k_ty);
            }

            if let Some(ref mut ev) = inferred_val {
                if ev.kind == TypeBytecode::Null {
                    if v_ty.kind != TypeBytecode::Null {
                        let mut promoted = v_ty;
                        promoted.is_nullable = true;
                        *ev = promoted;
                    }
                } else if v_ty.kind == TypeBytecode::Null {
                    ev.is_nullable = true;
                } else if v_ty.is_nullable && !ev.is_nullable {
                    let mut widened = ev.clone();
                    widened.is_nullable = true;
                    if Analyzer::is_type_compatible(&widened, &v_ty) {
                        *ev = widened;
                    } else {
                        analyzer.report_error(
                            v.position,
                            format!("Dictionary value type mismatch: expected {}, got {}", apica_common::operations::repr_type(ev), apica_common::operations::repr_type(&v_ty)),
                        );
                    }
                } else if !Analyzer::is_type_compatible(ev, &v_ty) {
                    analyzer.report_error(
                        v.position,
                        format!("Dictionary value type mismatch: expected {}, got {}", apica_common::operations::repr_type(ev), apica_common::operations::repr_type(&v_ty)),
                    );
                }
            } else {
                inferred_val = Some(v_ty);
            }
        }

        self.remove_repeated_keys(analyzer);

        self.key_type = inferred_key
            .unwrap_or_else(|| Analyzer::make_simple_type(TypeBytecode::Any, true));
        self.value_type = inferred_val
            .unwrap_or_else(|| Analyzer::make_simple_type(TypeBytecode::Any, true));

        info.associated_type = TypeValue::with_contained(
            TypeBytecode::Dict,
            false,
            vec![self.key_type.clone(), self.value_type.clone()],
        );
        Ok(())
    }

    /// Warns about the keys written several times: the last value wins. The entries that it
    /// replaces are left out when computing their value does nothing.
    fn remove_repeated_keys(&mut self, analyzer: &mut Analyzer) {
        let literal = |node: &Node| match &node.effective().content {
            NodeContent::Literal(literal) => Some(literal.value.clone()),
            _ => None,
        };
        let keys: Vec<_> = self.entries.iter().map(|(key, _)| (literal(key), key.position)).collect();
        let mut index = 0;
        self.entries.retain(|(key, value)| {
            let current = keys[index].0.as_ref();
            index += 1;
            let replacement = current.and_then(|current| {
                keys[index..]
                    .iter()
                    .find(|(later, _)| later.as_ref().is_some_and(|later| are_same_key(current, later)))
                    .map(|(_, position)| *position)
            });
            let Some(replacement) = replacement else {
                return true;
            };
            let is_removed = effects::is_inert(value);
            let consequence = if is_removed { " and is not compiled" } else { "" };
            analyzer.report_warning_with(
                key.position,
                format!(
                    "The key `{}` is repeated: this value is replaced by a later one{consequence}",
                    current.map(apica_common::operations::repr_value).unwrap_or_default()
                ),
                vec![(replacement, "replaced by this one".to_string())],
            );
            !is_removed
        });
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        for (k, v) in &self.entries {
            k.emit(emitter)?;
            v.emit(emitter)?;
        }
        emitter.write_op(ApicaBytecode::BuildDict)?;
        emitter.write_u32(self.entries.len() as u32)?;
        emitter.write_type_value(&self.key_type)?;
        emitter.write_type_value(&self.value_type)
    }
}