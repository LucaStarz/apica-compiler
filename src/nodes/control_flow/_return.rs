use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, TypeBytecode};
use apica_common::utils::InternalError;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeInfo};
use crate::utils::indent::calculate_indent;
use crate::utils::position::Position;

#[derive(Debug, Clone)]
pub struct NodeReturn {
    pub expression: Option<Box<Node>>,
}

impl NodeReturn {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodeReturn").map_err(|_| InternalError::WriteFailed)?;
        if let Some(expr) = &self.expression {
            let mut indent_buf = [0u8; 512];
            expr.show(calculate_indent(indent, &mut indent_buf), io)?;
        }
        Ok(())
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        if let Some(expr) = &self.expression {
            expr.emit(emitter)?;
            if emitter.returns_through_finally() {
                // The value is computed before the `finally` blocks run.
                let value = emitter.store_temporary()?;
                emitter.leave_every_try()?;
                emitter.write_op(if value.is_global { ApicaBytecode::LoadGlobal } else { ApicaBytecode::LoadVar })?;
                emitter.write_u16(value.slot)?;
            }
            emitter.write_op(ApicaBytecode::FilledReturn)
        } else {
            emitter.leave_every_try()?;
            emitter.write_op(ApicaBytecode::BlankReturn)
        }
    }

    pub fn analyze(
        &mut self,
        pos: Position,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        if analyzer.current_member.as_ref().is_some_and(|m| {
            m.kind == crate::nodes::declarations::structure::MemberKind::Constructor
        }) {
            analyzer.report_error(
                pos,
                "A constructor cannot use `return`: it always returns the instance it builds",
            );
        }
        if let Some(expr) = &mut self.expression {
            expr.analyze(analyzer)?;
            let eff_type = expr.effective().info.associated_type.clone();
            info.associated_type = eff_type.clone();

            if analyzer.in_function {
                if let Some(expected_ret) = analyzer.current_return_type.clone() {
                    if Analyzer::is_type_compatible(&expected_ret, &eff_type) {
                        Analyzer::coerce(expr, &expected_ret);
                    } else {
                        analyzer.report_error(
                            expr.position,
                            format!(
                                "Return type {} is incompatible with expected {}",
                                apica_common::operations::repr_type(&eff_type),
                                apica_common::operations::repr_type(&expected_ret)
                            ),
                        );
                    }
                } else {
                    analyzer.report_error(pos, "Cannot return a value from a void function");
                }
            }
        } else {
            info.associated_type = Analyzer::make_simple_type(TypeBytecode::Null, true);
            if analyzer.in_function
                && let Some(expected_ret) = &analyzer.current_return_type
                    && !expected_ret.is_nullable && expected_ret.kind != TypeBytecode::Null {
                        analyzer.report_error(
                            pos,
                            format!(
                                "Non-void function must return a value of type {}",
                                apica_common::operations::repr_type(expected_ret)
                            ),
                        );
                    }
        }
        Ok(())
    }
}