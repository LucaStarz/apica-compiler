use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::utils::indent::calculate_indent;
use crate::utils::position::Position;
use crate::utils::type_spec::TypeSpec;

#[derive(Debug, Clone)]
pub struct NodeVarConstDeclaration {
    pub is_const: bool,
    pub name: String,
    pub value_type: Option<TypeSpec>,
    pub expression: Option<Box<Node>>,
    pub is_used: bool,
    /// `export var` / `export const`: visible from the files importing this one.
    pub is_exported: bool,
}

impl NodeVarConstDeclaration {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        write!(
            io,
            "{indent}NodeVarConstDeclaration<const: {}, name: \"{}\", type: ",
            self.is_const, self.name
        )
            .map_err(|_| InternalError::WriteFailed)?;
        if let Some(vt) = &self.value_type {
            vt.format(io)?;
        } else {
            write!(io, "inferred").map_err(|_| InternalError::WriteFailed)?;
        }
        writeln!(io, ">").map_err(|_| InternalError::WriteFailed)?;

        if let Some(expr) = &self.expression {
            let mut indent_buf = [0u8; 512];
            expr.show(calculate_indent(indent, &mut indent_buf), io)?;
        }
        Ok(())
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        if !self.is_used {
            return Ok(());
        }

        if let Some(expr) = &self.expression {
            expr.emit(emitter)?;
        } else {
            emitter.write_op(ApicaBytecode::LoadNull)?;
        }
        let entry = emitter.declare_variable(&self.name);

        emitter.write_op(if self.is_const {
            ApicaBytecode::DeclareConst
        } else {
            ApicaBytecode::DeclareVar
        })?;
        emitter.write_u16(entry.slot)?;
        emitter.write_bool(entry.is_global)
    }

    pub fn analyze(
        &mut self,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        let declared_type = if let Some(vt) = &self.value_type {
            match analyzer.resolve_type(vt) {
                Some(t) => Some(t),
                None => {
                    analyzer.report_error(pos, format!("Invalid or unknown type {}", vt.repr()));
                    Some(Analyzer::make_simple_type(TypeBytecode::Any, true))
                }
            }
        } else {
            None
        };

        let mut inferred_type = declared_type
            .clone()
            .unwrap_or_else(|| Analyzer::make_simple_type(TypeBytecode::Any, true));
        let mut folded_const = None;

        if let Some(expr) = &mut self.expression {
            expr.analyze(analyzer)?;

            let is_void = expr.effective().info.is_void;
            if is_void {
                analyzer.report_error(expr.position, "Cannot assign result of void function");
            } else {
                let expr_type = expr.effective().info.associated_type.clone();
                if let Some(dt) = &declared_type {
                    if !Analyzer::is_type_compatible(dt, &expr_type) {
                        analyzer.report_error(
                            expr.position,
                            format!(
                                "Cannot assign expression of type {} to {}",
                                apica_common::operations::repr_type(&expr_type),
                                apica_common::operations::repr_type(dt)
                            ),
                        );
                    } else {
                        match &mut expr.content {
                            NodeContent::DictLiteral(dict_lit)
                            if dt.kind == TypeBytecode::Dict =>
                                {
                                    if let Some(kt) = dt.contained.first() {
                                        dict_lit.key_type = kt.clone();
                                    }
                                    if let Some(vt) = dt.contained.get(1) {
                                        dict_lit.value_type = vt.clone();
                                    }
                                    expr.info.associated_type = dt.clone();
                                }
                            NodeContent::ListLiteral(list_lit)
                            if dt.kind == TypeBytecode::List =>
                                {
                                    if let Some(et) = dt.contained.first() {
                                        list_lit.element_type = et.clone();
                                    }
                                    expr.info.associated_type = dt.clone();
                                }
                            _ => Analyzer::coerce(expr, dt),
                        }
                    }
                } else {
                    inferred_type = expr_type;
                }

                if self.is_const {
                    if let NodeContent::Literal(lit) = &expr.effective().content {
                        folded_const = Some(lit.value.clone());
                    }
                }
            }
        }

        if self.is_exported && analyzer.current_scope == analyzer.global_scope {
            analyzer.export_name(&self.name);
        }
        analyzer.declare_symbol(
            pos,
            crate::core::analyzer::Symbol {
                name: self.name.clone(),
                is_const: self.is_const,
                is_global: analyzer.current_scope == analyzer.global_scope,
                is_parameter: false,
                var_type: inferred_type.clone(),
                const_value: folded_const,
                position: pos,
                used: false,
                mutated: false,
            },
        );

        info.associated_type = inferred_type;
        Ok(())
    }
}