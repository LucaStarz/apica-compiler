use std::io::Write;
use apica_common::bytecodes::{ApicaBytecode, BuiltinFunctionBytecode, TypeBytecode};
use apica_common::constants::files::BUILTIN_PACKAGE_NAME;
use apica_common::utils::InternalError;
use crate::core::analyzer::Analyzer;
use crate::core::emitter::Emitter;
use crate::nodes::node::{Node, NodeContent, NodeInfo};
use crate::utils::constants::lookup_builtin_function;
use crate::utils::indent::calculate_indent;

#[derive(Debug, Clone)]
pub struct NodePackageCall {
    pub package_name: String,
    pub next: Box<Node>,
    pub builtin_id: Option<BuiltinFunctionBytecode>,
}

impl NodePackageCall {
    pub fn show(&self, indent: &str, io: &mut dyn Write) -> Result<(), InternalError> {
        writeln!(io, "{indent}NodePackageCall<package: {}>", self.package_name)
            .map_err(|_| InternalError::WriteFailed)?;
        let mut indent_buf = [0u8; 512];
        self.next
            .show(calculate_indent(indent, &mut indent_buf), io)
    }

    pub fn analyze(
        &mut self,
        info: &mut NodeInfo,
        analyzer: &mut Analyzer,
    ) -> Result<(), InternalError> {
        let next_pos = self.next.position;
        if self.package_name == BUILTIN_PACKAGE_NAME {
            if let NodeContent::FunctionCall(fn_call) = &mut self.next.content {
                for param in &mut fn_call.parameters {
                    param.analyze(analyzer)?;
                }

                let Some(b_info) = lookup_builtin_function(&fn_call.name) else {
                    analyzer.report_error(
                        next_pos,
                        format!("Unknown builtin function `APICA::{}`", fn_call.name),
                    );
                    info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
                    return Ok(());
                };

                self.builtin_id = Some(b_info.bytecode);
                let is_variadic = b_info.params.first().is_some_and(|p| p.is_variadic);

                if !is_variadic && fn_call.parameters.len() != b_info.params.len() {
                    analyzer.report_error(
                        next_pos,
                        format!(
                            "Builtin function `APICA::{}` expects {} argument(s), got {}",
                            fn_call.name,
                            b_info.params.len(),
                            fn_call.parameters.len()
                        ),
                    );
                } else if !is_variadic && !b_info.params.is_empty() {
                    let mut ordered: Vec<Option<Node>> = vec![None; b_info.params.len()];
                    let mut valid_mapping = true;

                    for (idx, param_node) in fn_call.parameters.iter().enumerate() {
                        let NodeContent::Parameter(param) = &param_node.content else {
                            continue;
                        };
                        let target_idx = if let Some(arg_name) = &param.name {
                            match b_info.params.iter().position(|p| p.name == *arg_name) {
                                Some(i) => i,
                                None => {
                                    analyzer.report_error(
                                        param_node.position,
                                        format!(
                                            "Unknown parameter `{arg_name}` for builtin `APICA::{}`",
                                            fn_call.name
                                        ),
                                    );
                                    valid_mapping = false;
                                    continue;
                                }
                            }
                        } else {
                            idx
                        };

                        if ordered[target_idx].is_some() {
                            analyzer.report_error(
                                param_node.position,
                                format!(
                                    "Duplicate argument for parameter `{}` in `APICA::{}`",
                                    b_info.params[target_idx].name, fn_call.name
                                ),
                            );
                            valid_mapping = false;
                            continue;
                        }

                        let expected_param = &b_info.params[target_idx];
                        let expected_type = Analyzer::make_simple_type(
                            expected_param.param_type,
                            expected_param.is_nullable,
                        );
                        let actual_type = &param.expression.effective().info.associated_type;

                        if !Analyzer::is_type_compatible(&expected_type, actual_type) {
                            analyzer.report_error(
                                param_node.position,
                                format!(
                                    "Parameter `{}` of `APICA::{}` expects {}, got {}",
                                    expected_param.name,
                                    fn_call.name,
                                    apica_common::operations::repr_type(&expected_type),
                                    apica_common::operations::repr_type(actual_type)
                                ),
                            );
                        }

                        ordered[target_idx] = Some(param_node.clone());
                    }

                    if valid_mapping {
                        fn_call.parameters = ordered.into_iter().map(|o| o.unwrap()).collect();
                    }
                }

                let ret_type = Analyzer::make_simple_type(b_info.return_type, b_info.is_nullable);
                self.next.info.associated_type = ret_type.clone();
                info.associated_type = ret_type;
                return Ok(());
            }

            if let NodeContent::VarConstCall(vc) = &self.next.content {
                if let Some(key_val) = apica_common::constants::keys::lookup_key_constant(&vc.name) {
                    let uint_ty = Analyzer::make_simple_type(TypeBytecode::UnsignedInt, false);
                    let mut lit = Node::create(
                        NodeContent::Literal(crate::nodes::literals::literal::NodeLiteral {
                            value: apica_common::values::Value::UnsignedInteger(Some(key_val)),
                        }),
                        next_pos,
                    );
                    lit.info.associated_type = uint_ty.clone();
                    lit.info.optimized_modifier =
                        crate::utils::optimized::OptimizedResultModifier::LITERAL;
                    info.associated_type = uint_ty;
                    info.optimized_result = Some(Box::new(lit));
                    return Ok(());
                } else {
                    analyzer.report_error(
                        next_pos,
                        format!("Unknown builtin constant `APICA::{}`", vc.name),
                    );
                    info.associated_type = Analyzer::make_simple_type(TypeBytecode::Any, true);
                    return Ok(());
                }
            }
        }

        self.next.analyze(analyzer)?;
        info.associated_type = self.next.info.associated_type.clone();
        Ok(())
    }

    pub fn emit(&self, emitter: &mut Emitter) -> Result<(), InternalError> {
        if let Some(id) = self.builtin_id {
            if let NodeContent::FunctionCall(fn_call) = &self.next.content {
                for param in &fn_call.parameters {
                    param.emit(emitter)?;
                }
                emitter.write_op(ApicaBytecode::BuiltinFunctionCall)?;
                emitter.write_u32(id as u32)?;
                return emitter.write_u8(fn_call.parameters.len() as u8);
            }
        }

        emitter.write_op(ApicaBytecode::MemberAccess)?;
        emitter.write_string(&self.package_name)?;
        self.next.emit(emitter)
    }
}