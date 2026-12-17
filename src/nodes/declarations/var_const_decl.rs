use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::core::structures::CurrentMember;
use crate::nodes::declarations::structure::StaticInfo;
use crate::nodes::operations::certain_errors::KnownContent;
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
    /// Set by the analyzer on a local `var`: the key of its symbol (see
    /// [`crate::core::simplify`]).
    pub local_key: Option<(usize, u32)>,
    /// `export var` / `export const`: visible from the files importing this one.
    pub is_exported: bool,
    /// Set for the `static` attributes of a structure.
    pub member: Option<Box<StaticInfo>>,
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
        if self.is_const && entry.is_global {
            emitter.declare_constant_global(&self.name);
        }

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
                    analyzer.report_error(pos, format!("Invalid or unknown type {}{}", vt.repr(), analyzer.type_hint(vt)));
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
        let mut known_content = None;

        if let Some(expr) = &mut self.expression {
            // The value of a static attribute sees the private members of its structure.
            let outer_member = analyzer.current_member.clone();
            if let Some(member) = &self.member {
                analyzer.current_member = Some(CurrentMember::of_structure(analyzer.qualify(&member.struct_name)));
            }
            let result = expr.analyze(analyzer);
            analyzer.current_member = outer_member;
            result?;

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
                    known_content = KnownContent::of(expr);
                    if let NodeContent::Literal(lit) = &expr.effective().content {
                        folded_const = Some(lit.value.clone());
                    }
                } else if analyzer.current_scope != analyzer.global_scope
                    && self.member.is_none()
                    && expr.info.coerce_to.is_none()
                    && let NodeContent::Literal(lit) = &expr.effective().content
                    && crate::core::folding::is_writable(&lit.value)
                {
                    // Kept for the uses of the variable, if nothing ever changes it.
                    folded_const = Some(lit.value.clone());
                }
            }
        }

        if self.expression.is_none()
            && let Some(dt) = &declared_type
            && !dt.is_nullable
            && dt.kind != TypeBytecode::Any
        {
            analyzer.report_error(
                pos,
                format!(
                    "`{}` has the type {}, which excludes null, but no value: give it one, or make its type nullable",
                    self.name,
                    apica_common::operations::repr_type(dt)
                ),
            );
        }
        let starts_non_null = self.expression.as_ref().is_some_and(|expr| {
            let ty = &expr.effective().info.associated_type;
            !ty.is_nullable && ty.kind != TypeBytecode::Null && !expr.effective().info.is_void
        });

        if self.is_exported && analyzer.current_scope == analyzer.global_scope {
            analyzer.export_name(&self.name);
        }
        if let Some(member) = &self.member {
            analyzer.set_static_type(&member.struct_name, &self.name, &inferred_type);
        }
        if !self.is_const && self.member.is_none() && analyzer.current_scope != analyzer.global_scope {
            self.local_key = Some((analyzer.current_module, pos.start));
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
                known_content,
                position: pos,
                used: false,
                mutated: false,
            },
        );

        let holds_function = inferred_type.kind == TypeBytecode::Function;
        let is_global = self.member.is_some() || analyzer.current_scope == analyzer.global_scope;
        let kind = if self.is_const && is_global {
            crate::core::lints::naming::NameKind::Constant { holds_function }
        } else {
            crate::core::lints::naming::NameKind::Variable { holds_function }
        };
        let written = self.member.as_ref().map_or(self.name.as_str(), |member| member.member_name.as_str());
        crate::core::lints::naming::check(kind, written, pos, analyzer);
        if starts_non_null && inferred_type.is_nullable {
            analyzer.assume_non_null(&[&self.name]);
        }

        info.associated_type = inferred_type;
        Ok(())
    }
}